//! `publish`: a video's title, description, tags and thumbnail, and uploading a finished
//! export to YouTube through Zernio (PUB-1, PUB-2). For every kind of video.
use super::tools::{params, schema, text, Ctx, Output, ToolDef};
use crate::commands::publish as pc;
use crate::publish::{Package, Place, Release};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

pub static TOOLS: [ToolDef; 1] = [ToolDef {
    name: "publish",
    description: "Any video's YouTube package (the user sees it on the Export page) and upload. \
        `target`: `video` (default) or a short's or clip's id. `op`: `read` (default); `set` \
        with `package` (only the fields given change); `thumbnail` with `atUs` (a frame of the edit; with `file`, of that \
        export), `image`, or `brief` (drawn in the project's style by an image model, about 7 \
        cents on OpenRouter; `photos`: `library` photo ids put in it); `keywords` with `seed` (the subject): what people search around \
        it, monthly volume and trend (Treg, about 2 cents), for the title's wording and tags; \
        `english`: English subtitles from the captions (new lines only), and title and \
        description unless set or `retitle` (about a cent); \
        `upload` with `file` (a finished export), `release` and `places`, only when the user \
        says so, with the release and places they named: a page opens with everything and it \
        goes up when the user presses the button there; `uploads` reads the status again; \
        `viewers` (free): where real viewers left the posted video (`link` if not posted here), \
        beside `check` `retention`'s guesses.",
    schema: schema::<PublishArgs>,
    read_only: false,
    run: publish,
}];

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum PublishOp {
    #[default]
    Read,
    Set,
    Thumbnail,
    Upload,
    Uploads,
    Keywords,
    Viewers,
    English,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct PublishArgs {
    /// read (default), set, thumbnail, upload or uploads.
    #[serde(default)]
    pub op: PublishOp,
    /// `video` (default) or a short's id.
    #[serde(default)]
    pub target: Option<String>,
    /// set: the fields to change.
    #[serde(default)]
    pub package: Option<PackageChange>,
    /// thumbnail, upload: a finished export (from export_status).
    #[serde(default)]
    pub file: Option<String>,
    /// thumbnail: the frame's time in that file, microseconds.
    #[serde(default)]
    pub at_us: Option<u64>,
    /// thumbnail: an image file instead (JPG or PNG, 1280×720 or larger).
    #[serde(default)]
    pub image: Option<String>,
    /// thumbnail: what to draw instead: the subject and its few words, exactly as spelled.
    #[serde(default)]
    pub brief: Option<String>,
    #[serde(default)]
    pub photos: Vec<String>,
    /// upload: "private", "draft", or {"kind": "scheduled", "at": time}.
    #[serde(default)]
    #[schemars(with = "Value")]
    pub release: Option<ReleaseArg>,
    /// keywords: the word or phrase to start from.
    #[serde(default)]
    pub seed: Option<String>,
    /// viewers: its YouTube link.
    #[serde(default)]
    pub link: Option<String>,
    /// upload: youtube (default), tiktok, instagram (9:16 only).
    #[serde(default)]
    pub places: Vec<Place>,
    #[serde(default)]
    pub retitle: bool,
}

/// A release by its plain name, or with its time.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum ReleaseArg {
    Named(String),
    Full(Release),
}

impl ReleaseArg {
    fn release(self) -> Result<Release, String> {
        match self {
            Self::Full(release) => Ok(release),
            Self::Named(name) => match name.trim().to_ascii_lowercase().as_str() {
                "private" => Ok(Release::Private),
                "draft" => Ok(Release::Draft),
                "scheduled" => Err(
                    "Give the time too: {\"kind\": \"scheduled\", \"at\": \"2027-01-05T17:00:00Z\"}"
                        .into(),
                ),
                other => Err(format!(
                    "`release` is private, scheduled or draft, not \"{other}\""
                )),
            },
        }
    }
}

/// `set`'s package: only the fields given change (the thumbnail has its own `op`).
#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageChange {
    /// At most 100 characters, the subject named early, the way people search it.
    #[serde(default)]
    pub title: Option<String>,
    /// What it covers, the chapters and the sources (no < or >).
    #[serde(default)]
    pub description: Option<String>,
    /// Names and spelling variants.
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    /// YouTube's "altered or synthetic content" label. On for faceless videos.
    #[serde(default)]
    pub ai_disclosure: Option<bool>,
    /// YouTube category, 28 is Science & Technology, 27 Education.
    #[serde(default)]
    pub category_id: Option<String>,
    /// tiktok, instagram: own caption (else title and tags).
    #[serde(default)]
    pub captions: Option<std::collections::BTreeMap<Place, String>>,
    /// Both empty removes them.
    #[serde(default)]
    pub english: Option<crate::publish::english::English>,
}

impl PackageChange {
    fn apply(self, mut package: Package) -> Package {
        if let Some(title) = self.title {
            package.title = title;
        }
        if let Some(description) = self.description {
            package.description = description;
        }
        if let Some(tags) = self.tags {
            package.tags = tags;
        }
        if let Some(on) = self.ai_disclosure {
            package.ai_disclosure = on;
        }
        if let Some(category) = self.category_id {
            package.category_id = Some(category).filter(|c| !c.trim().is_empty());
        }
        if let Some(captions) = self.captions {
            for (place, caption) in captions {
                if caption.trim().is_empty() || place == Place::Youtube {
                    package.captions.remove(&place);
                } else {
                    package.captions.insert(place, caption);
                }
            }
        }
        if let Some(english) = self.english {
            let empty = english.title.trim().is_empty() && english.description.trim().is_empty();
            package.english = (!empty).then_some(english);
        }
        package
    }
}

/// `read`'s fuller answer: the text itself, and the chapters when the description lacks them.
fn describe_full(view: &pc::PackageView) -> String {
    let mut out = describe(view);
    let description = view.package.description.trim();
    if !description.is_empty() {
        out.push_str(&format!("\nDescription:\n{description}"));
    }
    if let Some(english) = &view.package.english {
        out.push_str(&format!(
            "\nEnglish title: {}\nEnglish description:\n{}",
            english.title, english.description
        ));
    }
    if let Some(chapters) = &view.chapters {
        let first = chapters.lines().next().unwrap_or_default();
        if !view.package.description.contains(first) {
            out.push_str(&format!(
                "\nChapters, not in the description yet (add them at its end):\n{chapters}"
            ));
        }
    }
    out
}

fn describe(view: &pc::PackageView) -> String {
    let p = &view.package;
    let mut out = format!(
        "{}: title \"{}\" ({} chars); description {} chars; tags: {}; thumbnail: {}; AI label: {}.",
        view.target,
        p.title,
        p.title.chars().count(),
        p.description.chars().count(),
        if p.tags.is_empty() {
            "none".to_string()
        } else {
            p.tags.join(", ")
        },
        view.thumbnail_size
            .map_or("none".to_string(), |(w, h)| format!("{w}×{h}")),
        if p.ai_disclosure { "on" } else { "off" }
    );
    if let Some(problem) = &view.problem {
        out.push_str(&format!(" Not ready to upload: {problem}."));
    }
    for (place, caption) in &p.captions {
        out.push_str(&format!("\n{} caption: {caption}", place.name()));
    }
    if let Some(e) = &view.english {
        out.push_str(&format!(
            "\nSpoken in {}: {}",
            e.spoken,
            match (e.made, e.missing) {
                (false, _) => "no English subtitles yet (`op: english`)".to_string(),
                (true, 0) => format!("English subtitles for all {} lines", e.lines),
                (true, n) => format!(
                    "English subtitles miss {n} of {} lines (`op: english`)",
                    e.lines
                ),
            }
        ));
        if let Some(english) = &p.english {
            out.push_str(&format!("; English title \"{}\"", english.title));
        }
    }
    for u in &view.uploads {
        out.push_str(&format!(
            "\nUpload {} to {} ({:?}) {}: {}{}{}{}",
            u.id,
            u.place.name(),
            u.release,
            u.attempted_at.format("%Y-%m-%d %H:%M"),
            u.status,
            u.visibility
                .as_deref()
                .map_or(String::new(), |v| format!(", YouTube says {v}")),
            u.studio_link().map_or(String::new(), |l| format!(", {l}")),
            u.link
                .as_deref()
                .map_or(String::new(), |l| format!(", {l}"))
        ));
        if let Some(english) = &u.english {
            out.push_str(&format!("; English title: {english}"));
        }
    }
    out
}

/// The places and the account each goes to.
fn places_text(places: &[Place], ask: bool, root: Option<&std::path::Path>) -> String {
    places
        .iter()
        .map(|p| match p {
            Place::Youtube => format!("YouTube, {}", channel(ask, root)),
            other => format!(
                "{}, {}",
                other.name(),
                pc::place_account(*other).unwrap_or("no account yet (Settings, Accounts)".into())
            ),
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn channel(ask: bool, root: Option<&std::path::Path>) -> String {
    pc::upload_channel(ask, root).unwrap_or("no channel yet (File, Settings, Accounts)".into())
}

fn publish(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: PublishArgs = params(args)?;
    let target = args.target.unwrap_or_else(|| "video".into());
    // One call acts on one project: the one open when it starts.
    let handle = &match args.op {
        PublishOp::Keywords => String::new(),
        _ => pc::open_handle(ctx.state)?,
    };
    match args.op {
        PublishOp::Read => text(format!(
            "{}\nUploads go to: {}.",
            describe_full(&pc::publish_package_impl(ctx.state, handle, target)?),
            channel(false, pc::project_root(ctx.state, handle).ok().as_deref())
        )),
        PublishOp::Set => {
            let change = args.package.ok_or("Give `package`")?;
            let now = pc::publish_package_impl(ctx.state, handle, target.clone())?.package;
            let package = change.apply(now.clone());
            let changed = crate::publish::changed_fields(&now, &package);
            let view = pc::publish_package_save_impl(ctx.state, handle, target, package)?;
            pc::publish_mark_agent_impl(ctx.state, handle, &view.target, &changed)?;
            ctx.host.package_changed(&view.target);
            let mut out = format!("Saved. {}", describe(&view));
            if !view.respelled.is_empty() {
                out.push_str(&format!(
                    "\nSpelled the channel's way: {}.",
                    view.respelled.join(", ")
                ));
            }
            text(out)
        }
        PublishOp::Thumbnail if args.brief.is_some() => {
            let made = pc::publish_thumbnail_generate_impl(
                ctx.state,
                handle,
                target,
                args.brief.unwrap_or_default(),
                args.photos,
                None,
            )?;
            pc::publish_mark_agent_impl(ctx.state, handle, &made.view.target, &["thumbnail"])?;
            ctx.host.package_changed(&made.view.target);
            let mut out = format!(
                "Thumbnail drawn by {}{}. {}",
                made.model,
                made.cost_usd
                    .map_or(String::new(), |c| format!(" (${c:.3})")),
                describe(&made.view)
            );
            for note in &made.notes {
                if note.starts_with("Prompt ") {
                    out.push_str(&format!("\n{note}"));
                } else {
                    out.push_str(&format!("\nLook: {note}"));
                }
            }
            text(out)
        }
        PublishOp::Thumbnail => {
            let view = match (args.image, args.file) {
                (Some(image), _) => {
                    pc::publish_thumbnail_file_impl(ctx.state, handle, target, image)?
                }
                (None, Some(file)) => pc::publish_thumbnail_frame_impl(
                    ctx.state,
                    handle,
                    target,
                    file,
                    args.at_us.ok_or("Give `atUs`, the frame's time")?,
                )?,
                (None, None) => pc::publish_thumbnail_edit_impl(
                    ctx.state,
                    handle,
                    target,
                    args.at_us.ok_or(
                        "Give `atUs` (a frame of the edit), `file` and `atUs`, or `image`",
                    )?,
                )?,
            };
            pc::publish_mark_agent_impl(ctx.state, handle, &view.target, &["thumbnail"])?;
            ctx.host.package_changed(&view.target);
            text(format!("Thumbnail set. {}", describe(&view)))
        }
        PublishOp::Upload => {
            let file = args.file.ok_or("Give `file`: the finished export")?;
            let release = args
                .release
                .ok_or("Give `release`: the one the user named")?
                .release()?;
            let ask = pc::upload_ask(ctx.state, handle, target, file, release, args.places)?;
            let to = places_text(
                &ask.places,
                true,
                pc::project_root(ctx.state, handle).ok().as_deref(),
            );
            // With a window the user sees it all once more and starts it themself (PUB-4).
            if ctx.host.has_window() {
                ctx.host.upload_asked(&ask);
                return text(format!(
                    "Not uploaded yet. The page with the finished video, thumbnail, title, \
                     captions and places ({to}) is open in the app: tell the user to look it \
                     over and press the button. `uploads` says when it is up."
                ));
            }
            let mut lines = Vec::new();
            for place in &ask.places {
                let sent = pc::publish_upload_impl(
                    ctx.state,
                    handle,
                    ask.target.clone(),
                    ask.file.clone(),
                    ask.release.clone(),
                    *place,
                    &|step| ctx.progress(0.5, step),
                );
                lines.push(match sent {
                    Ok(u) => format!(
                        "{}: {}{}{}",
                        place.name(),
                        u.status,
                        u.visibility
                            .as_deref()
                            .map_or(String::new(), |v| format!(", YouTube says {v}")),
                        u.studio_link()
                            .or(u.link.clone())
                            .map_or(String::new(), |l| format!(", {l}"))
                    ),
                    Err(e) => format!("{}: not sent: {e}", place.name()),
                });
            }
            text(format!(
                "Sent to {to}.\n{}\nThe ads setting can be checked in YouTube Studio.",
                lines.join("\n")
            ))
        }
        PublishOp::Keywords => {
            let seed = args.seed.ok_or("Give `seed`")?;
            let (keywords, cost) = crate::commands::faceless::keyword_suggestions_impl(&seed)?;
            let lines = keywords
                .iter()
                .map(|k| {
                    format!(
                        "- {}: {:.0}/month{}{}",
                        k.keyword,
                        k.volume,
                        k.trend.map_or(String::new(), |t| format!(
                            ", {}{:.0}% over 3 months",
                            if t >= 1.0 { "+" } else { "" },
                            (t - 1.0) * 100.0
                        )),
                        k.difficulty
                            .map_or(String::new(), |d| format!(", difficulty {d:.0}"))
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            text(format!(
                "{lines}\n({} through Treg.)",
                crate::faceless::treg::dollars(cost)
            ))
        }
        PublishOp::Viewers => {
            let view = pc::viewers_fetch_impl(ctx.state, handle, args.link)?;
            ctx.host.viewers_changed();
            text(crate::publish::viewers::text(&view))
        }
        PublishOp::English => {
            let made = pc::publish_english_impl(ctx.state, handle, target, args.retitle)?;
            if made.titled {
                pc::publish_mark_agent_impl(ctx.state, handle, &made.view.target, &["english"])?;
            }
            ctx.host.package_changed(&made.view.target);
            let cost = made
                .cost_usd
                .map_or("cost not given".to_string(), |c| format!("${c:.3}"));
            text(format!(
                "English subtitles: {} lines translated, {} kept ({}, {cost}).{} {}",
                made.translated,
                made.kept,
                made.model,
                if made.titled {
                    " English title and description translated: read them and fix what reads wrong with `set`."
                } else {
                    ""
                },
                describe(&made.view)
            ))
        }
        PublishOp::Uploads => {
            let view = pc::publish_package_impl(ctx.state, handle, target.clone())?;
            for u in view.uploads.iter().filter(|u| u.post_id.is_some()) {
                let _ = pc::publish_refresh_impl(ctx.state, handle, u.id.clone());
            }
            text(describe(&pc::publish_package_impl(
                ctx.state, handle, target,
            )?))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::tests_support::lesson;
    use serde_json::json;

    fn call(ctx: &Ctx, args: Value) -> String {
        match publish(ctx, args).unwrap().remove(0) {
            Output::Text(text) => text,
            _ => panic!("not text"),
        }
    }

    /// Dogfood 30 Nov: setting the description alone wiped the title an earlier call set.
    #[test]
    fn set_changes_only_the_fields_given() {
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "test", false);
        call(
            &ctx,
            json!({ "op": "set", "package": { "title": "Set up a project", "tags": ["editor"] } }),
        );
        let out = call(
            &ctx,
            json!({ "op": "set", "package": { "description": "How to start." } }),
        );
        assert!(out.contains("title \"Set up a project\""), "{out}");
        assert!(out.contains("tags: editor;"), "{out}");
        let out = call(&ctx, json!({ "op": "set", "package": { "tags": [] } }));
        assert!(
            out.contains("tags: none;") && out.contains("description 13 chars"),
            "{out}"
        );
        let read = call(&ctx, json!({}));
        assert!(read.contains("\nDescription:\nHow to start."), "{read}");
        assert!(publish(&ctx, json!({ "op": "set", "package": { "titel": "x" } })).is_err());
    }

    /// PUB-4: what an agent set is marked until the user changes it, and an upload it asks for
    /// opens the page instead of going up. "private" is a release by its plain name.
    #[test]
    fn an_agents_words_are_marked_and_its_upload_waits_for_the_user() {
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "test", false);
        let handle = pc::open_handle(ctx.state).unwrap();
        let marks = || {
            pc::publish_package_impl(ctx.state, &handle, "video".into())
                .unwrap()
                .package
                .agent_set
        };
        call(
            &ctx,
            json!({ "op": "set", "package": { "title": "By the agent", "tags": ["gta"] } }),
        );
        assert_eq!(marks(), ["title", "tags"]);
        // The user's own change takes the mark off that field alone, even with an old draft.
        let mut mine = pc::publish_package_impl(ctx.state, &handle, "video".into())
            .unwrap()
            .package;
        mine.title = "By me".into();
        mine.description = "What it covers".into();
        mine.agent_set = vec!["title".into(), "description".into()];
        pc::publish_package_save_impl(ctx.state, &handle, "video".into(), mine).unwrap();
        assert_eq!(marks(), ["tags"]);
        // The upload.
        let file = dir.path().join("out.mp4");
        let ask = |release: Value| {
            publish(
                &ctx,
                json!({ "op": "upload", "file": file.to_string_lossy(), "release": release }),
            )
        };
        assert!(ask(json!("private"))
            .unwrap_err()
            .contains("export the video first"));
        std::fs::write(&file, b"a video").unwrap();
        assert!(ask(json!("public"))
            .unwrap_err()
            .contains("private, scheduled or draft"));
        assert!(ask(json!("scheduled"))
            .unwrap_err()
            .contains("Give the time"));
        assert!(
            ask(json!({ "kind": "scheduled", "at": "2020-01-01T00:00:00Z" }))
                .unwrap_err()
                .contains("passed")
        );
        for release in [json!("private"), json!({ "kind": "private" })] {
            let Output::Text(said) = ask(release).unwrap().remove(0) else {
                panic!("not text")
            };
            assert!(said.starts_with("Not uploaded yet."), "{said}");
        }
        let view = pc::publish_package_impl(ctx.state, &handle, "video".into()).unwrap();
        assert!(view.uploads.is_empty(), "nothing was sent");
    }

    #[test]
    fn read_lists_the_chapters_until_the_description_has_them() {
        let chapters = "0:00 Start\n0:12 Name it\n0:30 Add a recording".to_string();
        let mut view = pc::PackageView {
            target: "video".into(),
            package: Package {
                description: "How to start.".into(),
                ..Package::default()
            },
            thumbnail_data: None,
            thumbnail_size: None,
            problem: None,
            uploads: vec![],
            chapters: Some(chapters.clone()),
            respelled: vec![],
            english: None,
        };
        let out = describe_full(&view);
        assert!(
            out.ends_with(&format!("(add them at its end):\n{chapters}")),
            "{out}"
        );
        view.package.description = format!("How to start.\n\n{chapters}");
        assert!(!describe_full(&view).contains("not in the description"));
    }
}
