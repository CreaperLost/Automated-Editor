//! A minimal OpenAI-compatible chat-completions client that asks for a JSON object back.
use super::AiProvider;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const MAX_ATTEMPTS: u32 = 3;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
/// How often a waiting request checks for Cancel.
const CANCEL_POLL: Duration = Duration::from_millis(150);

/// Something that answers a system + user prompt with a JSON object. The detection code
/// takes this trait so tests can use canned answers.
pub trait JsonModel {
    fn complete_json(&mut self, system: &str, user: &str) -> Result<Value, String>;
    /// The same with pictures (name, MIME type, bytes), each right after its name. A model that
    /// takes words only gets the words.
    fn complete_json_seeing(
        &mut self,
        system: &str,
        user: &str,
        _pictures: &[(String, String, Vec<u8>)],
    ) -> Result<Value, String> {
        self.complete_json(system, user)
    }
    /// `provider/model`, recorded with the results.
    fn describe(&self) -> String;
    /// What its answered requests cost so far, in dollars, when known.
    fn spent_usd(&self) -> Option<f64> {
        None
    }
}

pub struct ChatClient {
    client: reqwest::blocking::Client,
    provider: AiProvider,
    base_url: String,
    api_key: String,
    model: String,
    cancel: Arc<AtomicBool>,
    spent: Spent,
}

/// What a client's answered requests cost so far, for the project's spend record.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spent {
    /// Requests the provider answered (each one billed).
    pub calls: usize,
    /// What the answers that reported a cost add up to, in dollars.
    pub known_usd: f64,
    /// Answers that reported no cost (OpenAI never does).
    pub unknown: usize,
}

impl ChatClient {
    pub fn new(provider: AiProvider, api_key: String, model: String) -> Result<Self, String> {
        Self::with_base_url(provider, provider.base_url().into(), api_key, model)
    }

    /// Talks to `base_url` instead of the provider's API; used by tests.
    pub fn with_base_url(
        provider: AiProvider,
        base_url: String,
        api_key: String,
        model: String,
    ) -> Result<Self, String> {
        if api_key.trim().is_empty() {
            return Err(format!("Add your {} API key first", provider.label()));
        }
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            client,
            provider,
            base_url,
            api_key: api_key.trim().to_string(),
            model,
            cancel: Arc::new(AtomicBool::new(false)),
            spent: Spent::default(),
        })
    }

    /// What the requests answered so far cost.
    pub fn spent(&self) -> Spent {
        self.spent
    }

    /// The provider who is paid, as the spend record names it.
    pub fn provider_label(&self) -> &'static str {
        self.provider.label()
    }

    /// Stops waiting on a request as soon as `cancel` is set, instead of after the timeout.
    pub fn with_cancel(mut self, cancel: Arc<AtomicBool>) -> Self {
        self.cancel = cancel;
        self
    }

    /// Sends on a helper thread and waits for it, checking Cancel while the provider thinks.
    /// A cancelled request is left to finish (or time out) on its own; its answer is dropped.
    fn send(&self, body: &Value) -> Result<(reqwest::StatusCode, String), String> {
        let request = self.request(body);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = request.send().and_then(|response| {
                let status = response.status();
                response.text().map(|text| (status, text))
            });
            let _ = tx.send(result);
        });
        loop {
            if self.cancel.load(Ordering::SeqCst) {
                return Err("Cancelled".into());
            }
            match rx.recv_timeout(CANCEL_POLL) {
                Ok(Ok(answer)) => return Ok(answer),
                Ok(Err(e)) if e.is_timeout() => {
                    return Err(format!("{} did not answer in time", self.provider.label()))
                }
                Ok(Err(e)) => {
                    return Err(format!("Could not reach {}: {e}", self.provider.label()))
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(format!("The request to {} stopped", self.provider.label()))
                }
            }
        }
    }

    fn request(&self, body: &Value) -> reqwest::blocking::RequestBuilder {
        let mut request = self
            .client
            .post(format!("{}/chat/completions", self.base_url))
            .bearer_auth(&self.api_key)
            .json(body);
        if self.provider == AiProvider::OpenRouter {
            // OpenRouter's optional app attribution headers.
            request = request
                .header(
                    "HTTP-Referer",
                    "https://github.com/CreaperLost/Automated-Editor",
                )
                .header("X-Title", "AeroEdits");
        }
        request
    }
}

/// The provider's error message from a JSON error body, if there is one.
fn error_message(body: &str) -> Option<String> {
    let value: Value = serde_json::from_str(body).ok()?;
    value
        .pointer("/error/message")
        .and_then(Value::as_str)
        .map(|m| m.chars().take(300).collect())
}

/// The JSON object in a model reply, tolerating a Markdown code fence around it.
pub fn parse_reply(content: &str) -> Result<Value, String> {
    let trimmed = content.trim();
    let unfenced = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .and_then(|rest| rest.strip_suffix("```"))
        .unwrap_or(trimmed)
        .trim();
    serde_json::from_str(unfenced).map_err(|_| "The AI reply was not valid JSON".to_string())
}

impl JsonModel for ChatClient {
    fn spent_usd(&self) -> Option<f64> {
        Some(self.spent.known_usd)
    }

    fn complete_json(&mut self, system: &str, user: &str) -> Result<Value, String> {
        self.ask(system, json!(user))
    }

    fn complete_json_seeing(
        &mut self,
        system: &str,
        user: &str,
        pictures: &[(String, String, Vec<u8>)],
    ) -> Result<Value, String> {
        let mut content = vec![json!({ "type": "text", "text": user })];
        for (name, mime, bytes) in pictures {
            content.push(json!({ "type": "text", "text": format!("{name}:") }));
            content.push(picture_part(mime, bytes));
        }
        self.ask(system, Value::Array(content))
    }

    fn describe(&self) -> String {
        format!("{}/{}", self.provider.label(), self.model)
    }
}

/// A picture inside a chat message, as OpenRouter and OpenAI both take it.
pub fn picture_part(mime: &str, bytes: &[u8]) -> Value {
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    json!({ "type": "image_url", "image_url": { "url": format!("data:{mime};base64,{data}") } })
}

impl ChatClient {
    /// One request, tried again when the provider is busy; `content` is the user's message.
    fn ask(&mut self, system: &str, content: Value) -> Result<Value, String> {
        let mut body = json!({
            "model": self.model,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": content },
            ],
            "response_format": { "type": "json_object" },
        });
        if self.provider == AiProvider::OpenRouter {
            // OpenRouter then says what the request cost, in `usage.cost`.
            body["usage"] = json!({ "include": true });
        }
        let mut last_error = String::new();
        for attempt in 0..MAX_ATTEMPTS {
            if attempt > 0 {
                // Back off before retrying, still answering Cancel.
                let wait = Duration::from_secs(2u64.pow(attempt));
                let started = std::time::Instant::now();
                while started.elapsed() < wait {
                    if self.cancel.load(Ordering::SeqCst) {
                        return Err("Cancelled".into());
                    }
                    std::thread::sleep(CANCEL_POLL);
                }
            }
            let (status, text) = match self.send(&body) {
                Ok(answer) => answer,
                Err(e) if e == "Cancelled" => return Err(e),
                Err(e) => {
                    last_error = e;
                    continue;
                }
            };
            if status.is_success() {
                let value: Value = serde_json::from_str(&text)
                    .map_err(|_| format!("{} sent an unreadable reply", self.provider.label()))?;
                // An answered request is billed, whatever its content turns out to be.
                self.spent.calls += 1;
                match value.pointer("/usage/cost").and_then(Value::as_f64) {
                    Some(cost) if cost >= 0.0 => self.spent.known_usd += cost,
                    _ => self.spent.unknown += 1,
                }
                let content = value
                    .pointer("/choices/0/message/content")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("{} sent an empty reply", self.provider.label()))?;
                return parse_reply(content);
            }
            let detail = error_message(&text).unwrap_or_else(|| status.to_string());
            match status.as_u16() {
                401 | 403 => {
                    return Err(format!(
                        "{} rejected the API key: {detail}",
                        self.provider.label()
                    ))
                }
                400 | 404 | 422 => {
                    return Err(format!(
                        "{} refused the request (model {}): {detail}",
                        self.provider.label(),
                        self.model
                    ))
                }
                _ => last_error = format!("{}: {detail}", self.provider.label()),
            }
        }
        Err(last_error)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn replies_parse_with_or_without_a_code_fence() {
        assert_eq!(parse_reply("{\"a\":1}").unwrap()["a"], 1);
        assert_eq!(parse_reply("```json\n{\"a\":2}\n```").unwrap()["a"], 2);
        assert!(parse_reply("sure, here you go").is_err());
        assert_eq!(
            error_message("{\"error\":{\"message\":\"bad model\"}}").as_deref(),
            Some("bad model")
        );
    }

    /// Serves each canned (status, body) once and returns the raw requests it got. It never
    /// waits long (QUAL-7): a request that doesn't come within 10 s, or a client that hangs up
    /// half way, ends it, so a test fails instead of hanging the whole run.
    pub(crate) fn fake_server(
        replies: Vec<(u16, String)>,
    ) -> (String, std::thread::JoinHandle<Vec<String>>) {
        use std::io::{Read, Write};
        const PATIENCE: Duration = Duration::from_secs(10);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let mut requests = Vec::new();
            for (status, body) in replies {
                let started = std::time::Instant::now();
                let mut stream = loop {
                    match listener.accept() {
                        Ok((stream, _)) => break stream,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(started.elapsed() < PATIENCE, "no request came");
                            std::thread::sleep(Duration::from_millis(10));
                        }
                        Err(e) => panic!("{e}"),
                    }
                };
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(PATIENCE)).unwrap();
                let mut raw = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let n = stream.read(&mut buf).expect("the request came in time");
                    // The client hung up before the whole request.
                    assert!(n > 0, "the request stopped half way");
                    raw.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&raw);
                    if let Some(head_end) = text.find("\r\n\r\n") {
                        let length = text[..head_end]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        if raw.len() >= head_end + 4 + length {
                            break;
                        }
                    }
                }
                requests.push(String::from_utf8_lossy(&raw).into_owned());
                let response = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).unwrap();
            }
            requests
        });
        (url, handle)
    }

    #[test]
    fn sends_an_openai_style_request_and_reads_the_json_reply() {
        let reply = serde_json::json!({
            "choices": [{ "message": { "content": "{\"cuts\":[]}" } }],
            "usage": { "prompt_tokens": 900, "completion_tokens": 20, "cost": 0.00042 }
        })
        .to_string();
        let (url, server) = fake_server(vec![(200, reply)]);
        let mut client = ChatClient::with_base_url(
            AiProvider::OpenRouter,
            url,
            "sk-test".into(),
            "openai/gpt-4.1-mini".into(),
        )
        .unwrap();
        let value = client.complete_json("system text", "user text").unwrap();
        assert_eq!(value, serde_json::json!({ "cuts": [] }));
        let requests = server.join().unwrap();
        let request = &requests[0];
        assert!(request.starts_with("POST /chat/completions"));
        assert!(request
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-test"));
        assert!(request.to_ascii_lowercase().contains("x-title: aeroedits"));
        assert!(request.contains("\"response_format\":{\"type\":\"json_object\"}"));
        assert!(request.contains("\"model\":\"openai/gpt-4.1-mini\""));
        assert!(request.contains("user text"));
        assert!(request.contains("\"usage\":{\"include\":true}"));
        assert_eq!(client.describe(), "OpenRouter/openai/gpt-4.1-mini");
        assert_eq!(client.spent().calls, 1);
        assert_eq!(client.spent().unknown, 0);
        assert!((client.spent().known_usd - 0.00042).abs() < 1e-12);
    }

    #[test]
    fn a_rejected_key_fails_at_once_with_the_provider_message() {
        let body = "{\"error\":{\"message\":\"Incorrect API key provided\"}}".to_string();
        let (url, server) = fake_server(vec![(401, body)]);
        let mut client =
            ChatClient::with_base_url(AiProvider::OpenAi, url, "sk-bad".into(), "m".into())
                .unwrap();
        let error = client.complete_json("s", "u").unwrap_err();
        assert!(error.contains("OpenAI rejected the API key"), "{error}");
        assert!(error.contains("Incorrect API key provided"));
        assert_eq!(server.join().unwrap().len(), 1);
        // A refused request is not billed.
        assert_eq!(client.spent(), Spent::default());
    }

    #[test]
    fn an_answer_without_a_cost_counts_as_unknown() {
        let reply = serde_json::json!({
            "choices": [{ "message": { "content": "not json" } }]
        })
        .to_string();
        let (url, server) = fake_server(vec![(200, reply)]);
        let mut client =
            ChatClient::with_base_url(AiProvider::OpenAi, url, "sk-test".into(), "m".into())
                .unwrap();
        assert!(client.complete_json("s", "u").is_err());
        let request = &server.join().unwrap()[0];
        // OpenAI is not asked for OpenRouter's usage field.
        assert!(!request.contains("\"usage\""));
        let spent = client.spent();
        assert_eq!((spent.calls, spent.unknown, spent.known_usd), (1, 1, 0.0));
    }

    #[test]
    fn cancel_stops_a_request_that_is_still_waiting() {
        // A server that accepts the connection and never answers.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let _hold = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            std::thread::sleep(Duration::from_secs(30));
            drop(stream);
        });
        let cancel = Arc::new(AtomicBool::new(false));
        let mut client =
            ChatClient::with_base_url(AiProvider::OpenAi, url, "sk-test".into(), "m".into())
                .unwrap()
                .with_cancel(cancel.clone());
        let flag = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            flag.store(true, Ordering::SeqCst);
        });
        let started = std::time::Instant::now();
        assert_eq!(client.complete_json("s", "u").unwrap_err(), "Cancelled");
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
    }
}
