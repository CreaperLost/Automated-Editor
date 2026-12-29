//! A small Zernio client (PUB-2): uploads finished videos to the YouTube channel connected in
//! the user's Zernio dashboard, so AeroEdits needs no Google sign-in of its own. Ported from
//! the explainer's `zernio.py`.
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// v1 still posts and reads retention: posting moves to v2 once a real upload can check it,
/// and v2's retention has no title or length. Supported until 7 March 2027 and kept running after.
pub const BASE_URL: &str = "https://zernio.com/api/v1";
/// Everything else: accounts, reading posts, the English title and its jobs (same key, same ids).
pub const V2_URL: &str = "https://api.zernio.com/v2";
/// Where the user makes a key and connects channels.
pub const DASHBOARD_URL: &str = "https://zernio.com/dashboard";

pub const KEY: crate::secrets::KeySpec = crate::secrets::KeySpec {
    env: "ZERNIO_API_KEY",
    name: "zernio-api-key",
};

/// Something that speaks HTTP to Zernio; tests answer from fixtures.
pub trait Http: Sync {
    /// `method` on `url` with a JSON body; the status and the reply's JSON.
    fn json(
        &self,
        method: &str,
        url: &str,
        body: Option<&Value>,
        idempotency_key: Option<&str>,
    ) -> Result<(u16, Value), String>;
    /// PUTs a file to a presigned storage URL (which carries its own credentials).
    fn put_file(&self, url: &str, path: &Path, content_type: &str) -> Result<u16, String>;
}

pub struct Web {
    api: reqwest::blocking::Client,
    storage: reqwest::blocking::Client,
    key: String,
}

impl Web {
    pub fn new(key: String) -> Result<Self, String> {
        // Posting now uploads to YouTube inside the request, so replies can take minutes.
        let api = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(600))
            .connect_timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;
        // A large video takes as long as the connection needs.
        let storage = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(4 * 3600))
            .connect_timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { api, storage, key })
    }
}

impl Http for Web {
    fn json(
        &self,
        method: &str,
        url: &str,
        body: Option<&Value>,
        idempotency_key: Option<&str>,
    ) -> Result<(u16, Value), String> {
        let mut request = match method {
            "GET" => self.api.get(url),
            "POST" => self.api.post(url),
            "DELETE" => self.api.delete(url),
            other => return Err(format!("unsupported method {other}")),
        }
        .bearer_auth(&self.key);
        if let Some(body) = body {
            request = request.json(body);
        }
        if let Some(key) = idempotency_key {
            request = request.header("Idempotency-Key", key);
        }
        let response = request.send().map_err(|e| {
            if e.is_timeout() {
                "Zernio did not answer in time".to_string()
            } else {
                "Could not reach Zernio".to_string()
            }
        })?;
        let status = response.status().as_u16();
        let text = response.text().unwrap_or_default();
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        Ok((status, value))
    }

    fn put_file(&self, url: &str, path: &Path, content_type: &str) -> Result<u16, String> {
        let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let size = file.metadata().map(|m| m.len()).unwrap_or(0);
        let response = self
            .storage
            .put(url)
            .header("Content-Type", content_type)
            .header("Content-Length", size)
            .body(reqwest::blocking::Body::sized(file, size))
            .send()
            // Never the error text: it could carry the presigned URL.
            .map_err(|_| "The upload to Zernio's storage was cut off".to_string())?;
        Ok(response.status().as_u16())
    }
}

fn error_text(label: &str, status: u16, reply: &Value) -> String {
    match status {
        401 | 403 => "Zernio refused the key: make a new one in the Zernio dashboard and paste it in Accounts".into(),
        402 => "Zernio says the plan does not cover this (HTTP 402)".into(),
        429 => "Zernio is rate limiting: try again in a minute".into(),
        412 => "Zernio may not read this channel's YouTube numbers yet: in the Zernio dashboard, connect YouTube again and allow analytics".into(),
        _ => {
            // v1 sends `error` as text; v2 as an object with its `message`.
            let detail = reply
                .get("error")
                .map(|e| e.get("message").unwrap_or(e))
                .or_else(|| reply.get("message"))
                .map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))
                .unwrap_or_else(|| reply.to_string());
            format!(
                "{label}: HTTP {status}: {}",
                detail.chars().take(300).collect::<String>()
            )
        }
    }
}

/// An account connected in Zernio: a YouTube channel, a TikTok or an Instagram account.
#[derive(Clone, Debug, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    pub id: String,
    pub place: super::Place,
    pub name: String,
    /// Zernio holds a working connection: not disconnected, its token not expired, not parked.
    pub active: bool,
    /// What is wrong with it, in plain words, when a post to it would fail or Zernio asks for a
    /// reconnect: "needs reconnecting in Zernio", "parked in Zernio", "disconnected in Zernio".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trouble: Option<String>,
    /// Its picture's address, when Zernio gives one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
}

pub struct Client<'a> {
    pub http: &'a dyn Http,
}

impl Client<'_> {
    fn call(
        &self,
        label: &str,
        method: &str,
        path: &str,
        body: Option<&Value>,
        idempotency_key: Option<&str>,
    ) -> Result<Value, String> {
        let url = format!("{BASE_URL}{path}");
        self.send(label, method, &url, path, body, idempotency_key)
    }

    fn get_v2(&self, label: &str, path: &str) -> Result<Value, String> {
        let url = format!("{V2_URL}{path}");
        self.send(label, "GET", &url, path, None, None)
    }

    fn send(
        &self,
        label: &str,
        method: &str,
        url: &str,
        path: &str,
        body: Option<&Value>,
        idempotency_key: Option<&str>,
    ) -> Result<Value, String> {
        let mut last = String::new();
        // Retries only what may pass on a second try, and never a post (its key covers that).
        let attempts = if method == "POST" && path == "/posts" {
            1
        } else {
            3
        };
        for attempt in 0..attempts {
            match self.http.json(method, url, body, idempotency_key) {
                Ok((status, reply)) if status < 400 => return Ok(reply),
                Ok((409, reply)) if reply.to_string().contains("idempotency_conflict") => {
                    return Err("Zernio is still working on the first request for this upload: check its status in a minute".into())
                }
                Ok((status, reply)) => {
                    last = error_text(label, status, &reply);
                    if ![429, 500, 502, 503, 504].contains(&status) {
                        return Err(last);
                    }
                }
                Err(e) => last = format!("{label}: {e}"),
            }
            if attempt + 1 < attempts {
                std::thread::sleep(Duration::from_millis(1500 << attempt));
            }
        }
        Err(last)
    }

    /// The YouTube channels connected in the Zernio dashboard.
    pub fn channels(&self) -> Result<Vec<Channel>, String> {
        Ok(self
            .accounts()?
            .into_iter()
            .filter(|a| a.place == super::Place::Youtube)
            .collect())
    }

    /// Every YouTube, TikTok and Instagram account connected in the Zernio dashboard.
    pub fn accounts(&self) -> Result<Vec<Channel>, String> {
        let mut all = Vec::new();
        let mut cursor: Option<String> = None;
        // v2 lists 100 at a time; ten pages is far past any real dashboard.
        for _ in 0..10 {
            let mut query = url::form_urlencoded::Serializer::new(String::new());
            query.append_pair("platforms", "youtube,tiktok,instagram");
            query.append_pair("limit", "100");
            if let Some(c) = &cursor {
                query.append_pair("cursor", c);
            }
            let reply =
                self.get_v2("Listing accounts", &format!("/accounts?{}", query.finish()))?;
            all.extend(reply["data"].as_array().cloned().unwrap_or_default());
            cursor = next_cursor(&reply);
            if cursor.is_none() {
                break;
            }
        }
        Ok(all.iter().filter_map(account).collect())
    }

    /// Uploads a local file to Zernio's storage; returns its public URL.
    pub fn upload_media(&self, path: &Path) -> Result<String, String> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_lowercase();
        let content_type = match ext.as_str() {
            "mp4" => "video/mp4",
            "mov" => "video/quicktime",
            "jpg" | "jpeg" => "image/jpeg",
            "png" => "image/png",
            "srt" => "application/x-subrip",
            "vtt" => "text/vtt",
            _ => {
                return Err(format!(
                    "Zernio takes MP4, MOV, JPG, PNG or subtitles, not .{ext}"
                ))
            }
        };
        let size = std::fs::metadata(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .len();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("video.mp4");
        let presigned = self.call(
            "Preparing the upload",
            "POST",
            "/media/presign",
            Some(&json!({ "filename": name, "contentType": content_type, "size": size })),
            None,
        )?;
        let (Some(upload), Some(public)) = (
            presigned["uploadUrl"].as_str(),
            presigned["publicUrl"].as_str(),
        ) else {
            return Err("Zernio did not give an upload address".into());
        };
        let mut status = 0;
        for attempt in 0..3 {
            status = self.http.put_file(upload, path, content_type)?;
            if status < 400 || ![429, 500, 502, 503, 504].contains(&status) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2000 << attempt));
        }
        if status >= 400 {
            return Err(format!("Zernio's storage refused {name} (HTTP {status})"));
        }
        Ok(public.to_string())
    }

    /// Creates the post. A 2xx can still be a failed post, so its status is checked.
    pub fn create_post(&self, body: &Value, key: &str) -> Result<Value, String> {
        let reply = self.call("Posting", "POST", "/posts", Some(body), Some(key))?;
        let post = reply
            .get("post")
            .cloned()
            .ok_or("Zernio answered without a post")?;
        let status = post["status"].as_str().unwrap_or_default();
        if body.get("isDraft").is_none() && (status == "failed" || status == "partial") {
            let reasons = post["platforms"]
                .as_array()
                .map(|p| {
                    p.iter()
                        .map(|p| {
                            p["errorMessage"]
                                .as_str()
                                .or(p["status"].as_str())
                                .unwrap_or_default()
                                .to_string()
                        })
                        .collect::<Vec<_>>()
                        .join("; ")
                })
                .unwrap_or_default();
            return Err(format!("Zernio could not post it ({status}): {reasons}"));
        }
        Ok(post)
    }

    /// One post, with each place's own options (`platformOptions`: YouTube's visibility).
    pub fn post(&self, id: &str) -> Result<Value, String> {
        let id: String = url::form_urlencoded::byte_serialize(id.as_bytes()).collect();
        self.get_v2(
            "Reading the post",
            &format!("/posts/{id}?include=platformOptions"),
        )
    }

    /// Puts a translated title and description on a published YouTube video (Zernio v2's post
    /// edit: v1 has no field for them). Who can see the video is sent as it is, so the edit never
    /// changes it. Zernio answers with a job (`id`, `status`): read it with [`Self::job`], since
    /// YouTube can still refuse the edit after Zernio took it.
    pub fn edit_languages(
        &self,
        post_id: &str,
        edit: &LanguageEdit,
        key: &str,
    ) -> Result<Value, String> {
        let body = json!({
            "platform": "youtube",
            "accountId": edit.account,
            "platformOptions": {
                "visibility": edit.visibility,
                "defaultLanguage": edit.spoken,
                "defaultAudioLanguage": edit.spoken,
                "localizations": {
                    super::english::TO: { "title": edit.title, "description": edit.description }
                }
            }
        });
        let path = format!("/posts/{post_id}/edits");
        let url = format!("{V2_URL}{path}");
        self.send(
            "Adding the English title",
            "POST",
            &url,
            &path,
            Some(&body),
            Some(key),
        )
    }

    /// A v2 job by its id: `status` is `queued`, `running`, `succeeded` or `failed` (with
    /// `errors`). Zernio keeps a job at least 72 hours.
    pub fn job(&self, id: &str) -> Result<Value, String> {
        let path = format!("/jobs/{id}");
        let url = format!("{V2_URL}{path}");
        self.send("Reading Zernio's job", "GET", &url, &path, None, None)
    }

    /// The account's 100 newest posts on `platform`, to find a post a lost reply made.
    /// v2 filters a few thousand posts per page, so a filtered page can be short or empty while
    /// `hasMore` is true: follow the cursor until 100 are read or the list ends.
    pub fn recent_posts(&self, platform: &str, account: &str) -> Result<Vec<Value>, String> {
        const WANTED: usize = 100;
        let mut all = Vec::new();
        let mut cursor: Option<String> = None;
        // Each page looks at a few thousand of the team's posts; twenty is far past a lost reply.
        for _ in 0..20 {
            let mut query = url::form_urlencoded::Serializer::new(String::new());
            query
                .append_pair("platform", platform)
                .append_pair("accountId", account)
                .append_pair("sort", "created-desc")
                .append_pair("limit", "100")
                .append_pair("include", "platformOptions");
            if let Some(c) = &cursor {
                query.append_pair("cursor", c);
            }
            let reply = self.get_v2("Listing posts", &format!("/posts?{}", query.finish()))?;
            all.extend(reply["data"].as_array().cloned().unwrap_or_default());
            cursor = next_cursor(&reply);
            if cursor.is_none() || all.len() >= WANTED {
                break;
            }
        }
        all.truncate(WANTED);
        Ok(all)
    }
}

/// `pagination.nextCursor` of a v2 list, while `hasMore` says another page follows.
fn next_cursor(reply: &Value) -> Option<String> {
    reply["pagination"]["nextCursor"]
        .as_str()
        .filter(|c| !c.is_empty() && reply["pagination"]["hasMore"].as_bool() == Some(true))
        .map(str::to_string)
}

impl Client<'_> {
    /// YouTube's audience retention of one of the account's videos, over its whole life (VIEW-1).
    pub fn retention(&self, account: &str, youtube_id: &str) -> Result<Value, String> {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("videoId", youtube_id)
            .append_pair("accountId", account)
            .finish();
        self.call(
            "Reading where viewers left",
            "GET",
            &format!("/analytics/youtube/video-retention?{query}"),
            None,
            None,
        )
    }
}

/// A v2 account as a [`Channel`], when it is on a place AeroEdits posts to.
///
/// v2's `status` is `disconnected` (inactive, or its token expired), `parked` (calls that need
/// the platform answer 409) or `connected`; an account Zernio flagged for a reconnect stays
/// `connected` with `needsReconnection` true.
fn account(a: &Value) -> Option<Channel> {
    let place = super::Place::from_platform(a["platform"].as_str()?)?;
    let status = a["status"].as_str();
    let disconnected = status == Some("disconnected") || a["isActive"].as_bool() == Some(false);
    let parked = status == Some("parked");
    let trouble = if disconnected {
        Some("disconnected in Zernio")
    } else if parked {
        Some("parked in Zernio")
    } else if a["needsReconnection"].as_bool() == Some(true) {
        Some("needs reconnecting in Zernio")
    } else {
        None
    };
    Some(Channel {
        id: a["id"].as_str()?.to_string(),
        place,
        name: ["displayName", "username"]
            .iter()
            .find_map(|k| a[*k].as_str().filter(|n| !n.trim().is_empty()))
            .map(str::to_string)
            .unwrap_or_else(|| format!("{} account", place.name())),
        active: !disconnected && !parked,
        trouble: trouble.map(str::to_string),
        picture: a["profilePicture"]
            .as_str()
            .filter(|url| url.starts_with("https://"))
            .map(str::to_string),
    })
}

/// A post's id: `id` in v2, `_id` in v1's answer to a new post.
pub fn post_id(post: &Value) -> Option<&str> {
    post["id"].as_str().or(post["_id"].as_str())
}

/// Who can see a place's post: v2's `platformOptions`, or what v1's answer to a new post sent.
pub fn visibility(target: &Value) -> Option<&str> {
    target["platformOptions"]["visibility"]
        .as_str()
        .or(target["platformSpecificData"]["visibility"].as_str())
}

/// Why a place's post failed: v2's `error.message`, or v1's `errorMessage`.
pub fn failure(target: &Value) -> Option<&str> {
    target["error"]["message"]
        .as_str()
        .or(target["error"].as_str())
        .or(target["errorMessage"].as_str())
}

/// A translated title and description for one video.
pub struct LanguageEdit<'a> {
    pub account: &'a str,
    /// The spoken language's code: the main title's language.
    pub spoken: &'a str,
    pub title: &'a str,
    pub description: &'a str,
    /// Who can see the video now, sent unchanged.
    pub visibility: &'a str,
}

/// The YouTube part of a post.
pub fn youtube_target(post: &Value) -> Value {
    target_of(post, "youtube")
}

/// The part of a post for `platform`.
pub fn target_of(post: &Value, platform: &str) -> Value {
    post["platforms"]
        .as_array()
        .and_then(|p| p.iter().find(|t| t["platform"].as_str() == Some(platform)))
        .cloned()
        .unwrap_or(Value::Null)
}

/// The YouTube video id in a post's YouTube part, from its id or its link.
pub fn video_id(target: &Value) -> Option<String> {
    let valid = |s: &str| {
        s.len() == 11
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    if let Some(id) = target["platformPostId"].as_str().filter(|s| valid(s)) {
        return Some(id.into());
    }
    let link = url::Url::parse(target["platformPostUrl"].as_str()?).ok()?;
    let host = link.host_str()?.trim_start_matches("www.");
    let parts: Vec<&str> = link.path().trim_matches('/').split('/').collect();
    let candidate = match host {
        "youtu.be" => parts.first().map(|s| s.to_string()),
        "youtube.com" | "m.youtube.com" => {
            if parts.len() == 2 && parts[0] == "shorts" {
                Some(parts[1].to_string())
            } else {
                link.query_pairs()
                    .find(|(k, _)| k == "v")
                    .map(|(_, v)| v.into_owned())
            }
        }
        _ => None,
    };
    candidate.filter(|c| valid(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_v2_error_says_its_message() {
        let v2 =
            json!({ "error": { "code": "invalid_field_value", "message": "title is too long" } });
        assert_eq!(
            error_text("Adding the English title", 400, &v2),
            "Adding the English title: HTTP 400: title is too long"
        );
        let v1 = json!({ "error": "No such post" });
        assert_eq!(
            error_text("Reading", 404, &v1),
            "Reading: HTTP 404: No such post"
        );
    }

    /// Answers v2's account list in two pages, as Zernio did on 29 Dec 2026.
    struct Pages(parking_lot::Mutex<Vec<String>>);

    impl Http for Pages {
        fn json(
            &self,
            method: &str,
            url: &str,
            _body: Option<&Value>,
            _key: Option<&str>,
        ) -> Result<(u16, Value), String> {
            self.0.lock().push(format!("{method} {url}"));
            if url.contains("cursor=c2") {
                return Ok((
                    200,
                    json!({ "data": [
                        { "id": "tt1", "platform": "tiktok", "username": "aero", "displayName": "",
                          "isActive": false, "status": "disconnected" }
                    ], "pagination": { "nextCursor": null, "hasMore": false } }),
                ));
            }
            Ok((
                200,
                json!({ "data": [
                    { "id": "6aeba49965bf562bbc14c98b", "platform": "youtube", "username": "theaerogr",
                      "displayName": "Aero", "profilePicture": "https://yt3.ggpht.com/a=s88",
                      "status": "connected", "isActive": true, "needsReconnection": false },
                    { "id": "x1", "platform": "twitter", "displayName": "Not ours" }
                ], "pagination": { "nextCursor": "c2", "hasMore": true } }),
            ))
        }

        fn put_file(&self, _url: &str, _path: &Path, _kind: &str) -> Result<u16, String> {
            unreachable!()
        }
    }

    #[test]
    fn accounts_come_from_v2_page_by_page() {
        let http = Pages(Default::default());
        let accounts = Client { http: &http }.accounts().unwrap();
        assert_eq!(
            accounts,
            vec![
                Channel {
                    id: "6aeba49965bf562bbc14c98b".into(),
                    place: super::super::Place::Youtube,
                    name: "Aero".into(),
                    active: true,
                    trouble: None,
                    picture: Some("https://yt3.ggpht.com/a=s88".into()),
                },
                // An empty display name falls back to the user name.
                Channel {
                    id: "tt1".into(),
                    place: super::super::Place::Tiktok,
                    name: "aero".into(),
                    active: false,
                    trouble: Some("disconnected in Zernio".into()),
                    picture: None,
                },
            ]
        );
        let calls = http.0.lock();
        assert_eq!(
            calls[0],
            "GET https://api.zernio.com/v2/accounts?platforms=youtube%2Ctiktok%2Cinstagram&limit=100"
        );
        assert!(calls[1].ends_with("&cursor=c2"), "{}", calls[1]);
        assert_eq!(calls.len(), 2);
    }

    #[test]
    fn an_account_says_when_zernio_wants_it_reconnected() {
        let of = |extra: Value| {
            let mut a = json!({ "id": "a1", "platform": "youtube", "displayName": "Aero",
                "isActive": true, "status": "connected", "needsReconnection": false });
            a.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            let c = account(&a).unwrap();
            (c.active, c.trouble)
        };
        assert_eq!(of(json!({})), (true, None));
        // Flagged for a reconnect: still connected, but the owner is asked.
        assert_eq!(
            of(json!({ "needsReconnection": true })),
            (true, Some("needs reconnecting in Zernio".into()))
        );
        // Parked: the platform's calls answer 409, so nothing can go there.
        assert_eq!(
            of(json!({ "status": "parked", "needsReconnection": true })),
            (false, Some("parked in Zernio".into()))
        );
        // An expired token reads `disconnected` while `isActive` stays true.
        assert_eq!(
            of(json!({ "status": "disconnected" })),
            (false, Some("disconnected in Zernio".into()))
        );
        assert_eq!(
            of(json!({ "isActive": false })),
            (false, Some("disconnected in Zernio".into()))
        );
    }

    #[test]
    fn a_post_reads_the_same_in_v1_and_v2() {
        let v2 = json!({ "id": "p1", "platforms": [{ "platform": "linkedin", "status": "failed",
            "platformOptions": { "visibility": "unlisted" },
            "error": { "message": "The token expired. Reconnect the account.", "category": "auth_expired" } }] });
        let v1 = json!({ "_id": "p1", "platforms": [{ "platform": "linkedin", "status": "failed",
            "platformSpecificData": { "visibility": "unlisted" },
            "errorMessage": "The token expired. Reconnect the account." }] });
        for post in [v2, v1] {
            assert_eq!(post_id(&post), Some("p1"));
            let target = target_of(&post, "linkedin");
            assert_eq!(visibility(&target), Some("unlisted"));
            assert_eq!(
                failure(&target),
                Some("The token expired. Reconnect the account.")
            );
        }
    }

    /// v2's filtered post list: an empty first page that says more follow, then the post.
    struct ShortPages(parking_lot::Mutex<Vec<String>>);

    impl Http for ShortPages {
        fn json(
            &self,
            method: &str,
            url: &str,
            _body: Option<&Value>,
            _key: Option<&str>,
        ) -> Result<(u16, Value), String> {
            self.0.lock().push(format!("{method} {url}"));
            let page = |n: usize, next: Option<&str>| {
                let data: Vec<Value> = (0..n)
                    .map(|i| json!({ "id": format!("{url}-{i}"), "title": "Other" }))
                    .collect();
                json!({ "data": data,
                        "pagination": { "nextCursor": next, "hasMore": next.is_some() } })
            };
            Ok((
                200,
                if url.contains("cursor=c3") {
                    page(90, Some("c4"))
                } else if url.contains("cursor=c2") {
                    let mut p = page(30, Some("c3"));
                    p["data"][0] = json!({ "id": "p1", "title": "My video" });
                    p
                } else {
                    page(0, Some("c2"))
                },
            ))
        }

        fn put_file(&self, _url: &str, _path: &Path, _kind: &str) -> Result<u16, String> {
            unreachable!()
        }
    }

    #[test]
    fn the_lost_post_search_reads_past_an_empty_page() {
        let http = ShortPages(Default::default());
        let posts = Client { http: &http }
            .recent_posts("youtube", "acc1")
            .unwrap();
        assert_eq!(posts.len(), 100, "stops at 100 posts");
        assert_eq!(posts[0]["id"], "p1");
        let calls = http.0.lock();
        assert_eq!(calls.len(), 3, "no page after the 100th post: {calls:?}");
        assert!(
            calls[0].starts_with("GET https://api.zernio.com/v2/posts?platform=youtube&accountId=acc1&sort=created-desc"),
            "{}",
            calls[0]
        );
        assert!(calls[1].ends_with("&cursor=c2"), "{}", calls[1]);
    }
}
