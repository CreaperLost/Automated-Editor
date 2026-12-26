//! Generated thumbnails (PUB-1): an image model draws one from a brief in the project's style
//! (its colours, its thumbnail rules and the references it marks as thumbnails), on the user's
//! OpenRouter key. The picture is cut to 16:9 at 1280×720 and kept as the package's thumbnail
//! like any other; a picture that would be hard to read at feed size is said so. Pictures from
//! the photo library (a face, a product) go in as things to put in it (9 Dec), and every
//! prompt sent for a picture is first improved by a text model ([`Improved`]).
use crate::style::Style;
use base64::Engine;
use image::GenericImageView;
use std::path::Path;
use std::time::Duration;

/// The image model asked by default: Google's Nano Banana 3, about 4 cents a picture. On the
/// same brief and photo (23 Dec 2026) it followed the brief closer than Gemini 3.1 Flash Image,
/// which took 7 cents.
pub const DEFAULT_MODEL: &str = "google/gemini-nano-banana-3";
/// About what one picture by [`DEFAULT_MODEL`] costs, as the page says before each drawing.
pub const PRICE_USD: f64 = 0.04;
const CHAT_URL: &str = "https://openrouter.ai/api/v1/chat/completions";
/// The size the model is asked to compose for; YouTube's own is 1280×720.
const ASKED: (u32, u32) = (1536, 864);
const OUT: (u32, u32) = (1280, 720);
/// The smallest picture worth enlarging to 1280×720.
const SMALLEST: (u32, u32) = (640, 360);
/// Thumbnail references sent with the brief, at most.
const MAX_REFERENCES: usize = 3;
/// Below this contrast (the spread of brightness at 160×90, 0 to 1) a feed-size thumbnail
/// reads as one flat colour.
const MIN_SMALL_CONTRAST: f64 = 0.12;

/// One picture an image model drew, and what it cost when the service said.
pub struct Drawn {
    pub bytes: Vec<u8>,
    pub cost_usd: Option<f64>,
}

/// Something that draws a picture from words and example pictures; tests answer from fixtures.
pub trait Draw: Sync {
    /// `references`: (MIME type, bytes) of pictures to follow the look of; `aspect` the
    /// picture's shape, such as "16:9".
    fn draw(
        &self,
        model: &str,
        prompt: &str,
        references: &[(String, Vec<u8>)],
        aspect: &str,
    ) -> Result<Drawn, String>;
}

/// What the text model is told when it improves a picture prompt.
const IMPROVE_SYSTEM: &str = "You improve prompts for an image model. Rewrite the prompt you \
get so the model draws one clear picture: say the subject, the composition (what is largest, \
where each thing sits, the camera's distance and angle), the light and the mood. Keep every \
fact, colour, rule and size, and every word to be shown exactly as spelled (quote them); keep \
what each attached picture is for, by its number. Add no text, logo, person or claim that is \
not asked for. At most 200 words, plain sentences. Answer JSON: {\"prompt\": \"...\"}.";

/// A [`Draw`] that has a text model improve each prompt before the image model gets it (PUB-1,
/// George 9 Dec: every prompt the app sends for a picture). When the text model fails, the
/// prompt goes as it was, and [`Improved::last`] says why.
pub struct Improved<'a> {
    pub inner: &'a dyn Draw,
    pub model: parking_lot::Mutex<Box<dyn crate::ai::client::JsonModel + Send + 'a>>,
    last: parking_lot::Mutex<Option<Result<String, String>>>,
}

impl<'a> Improved<'a> {
    pub fn new(
        inner: &'a dyn Draw,
        model: Box<dyn crate::ai::client::JsonModel + Send + 'a>,
    ) -> Self {
        Self {
            inner,
            model: parking_lot::Mutex::new(model),
            last: parking_lot::Mutex::new(None),
        }
    }

    /// The prompt last sent after improving, or why it went as it was.
    pub fn last(&self) -> Option<Result<String, String>> {
        self.last.lock().clone()
    }
}

/// Runs `run` with `draw` behind the prompt improver (the AI model in the AI review settings);
/// with none set up, straight. Also says what was sent: the improved prompt, or why not.
pub fn improving<T>(
    draw: &dyn Draw,
    run: impl FnOnce(&dyn Draw) -> Result<T, String>,
) -> Result<(T, String), String> {
    use crate::ai::client::JsonModel;
    let config = crate::transcript::settings::config_dir();
    match crate::ai::client_from_settings(&config) {
        Ok(client) => {
            let label = client.describe();
            let improved = Improved::new(draw, Box::new(client));
            let out = run(&improved)?;
            let note = match improved.last() {
                Some(Ok(prompt)) => format!("Prompt improved by {label}: {prompt}"),
                Some(Err(why)) => format!("Prompt sent as written ({label} failed: {why})"),
                None => String::new(),
            };
            Ok((out, note))
        }
        Err(why) => Ok((run(draw)?, format!("Prompt sent as written: {why}"))),
    }
}

/// `prompt` improved by `model`, for an image model that also gets `pictures` pictures.
pub fn improve(
    model: &mut dyn crate::ai::client::JsonModel,
    prompt: &str,
    pictures: usize,
) -> Result<String, String> {
    let user = format!(
        "{prompt}\n\n({} attached, numbered in this order.)",
        match pictures {
            0 => "No pictures are".to_string(),
            1 => "1 picture is".to_string(),
            n => format!("{n} pictures are"),
        }
    );
    let reply = model.complete_json(IMPROVE_SYSTEM, &user)?;
    let better = reply["prompt"]
        .as_str()
        .map(str::trim)
        .filter(|p| p.split_whitespace().count() >= 8)
        .ok_or("The text model sent no prompt")?;
    Ok(better.chars().take(3000).collect())
}

/// The longest request the page takes, in characters.
const MAX_BRIEF: usize = 1000;

/// What the text model is told when the user asks for a better request (PUB-3).
const BRIEF_SYSTEM: &str = "You improve what a video maker asks an image model to draw as a \
YouTube thumbnail. Rewrite the request so it gives one strong picture that reads at phone size: \
who or what is largest, the face's expression when there is a person, what happens, where each \
thing sits, the light and the mood. Keep everything the user asked for and every fact; add no \
person, logo, claim or words to show. The words on the thumbnail, the colours and the size are \
sent apart: leave room for the words, but do not repeat them. Write in the language of the \
request, or of the title when there is no request. At most 90 words, plain sentences.";

/// The same for a change to a picture.
const CHANGE_SYSTEM: &str = "You improve what a user asks an image model to change on a YouTube \
thumbnail, @1. Never say what is on it beyond what you see or the request says. Rewrite the \
request as clear, exact instructions: what changes, to what, how large and where. Keep \
everything the user asked for, and add no other change. Write in the language of the request. \
At most 60 words, plain sentences.";

/// How both name the pictures, and answer.
const REFER: &str = " The pictures that go with the request are listed by number, and shown \
when you can see them. Name one only as @ and its number, such as @1, with no other number or \
name for it. Keep every @ number of the request on the same person or thing, and name every \
subject so. A picture that is style only gives its look: never describe the people, things or \
words on it as part of the thumbnail. Answer JSON: {\"prompt\": \"...\"}.";

/// The user's request made better by `model`, for them to read and edit before it is drawn. It
/// sees the pictures the image model will get, by the same numbers.
pub fn improve_brief(
    model: &mut dyn crate::ai::client::JsonModel,
    ask: &Ask,
) -> Result<String, String> {
    ask.check()?;
    let mut user = format!("The request: {}", ask.brief.trim());
    for (what, text) in [
        ("The words on the thumbnail", ask.words),
        ("The video's title", ask.title),
    ] {
        if !text.trim().is_empty() {
            user.push_str(&format!("\n{what}: {}", text.trim()));
        }
    }
    user.push_str(&ask.roles(0));
    let system = match ask.from.is_some() {
        true => CHANGE_SYSTEM,
        false => BRIEF_SYSTEM,
    };
    let system = format!("{system}{REFER}");
    let pictures: Vec<(String, String, Vec<u8>)> = ask
        .sent()
        .into_iter()
        .enumerate()
        .map(|(n, (mime, bytes))| {
            let name = match n < ask.pictures() {
                true => format!("@{}", n + 1),
                false => "The layout sketch".into(),
            };
            (name, mime, bytes)
        })
        .collect();
    let reply = match model.complete_json_seeing(&system, &user, &pictures) {
        // A text model that takes no pictures still has the list of them.
        Err(why) if !pictures.is_empty() && why.contains("refused the request") => {
            model.complete_json(&system, &user)?
        }
        other => other?,
    };
    let better: String = reply["prompt"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or("The text model sent nothing back: try again")?
        .chars()
        .take(MAX_BRIEF)
        .collect();
    by_number(&better, ask.pictures())
        .map_err(|_| "The text model named a picture that is not there: try again")?;
    Ok(better)
}

/// `text` with each `@2` as "picture 2", the name the image model gets its pictures by. An `@`
/// inside a word, such as a channel's name, stays.
fn by_number(text: &str, pictures: usize) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('@') {
        let after = &rest[at + 1..];
        let digits = after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let in_word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        if digits == 0
            || in_word(rest[..at].chars().next_back())
            || in_word(after[digits..].chars().next())
        {
            out.push_str(&rest[..=at]);
            rest = after;
            continue;
        }
        let n: usize = after[..digits].parse().unwrap_or(0);
        if n == 0 || n > pictures {
            return Err(format!("There is no picture @{}", &after[..digits]));
        }
        out.push_str(&rest[..at]);
        out.push_str(&format!("picture {n}"));
        rest = &after[digits..];
    }
    out.push_str(rest);
    Ok(out)
}

impl Draw for Improved<'_> {
    fn draw(
        &self,
        model: &str,
        prompt: &str,
        references: &[(String, Vec<u8>)],
        aspect: &str,
    ) -> Result<Drawn, String> {
        let (better, extra) = {
            let mut text = self.model.lock();
            let before = text.spent_usd();
            let result = improve(text.as_mut(), prompt, references.len());
            let extra = text.spent_usd().map(|after| after - before.unwrap_or(0.0));
            (result, extra)
        };
        *self.last.lock() = Some(better.clone());
        // What each picture is for goes as the app wrote it: the text model can't mix it up.
        let sent = match &better {
            Ok(text) => format!(
                "{text}{}",
                prompt.find(ROLES).map_or("", |at| &prompt[at..])
            ),
            Err(_) => prompt.to_string(),
        };
        let mut drawn = self.inner.draw(model, &sent, references, aspect)?;
        if let (Some(cost), Some(extra)) = (drawn.cost_usd, extra) {
            drawn.cost_usd = Some(cost + extra);
        }
        Ok(drawn)
    }
}

/// OpenRouter's chat endpoint with image output, on the key kept for transcription and review.
pub struct OpenRouter {
    client: reqwest::blocking::Client,
    key: String,
}

impl OpenRouter {
    pub fn new(key: String) -> Result<Self, String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(180))
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { client, key })
    }

    /// The OpenRouter key in the keychain (or `OPENROUTER_API_KEY`), if one is set.
    pub fn from_keychain() -> Option<Self> {
        let config = crate::transcript::settings::config_dir();
        let (key, _) = crate::transcript::settings::openrouter_key(&config)?;
        Self::new(key).ok()
    }
}

/// The request OpenRouter gets: the brief, then each reference as an image, right after its
/// number, so "picture 2" in the brief is never a matter of counting.
pub fn request_body(
    model: &str,
    prompt: &str,
    references: &[(String, Vec<u8>)],
    aspect: &str,
) -> serde_json::Value {
    let mut content = vec![serde_json::json!({ "type": "text", "text": prompt })];
    for (n, (mime, bytes)) in references.iter().enumerate() {
        let name = format!("Picture {}:", n + 1);
        content.push(serde_json::json!({ "type": "text", "text": name }));
        content.push(crate::ai::client::picture_part(mime, bytes));
    }
    serde_json::json!({
        "model": model,
        "modalities": ["image", "text"],
        "image_config": { "aspect_ratio": aspect },
        "messages": [{ "role": "user", "content": content }],
    })
}

/// The picture in an OpenRouter reply (a `data:` URL in the message's images).
pub fn picture_in(reply: &serde_json::Value) -> Result<Drawn, String> {
    let message = &reply["choices"][0]["message"];
    let url = message["images"][0]["image_url"]["url"]
        .as_str()
        .ok_or_else(|| {
            let said: String = message["content"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(200)
                .collect();
            if said.trim().is_empty() {
                "The image model sent no picture".to_string()
            } else {
                format!("The image model sent no picture; it said: {said}")
            }
        })?;
    let data = url
        .split_once(";base64,")
        .map(|(_, d)| d)
        .ok_or("The image model's picture is not inline data")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.trim())
        .map_err(|e| format!("The image model's picture could not be read: {e}"))?;
    Ok(Drawn {
        bytes,
        cost_usd: reply["usage"]["cost"].as_f64(),
    })
}

impl Draw for OpenRouter {
    fn draw(
        &self,
        model: &str,
        prompt: &str,
        references: &[(String, Vec<u8>)],
        aspect: &str,
    ) -> Result<Drawn, String> {
        let response = self
            .client
            .post(CHAT_URL)
            .bearer_auth(&self.key)
            .header("X-Title", "AeroEdits")
            .json(&request_body(model, prompt, references, aspect))
            .send()
            .map_err(|e| format!("Could not reach OpenRouter: {e}"))?;
        let status = response.status().as_u16();
        let body = response.text().unwrap_or_default();
        if !(200..300).contains(&status) {
            return Err(match status {
                401 | 403 => {
                    "OpenRouter refused the key: check it in transcription settings".into()
                }
                402 => "The OpenRouter credits are used up: top them up at openrouter.ai".into(),
                429 => "OpenRouter is busy: try again in a minute".into(),
                _ => format!(
                    "OpenRouter answered HTTP {status}: {}",
                    body.chars().take(300).collect::<String>()
                ),
            });
        }
        let reply: serde_json::Value =
            serde_json::from_str(&body).map_err(|e| format!("OpenRouter's reply: {e}"))?;
        picture_in(&reply)
    }
}

/// What the image model is told: the brief, the photos to put in it (by their labels, sent
/// first), the style's colours and thumbnail rules, and what every thumbnail needs.
pub fn prompt(brief: &str, style: &Style, photos: &[String], with_references: bool) -> String {
    let c = style.roles(Default::default());
    let mut out = format!(
        "A YouTube thumbnail, 16:9, composed for {}×{}.\n\nWhat it shows: {}\n\nColours: \
         background {}, text {}, accent {} (the one thing that matters).",
        ASKED.0,
        ASKED.1,
        brief.trim(),
        c.ground,
        c.ink,
        c.accent
    );
    if !style.thumbnail.is_empty() {
        out.push_str("\n\nThe channel's thumbnail rules:");
        for rule in &style.thumbnail {
            out.push_str(&format!("\n- {rule}"));
        }
    }
    if !photos.is_empty() {
        out.push_str("\n\nPut these in it, as they look (the first attached pictures):");
        out.push_str(&numbered(photos, 1));
    }
    if with_references {
        out.push_str(&if photos.is_empty() {
            "\n\nThe pictures attached are earlier thumbnails of the channel: match their \
             look (layout, type, colour), not their subject or words."
                .to_string()
        } else {
            format!(
                "\n\nThe pictures after picture {} are earlier thumbnails of the channel: \
                 match their look (layout, type, colour), not their subject or words.",
                photos.len()
            )
        });
    }
    out.push_str(READS);
    out
}

/// What every thumbnail needs, at the end of each prompt.
const READS: &str = "\n\nIt must read at 160 pixels wide in a phone feed: few words, very \
    large, strong contrast against the background, one clear subject. Spell every word exactly \
    as given; no other text, no logos you were not asked for, no watermark.";

/// The photos by their labels, numbered as attached from `first` on, and how to treat them.
fn numbered(photos: &[String], first: usize) -> String {
    let mut out = String::new();
    for (n, label) in photos.iter().enumerate() {
        out.push_str(&format!("\n{}. {label}", n + first));
    }
    out.push('\n');
    out.push_str(AS_THEY_ARE);
    out
}

const AS_THEY_ARE: &str =
    "Keep a person's face exactly theirs; a product, logo or screen as it is.";

/// Opens the list of what each attached picture is for ([`Ask::roles`]).
const ROLES: &str = "\n\nThe attached pictures, by number:";

/// Several drawings of one press of the button differ in how they are composed.
const VERSIONS: [&str; 3] = [
    "",
    "Composition: a close-up, the main subject filling most of the frame.",
    "Composition: a wide shot from a low angle, the subject to one side and the words on the other.",
];

/// The same when the user sketched the layout: all of them keep it.
const SKETCHED: [&str; 3] = [
    "",
    "Keep the sketch's layout, with more dramatic light and stronger contrast.",
    "Keep the sketch's layout, with a different background and moment.",
];

/// What the sketch is for, in the list of pictures.
const SKETCH: &str = "The layout sketch, a plan drawn by hand: put each thing where it is there, \
    about as large. A box marked with a picture's number is where that picture goes, one marked \
    \"words\" where the words go. Where the text places something elsewhere, the sketch is right. \
    Never show its lines, boxes, marks or empty paper, and never name it.";

fn mime(bytes: &[u8]) -> String {
    match super::image_kind(bytes) {
        Some("png") => "image/png".into(),
        _ => "image/jpeg".into(),
    }
}

/// What the thumbnail studio asks for (PUB-3): a new drawing, or `from` changed.
#[derive(Clone, Copy, Default)]
pub struct Ask<'a> {
    /// What it shows; with `from`, what should be different.
    pub brief: &'a str,
    /// The words on it, exactly.
    pub words: &'a str,
    /// The video's title: what it is about when nothing else says so.
    pub title: &'a str,
    /// People and things to put in it: label, MIME type, bytes.
    pub photos: &'a [(String, String, Vec<u8>)],
    /// Thumbnails whose look is copied, in place of the project's style.
    pub looks: &'a [(String, Vec<u8>)],
    pub from: Option<&'a [u8]>,
    /// The layout as the user sketched it. It has no number of its own to be named by.
    pub sketch: Option<&'a [u8]>,
    /// Which of several drawings it is, from 0.
    pub version: usize,
}

impl Ask<'_> {
    /// Why it can't be drawn as it is.
    pub fn check(&self) -> Result<(), String> {
        let empty = |text: &str| text.trim().is_empty();
        if self.from.is_some() {
            if empty(self.brief) && empty(self.words) {
                return Err("Say what should be different".into());
            }
        } else if empty(self.brief) && empty(self.words) && empty(self.title) {
            return Err("Say what it shows, or the words on it".into());
        }
        by_number(self.brief, self.pictures()).map(|_| ())
    }

    /// How many pictures the request can name.
    fn pictures(&self) -> usize {
        usize::from(self.from.is_some()) + self.photos.len() + self.looks.len()
    }

    /// The pictures in the order of their numbers: the one to change, the people and things, the
    /// looks, then the sketch. The page numbers them the same way (`numbered` in `lib/thumbnails.ts`).
    fn sent(&self) -> Vec<(String, Vec<u8>)> {
        let own = |bytes: &[u8]| (mime(bytes), bytes.to_vec());
        self.from
            .map(own)
            .into_iter()
            .chain(self.photos.iter().map(|p| (p.1.clone(), p.2.clone())))
            .chain(self.looks.iter().cloned())
            .chain(self.sketch.map(own))
            .collect()
    }

    /// What each picture of [`Ask::sent`] is for, by its number; then `own` thumbnails of the
    /// channel.
    fn roles(&self, own: usize) -> String {
        let look = match self.sketch {
            Some(_) => "copy its lettering, colours and light",
            None => "copy its layout, lettering, colours and light",
        };
        let look = format!("{look}; never its words, people, faces or logos.");
        let mut lines: Vec<String> = Vec::new();
        if self.from.is_some() {
            lines.push("The thumbnail to change.".into());
        }
        for photo in self.photos {
            lines.push(format!("Subject: {}. Put it in as it looks.", photo.0));
        }
        for _ in self.looks {
            lines.push(format!("Style only: {look}"));
        }
        if self.sketch.is_some() {
            lines.push(SKETCH.into());
        }
        for _ in 0..own {
            lines.push(format!(
                "Style only, an earlier thumbnail of the channel: {look}"
            ));
        }
        if lines.is_empty() {
            return String::new();
        }
        let mut out = ROLES.to_string();
        for (n, line) in lines.iter().enumerate() {
            out.push_str(&format!("\n{}. {line}", n + 1));
        }
        if !self.photos.is_empty() {
            out.push('\n');
            out.push_str(AS_THEY_ARE);
        }
        out
    }

    /// The words it is asked with. `own`: how many of the style's own thumbnails go with it.
    fn prompt(&self, style: &Style, own: usize) -> Result<String, String> {
        let brief = by_number(self.brief.trim(), self.pictures())?;
        let words = match self.words.trim() {
            "" => String::new(),
            words => format!("\nThe words on it, exactly: \"{words}\"."),
        };
        let roles = self.roles(own);
        if self.from.is_some() {
            return Ok(format!(
                "Picture 1 is a YouTube thumbnail. Change it: {brief}{words}\n\nKeep everything \
                 else as it is: the layout, people and their faces, the other words, the colours \
                 and the light. 16:9.{READS}{roles}"
            ));
        }
        let mut what = match (brief.as_str(), self.title.trim()) {
            ("", "") => "One strong picture that fits the words on it.".to_string(),
            ("", title) => {
                format!("One strong picture that makes people want to watch the video \"{title}\" (a title, not words to show).")
            }
            (brief, _) => brief.to_string(),
        };
        what.push_str(&words);
        let versions = match self.sketch {
            Some(_) => SKETCHED,
            None => VERSIONS,
        };
        let version = versions[self.version % versions.len()];
        if !version.is_empty() {
            what.push_str(&format!("\n{version}"));
        }
        let asked = match self.looks.is_empty() {
            true => prompt(&what, style, &[], false),
            false => format!(
                "A YouTube thumbnail, 16:9, composed for {}×{}.\n\nWhat it shows: {what}{READS}",
                ASKED.0, ASKED.1
            ),
        };
        Ok(format!("{asked}{roles}"))
    }
}

/// Draws what the studio asks for. The picture to change goes first, then the photos, then the
/// looks to copy (the style's own when none is picked).
pub fn draw_ask(
    ask: &Ask,
    style: &Style,
    style_folder: Option<&Path>,
    model: &str,
    draw: &dyn Draw,
) -> Result<Generated, String> {
    ask.check()?;
    let own = match ask.from.is_some() || !ask.looks.is_empty() {
        true => Vec::new(),
        false => references(style, style_folder),
    };
    let text = ask.prompt(style, own.len())?;
    let mut sent = ask.sent();
    sent.extend(own);
    finished(draw.draw(model, &text, &sent, "16:9")?)
}

/// The style's thumbnail references (files in its folder), as (MIME type, bytes).
pub fn references(style: &Style, folder: Option<&Path>) -> Vec<(String, Vec<u8>)> {
    let Some(folder) = folder else {
        return Vec::new();
    };
    style
        .references
        .iter()
        .filter(|r| r.thumbnail)
        .filter_map(|r| {
            let bytes = std::fs::read(folder.join(&r.file)).ok()?;
            let mime = match super::image_kind(&bytes)? {
                "png" => "image/png",
                _ => "image/jpeg",
            };
            Some((mime.to_string(), bytes))
        })
        .take(MAX_REFERENCES)
        .collect()
}

/// A drawn picture as a thumbnail: the middle 16:9 of it at 1280×720, as a JPEG.
pub fn fit(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("The image model's picture could not be read: {e}"))?;
    let (w, h) = img.dimensions();
    if w < SMALLEST.0 || h < SMALLEST.1 {
        return Err(format!(
            "The image model drew {w}×{h}; a thumbnail needs at least {}×{}",
            SMALLEST.0, SMALLEST.1
        ));
    }
    // The widest 16:9 box in the middle.
    let (cw, ch) = if w * 9 >= h * 16 {
        (h * 16 / 9, h)
    } else {
        (w, w * 9 / 16)
    };
    let cropped = img.crop_imm((w - cw) / 2, (h - ch) / 2, cw, ch);
    let sized = cropped.resize_exact(OUT.0, OUT.1, image::imageops::FilterType::Lanczos3);
    let mut out = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 92);
    sized
        .to_rgb8()
        .write_with_encoder(encoder)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// How much the brightness varies across the picture at feed size (160×90): the standard
/// deviation of luminance, 0 (one flat colour) to 0.5.
pub fn small_contrast(bytes: &[u8]) -> Result<f64, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let small = img
        .resize_exact(160, 90, image::imageops::FilterType::Triangle)
        .to_luma8();
    let values: Vec<f64> = small.pixels().map(|p| p.0[0] as f64 / 255.0).collect();
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let var = values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len() as f64;
    Ok(var.sqrt())
}

/// A thumbnail drawn for a brief, ready to keep.
pub struct Generated {
    pub bytes: Vec<u8>,
    pub cost_usd: Option<f64>,
    /// What to look at before using it.
    pub notes: Vec<String>,
}

/// Draws a thumbnail for `brief` in `style`, with `photos` (label, MIME type, bytes) in it,
/// and fits it.
pub fn generate(
    brief: &str,
    style: &Style,
    style_folder: Option<&Path>,
    photos: &[(String, String, Vec<u8>)],
    model: &str,
    draw: &dyn Draw,
) -> Result<Generated, String> {
    if brief.trim().chars().count() < 10 {
        return Err("Describe the thumbnail: what it shows and its few words".into());
    }
    let refs = references(style, style_folder);
    let labels: Vec<String> = photos.iter().map(|p| p.0.clone()).collect();
    let mut sent: Vec<(String, Vec<u8>)> =
        photos.iter().map(|p| (p.1.clone(), p.2.clone())).collect();
    sent.extend(refs.iter().cloned());
    let drawn = draw.draw(
        model,
        &prompt(brief, style, &labels, !refs.is_empty()),
        &sent,
        "16:9",
    )?;
    finished(drawn)
}

/// A drawn picture made ready to keep, with what to look at first.
fn finished(drawn: Drawn) -> Result<Generated, String> {
    let bytes = fit(&drawn.bytes)?;
    let mut notes = Vec::new();
    let contrast = small_contrast(&bytes)?;
    if contrast < MIN_SMALL_CONTRAST {
        notes.push(format!(
            "At 160 px it is nearly one flat tone (contrast {contrast:.2}): it may not read in a feed"
        ));
    }
    Ok(Generated {
        bytes,
        cost_usd: drawn.cost_usd,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One picture from the brief in `AEROEDITS_PICTURE` by each model of
    /// `AEROEDITS_PICTURE_MODELS` (split by `,`), with `AEROEDITS_PICTURE_REFERENCE` as a photo
    /// to put in it, into `AEROEDITS_PICTURE_OUT`. Paid, on the real key.
    #[test]
    #[ignore = "paid: set AEROEDITS_PICTURE"]
    fn live_picture() {
        let var = |name: &str| std::env::var(name).unwrap();
        let draw = OpenRouter::from_keychain().expect("an OpenRouter key");
        let photo = std::fs::read(var("AEROEDITS_PICTURE_REFERENCE")).unwrap();
        let photos = [("image/jpeg".to_string(), photo)];
        let asked = prompt(
            &var("AEROEDITS_PICTURE"),
            &Style::default(),
            &["the photo".into()],
            false,
        );
        let models = var("AEROEDITS_PICTURE_MODELS");
        std::thread::scope(|scope| {
            for model in models.split(',') {
                let (draw, asked, photos) = (&draw, &asked, &photos);
                let out = Path::new(&var("AEROEDITS_PICTURE_OUT")).to_path_buf();
                scope.spawn(move || {
                    let started = std::time::Instant::now();
                    match draw.draw(model, asked, photos, "16:9") {
                        Ok(made) => {
                            let name = model.rsplit('/').next().unwrap();
                            let size = image::load_from_memory(&made.bytes).unwrap().dimensions();
                            std::fs::write(out.join(format!("{name}.img")), &made.bytes).unwrap();
                            println!(
                                "{model}: {size:?}, ${:?}, {:.0} s",
                                made.cost_usd,
                                started.elapsed().as_secs_f32()
                            );
                        }
                        Err(e) => println!("{model}: FAILED {e}"),
                    }
                });
            }
        });
    }
    use parking_lot::Mutex;

    /// A picture `w`×`h`: a dark ground with a light block (or flat, when `flat`), as PNG.
    fn picture(w: u32, h: u32, flat: bool) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, y| {
            if !flat && x < w / 2 && y > h / 4 && y < h * 3 / 4 {
                image::Rgb([240, 233, 218])
            } else {
                image::Rgb([28, 26, 22])
            }
        });
        let mut out = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    /// Answers with a fixed picture, as OpenRouter's reply would carry it, and keeps the asks.
    struct Fake {
        reply: serde_json::Value,
        asked: Mutex<Vec<serde_json::Value>>,
    }

    impl Fake {
        fn with(bytes: &[u8]) -> Self {
            let data = base64::engine::general_purpose::STANDARD.encode(bytes);
            Self {
                reply: serde_json::json!({
                    "choices": [{ "message": { "content": "", "images": [
                        { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{data}") } }
                    ] } }],
                    "usage": { "cost": 0.0665 }
                }),
                asked: Mutex::new(Vec::new()),
            }
        }
    }

    impl Draw for Fake {
        fn draw(
            &self,
            model: &str,
            prompt: &str,
            references: &[(String, Vec<u8>)],
            aspect: &str,
        ) -> Result<Drawn, String> {
            self.asked
                .lock()
                .push(request_body(model, prompt, references, aspect));
            picture_in(&self.reply)
        }
    }

    #[test]
    fn a_drawn_picture_becomes_a_1280_by_720_thumbnail_under_2_mb() {
        let style = crate::style::builtin()
            .into_iter()
            .find(|s| s.name == crate::style::AFTERGLOW)
            .unwrap();
        // What the model really sent in a live check: 1376×768.
        let fake = Fake::with(&picture(1376, 768, false));
        let made = generate(
            "A small humanoid robot mid-stride; the words WALKS FROM VIDEO",
            &style,
            None,
            &[],
            DEFAULT_MODEL,
            &fake,
        )
        .unwrap();
        assert_eq!(super::super::image_size(&made.bytes), Some((1280, 720)));
        assert!((made.bytes.len() as u64) < super::super::MAX_THUMBNAIL_BYTES);
        assert_eq!(made.cost_usd, Some(0.0665));
        assert!(made.notes.is_empty(), "{:?}", made.notes);
        let asked = fake.asked.lock()[0].clone();
        assert_eq!(asked["model"], DEFAULT_MODEL);
        assert_eq!(asked["image_config"]["aspect_ratio"], "16:9");
        let text = asked["messages"][0]["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("composed for 1536×864"));
        assert!(text.contains("WALKS FROM VIDEO"));
        assert!(
            text.contains(&style.roles(Default::default()).accent),
            "the style's accent"
        );
        assert!(
            text.contains("one of them slanted in a serif"),
            "the style's rules"
        );
        assert!(!text.contains("pictures attached"));
    }

    #[test]
    fn the_style_s_thumbnail_references_go_with_the_brief() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("thumb-1.png"), picture(64, 36, false)).unwrap();
        std::fs::write(dir.path().join("card.png"), picture(64, 36, false)).unwrap();
        let mut style = crate::style::Style::default();
        style.references = vec![
            crate::style::Reference {
                file: "card.png".into(),
                ..Default::default()
            },
            crate::style::Reference {
                file: "thumb-1.png".into(),
                thumbnail: true,
                ..Default::default()
            },
        ];
        let fake = Fake::with(&picture(1920, 1080, false));
        generate(
            "A robot and two words",
            &style,
            Some(dir.path()),
            &[],
            "m",
            &fake,
        )
        .unwrap();
        let asked = fake.asked.lock()[0].clone();
        let parts = asked["messages"][0]["content"].as_array().unwrap().clone();
        assert_eq!(parts.len(), 3, "the brief and the one numbered reference");
        assert_eq!(parts[1]["text"], "Picture 1:");
        assert!(parts[2]["image_url"]["url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));
        assert!(parts[0]["text"]
            .as_str()
            .unwrap()
            .contains("pictures attached"));
    }

    #[test]
    fn odd_shapes_are_cut_to_16_9_and_bad_pictures_are_refused_or_flagged() {
        // A square picture keeps its middle.
        let square = fit(&picture(1024, 1024, false)).unwrap();
        assert_eq!(super::super::image_size(&square), Some((1280, 720)));
        // Too small to enlarge.
        assert!(fit(&picture(600, 338, false))
            .unwrap_err()
            .contains("at least 640×360"));
        // A flat picture is kept but said to be hard to read at feed size.
        let flat = generate(
            "A flat dark nothing",
            &Style::default(),
            None,
            &[],
            "m",
            &Fake::with(&picture(1376, 768, true)),
        )
        .unwrap();
        assert!(flat.notes[0].contains("160 px"), "{:?}", flat.notes);
        // A reply without a picture says what the model said instead.
        let refused = picture_in(
            &serde_json::json!({ "choices": [{ "message": { "content": "I can't draw that." } }] }),
        );
        assert!(refused.err().unwrap().contains("I can't draw that."));
        assert!(generate(
            "short",
            &Style::default(),
            None,
            &[],
            "m",
            &Fake::with(&picture(1376, 768, false))
        )
        .is_err());
    }

    /// PUB-1 (9 Dec): photos from the library go first, each named in the prompt; the style's
    /// thumbnail references after them, said to be for the look.
    #[test]
    fn photos_go_in_first_with_their_labels_and_references_after() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("thumb-1.png"), picture(64, 36, false)).unwrap();
        let mut style = crate::style::Style::default();
        style.references = vec![crate::style::Reference {
            file: "thumb-1.png".into(),
            thumbnail: true,
            ..Default::default()
        }];
        let fake = Fake::with(&picture(1920, 1080, false));
        let face = (
            "George's face, smiling".to_string(),
            "image/jpeg".to_string(),
            vec![0xFF, 0xD8, 0xFF, 1],
        );
        generate(
            "George pointing at the words CUT IT ALL",
            &style,
            Some(dir.path()),
            &[face],
            "m",
            &fake,
        )
        .unwrap();
        let asked = fake.asked.lock()[0].clone();
        let parts = asked["messages"][0]["content"].as_array().unwrap().clone();
        assert_eq!(parts.len(), 5, "the brief, the photo, the reference");
        assert!(parts[2]["image_url"]["url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/jpeg"));
        assert_eq!(parts[3]["text"], "Picture 2:");
        assert!(parts[4]["image_url"]["url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png"));
        let text = parts[0]["text"].as_str().unwrap();
        assert!(text.contains("Put these in it"), "{text}");
        assert!(text.contains("1. George's face, smiling"), "{text}");
        assert!(
            text.contains("after picture 1 are earlier thumbnails"),
            "{text}"
        );
    }

    /// George, 26 Dec: a picture named in the request is the one that is meant, for both models.
    #[test]
    fn a_picture_has_one_number_in_the_request_the_list_and_what_is_sent() {
        let fake = Fake::with(&picture(1920, 1080, false));
        let better = "The man of picture 1 beside the car of picture 2, both huge, at sunset.";
        let improved = Improved::new(
            &fake,
            Box::new(Rewriter(Ok(better.into()), Mutex::new(Vec::new()))),
        );
        let photo = |name: &str, byte| (name.to_string(), "image/jpeg".to_string(), vec![byte]);
        let photos = [photo("My face", 1), photo("Red car", 2)];
        let looks = [("image/jpeg".to_string(), vec![3])];
        let base = picture(64, 36, false);
        let style = Style::default();
        let new = Ask {
            brief: "@1 beside @2, lettering like @3, for @GTA6 and me@1.com",
            photos: &photos,
            looks: &looks,
            ..Default::default()
        };
        draw_ask(&new, &style, None, "m", &fake).unwrap();
        // The text model rewrites the request, never what each picture is for.
        draw_ask(&new, &style, None, "m", &improved).unwrap();
        let change = Ask {
            brief: "put @2 on the left",
            from: Some(&base),
            looks: &[],
            ..new
        };
        draw_ask(&change, &style, None, "m", &fake).unwrap();
        let asked = fake.asked.lock().clone();
        let parts = |n: usize| {
            asked[n]["messages"][0]["content"]
                .as_array()
                .unwrap()
                .clone()
        };
        let text = |n: usize| parts(n)[0]["text"].as_str().unwrap().to_string();
        assert!(
            text(0).contains(
                "picture 1 beside picture 2, lettering like picture 3, for @GTA6 and me@1.com"
            ),
            "{}",
            text(0)
        );
        assert!(text(1).starts_with(better), "{}", text(1));
        for n in [0, 1] {
            assert!(text(n).contains("1. Subject: My face"), "{}", text(n));
            assert!(text(n).contains("2. Subject: Red car"), "{}", text(n));
            assert!(text(n).contains("3. Style only"), "{}", text(n));
        }
        // The bytes 1, 2 and 3 as base64, each right after its number.
        for (n, data) in ["AQ==", "Ag==", "Aw=="].iter().enumerate() {
            let parts = parts(0);
            assert_eq!(parts[1 + 2 * n]["text"], format!("Picture {}:", n + 1));
            let url = parts[2 + 2 * n]["image_url"]["url"].as_str().unwrap();
            assert!(url.ends_with(&format!(",{data}")), "{url}");
        }
        // On a change the thumbnail is picture 1, and what is added comes after it.
        assert!(text(2).contains("put picture 2 on the left"), "{}", text(2));
        assert!(
            text(2).contains("1. The thumbnail to change"),
            "{}",
            text(2)
        );
        assert!(text(2).contains("2. Subject: My face"), "{}", text(2));
        assert_eq!(
            parts(2)[4]["image_url"]["url"],
            parts(0)[2]["image_url"]["url"]
        );
        // A sketch goes last, so no number changes, and every drawing keeps its layout.
        let drawn = picture(128, 72, false);
        let sketched = Ask {
            sketch: Some(&drawn),
            version: 1,
            ..new
        };
        draw_ask(&sketched, &style, None, "m", &fake).unwrap();
        let content = fake.asked.lock().last().unwrap()["messages"][0]["content"].clone();
        let said = content[0]["text"].as_str().unwrap();
        assert!(said.contains("3. Style only: copy its lettering"), "{said}");
        assert!(said.contains("4. The layout sketch"), "{said}");
        assert!(said.contains("Keep the sketch's layout"), "{said}");
        assert!(!said.contains("Composition:"), "{said}");
        assert_eq!(content[7]["text"], "Picture 4:");
        assert_eq!(content.as_array().unwrap().len(), 9);
        let named = Ask {
            brief: "@4 smiling",
            ..sketched
        };
        assert!(named.check().is_err());
        let missing = Ask {
            brief: "@4 smiling",
            ..new
        };
        assert!(missing.check().unwrap_err().contains("@4"));
    }

    /// A text model that answers with a fixed prompt, or fails.
    struct Rewriter(Result<String, String>, Mutex<Vec<String>>);

    impl crate::ai::client::JsonModel for Rewriter {
        fn complete_json(
            &mut self,
            _system: &str,
            user: &str,
        ) -> Result<serde_json::Value, String> {
            self.1.lock().push(user.to_string());
            self.0.clone().map(|p| serde_json::json!({ "prompt": p }))
        }
        fn describe(&self) -> String {
            "test/rewriter".into()
        }
        fn spent_usd(&self) -> Option<f64> {
            Some(0.001 * self.1.lock().len() as f64)
        }
    }

    /// PUB-1 (9 Dec): every prompt is improved before the image model gets it; its cost joins
    /// the picture's; when the text model fails the prompt goes as it was.
    #[test]
    fn a_prompt_is_improved_before_it_is_drawn() {
        let fake = Fake::with(&picture(1920, 1080, false));
        let better = "A close portrait of a smiling man on the left third, the words CUT IT ALL huge on the right.";
        let improved = Improved::new(
            &fake,
            Box::new(Rewriter(Ok(better.into()), Mutex::new(Vec::new()))),
        );
        let made = generate(
            "George and the words CUT IT ALL",
            &Style::default(),
            None,
            &[],
            "m",
            &improved,
        )
        .unwrap();
        let asked = fake.asked.lock()[0].clone();
        assert_eq!(asked["messages"][0]["content"][0]["text"], better);
        assert_eq!(improved.last(), Some(Ok(better.to_string())));
        assert!(
            (made.cost_usd.unwrap() - 0.0675).abs() < 1e-9,
            "{:?}",
            made.cost_usd
        );
        // A failing text model: the plain prompt goes, and why is kept.
        let fake = Fake::with(&picture(1920, 1080, false));
        let improved = Improved::new(
            &fake,
            Box::new(Rewriter(Err("No key".into()), Mutex::new(Vec::new()))),
        );
        generate(
            "George and the words CUT IT ALL",
            &Style::default(),
            None,
            &[],
            "m",
            &improved,
        )
        .unwrap();
        let text = fake.asked.lock()[0]["messages"][0]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(
            text.contains("CUT IT ALL") && text.contains("composed for"),
            "{text}"
        );
        assert_eq!(improved.last(), Some(Err("No key".into())));
        // The user's own request, improved for them to read: what goes with it is said, and a
        // change is asked for in its own way.
        let mut model = Rewriter(Ok(" A shocked man, close. ".into()), Mutex::new(Vec::new()));
        let ask = Ask {
            brief: "me shocked",
            words: "NO WAY",
            ..Default::default()
        };
        let photos = [("My face".to_string(), "image/jpeg".to_string(), vec![1])];
        let ask = Ask {
            photos: &photos,
            ..ask
        };
        let text = improve_brief(&mut model, &ask).unwrap();
        assert_eq!(text, "A shocked man, close.");
        let sent = model.1.lock()[0].clone();
        assert!(
            sent.contains("me shocked") && sent.contains("NO WAY"),
            "{sent}"
        );
        assert!(
            sent.contains("1. Subject: My face") && !sent.contains("title"),
            "{sent}"
        );
        for wrong in [" ", "@2 looks shocked"] {
            let mut model = Rewriter(Ok(wrong.into()), Mutex::new(Vec::new()));
            assert!(improve_brief(&mut model, &ask).is_err(), "{wrong}");
        }
        // Too short an answer is not a prompt.
        let mut short = Rewriter(Ok("A man.".into()), Mutex::new(Vec::new()));
        assert!(improve(&mut short, "x", 2).is_err());
        assert!(short.1.lock()[0].contains("2 pictures are attached"));
    }
}
