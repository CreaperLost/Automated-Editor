//! `library`: the user's styles, presets and favourite layouts, kept by the app for every
//! project, in one tool (instead of one tool per kind and per operation, to keep the tool list
//! short). What a project picks from them is one undo step; changing one changes it app-wide.
use super::actions::{applied, opened, plural};
use super::tools::{params, pretty, schema, text, with_reader, Ctx, Output, ToolDef};
use crate::commands;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Style,
    Preset,
    Layout,
    Sound,
    Meme,
    Music,
    Image,
    Photo,
    Character,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    #[default]
    List,
    Show,
    Use,
    Set,
    Remove,
    Preview,
    Check,
    BringInLine,
    Save,
    Reset,
    ProposeRule,
    Suggest,
    Propose,
    Versions,
    Restore,
    Draw,
    Cues,
    Score,
    Part,
    Look,
    Kit,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryArgs {
    /// style, preset, layout, sound, meme, music, image, photo or character.
    pub kind: Kind,
    /// list (default), show, use (in this project), set, remove; each kind's others are in
    /// the tool's description.
    #[serde(default)]
    pub op: Op,
    /// Which one; for show, set and preview the project's when left out.
    #[serde(default)]
    pub name: Option<String>,
    /// set / preview: only the fields to change, as in `show` (null takes one back to the
    /// built-in value), such as {"parts": {"motion": "snappy"}}; part: the whole part.
    #[serde(default)]
    pub set: Option<Value>,
    #[serde(default)]
    pub color_set: Option<String>,
    /// set / save: save as a new one under this name (a built-in is never changed: without
    /// it the change goes into a copy, "My <name>").
    #[serde(default)]
    pub save_as: Option<String>,
    /// Presets, save: this edit, as the user approved it, becomes a saved workflow. When the
    /// usual steps don't apply, one each, in the user's words.
    #[serde(default)]
    pub exceptions: Option<Vec<String>>,
    /// Presets, save: what must hold before export, one each.
    #[serde(default)]
    pub checks: Option<Vec<String>>,
    /// Presets, save: what the user approved, in a line.
    #[serde(default)]
    pub note: Option<String>,
    /// Presets, restore: which version (`versions` lists them).
    #[serde(default)]
    pub version: Option<u32>,
    /// propose_rule: the rule, in the user's words.
    #[serde(default)]
    pub rule: Option<String>,
    /// propose_rule: what the user did or said that taught it.
    #[serde(default)]
    pub example: Option<String>,
    /// Presets, use: what the preset is for: `video` (default), or the project's new `shorts`
    /// (from a take) or new `clips` (cut from the video).
    #[serde(default, rename = "for")]
    pub target: crate::commands::preset::PresetTarget,
    /// Presets, reset: only this part (captions, layout, zoomSettings, audio, layouts).
    #[serde(default)]
    pub part: Option<String>,
    /// Styles, propose: image or clip files (full paths), graphics library items (id or
    /// name) or `video_research` ids, to make a style from. Characters, save: look pictures.
    #[serde(default)]
    pub references: Vec<String>,
    /// Styles, propose: the user's own words about the look they want.
    #[serde(default)]
    pub brief: Option<String>,
    /// Sounds and music, list: words its name or tags hold (`whoosh`, `riser hit`, `calm`).
    #[serde(default)]
    pub query: Option<String>,
    /// Sounds (their peak) and music, use: where it lands (edited microseconds)...
    #[serde(default)]
    pub at_us: Option<u64>,
    /// ...or at a word (id from transcript_get).
    #[serde(default)]
    pub at_word: Option<String>,
    #[serde(default)]
    pub until_us: Option<u64>,
    /// Music, use: in at full, stopped dead at `untilUs`.
    #[serde(default)]
    pub hard: bool,
    /// Music, score: each to the next.
    #[serde(default)]
    pub moods: Vec<MoodArg>,
    /// Music, use: into a short (id or title), at `atUs`.
    #[serde(default)]
    pub short: Option<String>,
    /// Images, use and draw: the graphic (id) the picture goes into.
    #[serde(default)]
    pub graphic: Option<String>,
    /// Images, use: a PNG or JPEG (full path) instead of `name`: a screenshot, a picture of
    /// the user's.
    #[serde(default)]
    pub file: Option<String>,
    /// Images, use: a web `file`'s own page, its licence read there (PD, CC0, CC BY).
    #[serde(default)]
    pub page: Option<String>,
    /// Images, use: a public page's address, into a `website` graphic.
    #[serde(default)]
    pub site: Option<String>,
    /// Images, use a `site`: the part to box, in the page's words.
    #[serde(default)]
    pub focus: Option<String>,
    /// Images, draw: recreation or illustration, shown on it, for a real person, place, document.
    #[serde(default)]
    pub mark: Option<String>,
    /// Images, use a `file`: who to credit ("" for the user's own or one you made).
    #[serde(default)]
    pub source: Option<String>,
    /// Images, list: broadsheet, light, dark, editorial, neon or all; default the project
    /// style's.
    #[serde(default)]
    pub look: Option<String>,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct MoodArg {
    #[serde(default)]
    pub at_us: Option<u64>,
    #[serde(default)]
    pub at_word: Option<String>,
    /// Tag words: `calm`, `tense`.
    pub mood: String,
}

pub static TOOLS: [ToolDef; 1] = [ToolDef {
    name: "library",
    description: "The user's styles (how graphics, captions and the frame look, move and \
        sound), presets (what the app does for a kind of video: cleanup, \
        captions, zooms, layouts, shorts, export, the method you follow) and favourite \
        layouts, kept for every project. `op`: list, show (a style's brief: read it before \
        making graphics), use (this project takes it, `colorSet` light or dark: one undo step), set (change fields \
        app-wide, every project using it follows: ask the user first; a built-in goes into a \
        copy), remove (at the user's word). Styles also: preview (stills of the video's \
        graphics with `set` applied, changing nothing: show the user before set), check (the \
        style's fonts, graphics and sounds; with a project, graphics not following it), \
        bring_in_line (one batch rewriting those graphics), propose (a new style from \
        `references`: shows them to you and the steps; saves nothing), look (the look check: \
        the video in its style and 2 more, or `references` names), kit (`references`: a folder of HTML graphics or \
        `video_research` ids, measured into parts) and part (`part` \
        colours, type, motion or ground: list, show, save with `set`). \
        Presets also: save (the project's settings into its preset, or a new one: \
        `saveAs`; with `exceptions`, `checks`, `note` it is a workflow the user approved on this \
        edit: only at their word), versions and restore (`version`: each change to one is a new \
        version), reset (the project's changes back), propose_rule (`rule`, `example`: the \
        user accepts it in the Agent panel). Both also: suggest (`set` or `rule`, `example`: a \
        pattern across projects, for the user to accept). Sounds (CC0 and the user's own): list (`query`), use (`name` = id, at `atUs`/`atWord`), cues \
        (each graphic gets the sound its template names where none plays yet). Memes (the user's silent reaction clips over the whole frame): list, use (to `untilUs`). Music \
        (CC0 beds by mood): the same, until `untilUs` or the end, kept under the speech; score (`moods`: all of it at once). \
        Images (still pictures for graphics, one set per look so a video keeps one; sourced \
        flags, maps, wordmarks and portraits with every look): list (the project style's look \
        unless `look`; no `query`: its groups; `query`: what the beat shows), show (`name` = \
        a picture or a group: a board of them), use (`name` into `graphic`: copied into its \
        folder as one undo step; or a `file` and its `source`; or a web `file` and its `page`; or \
        a page's `site` into a `website` graphic), \
        draw (`brief`: drawn in the look, paid, about 4 cents, only where no library picture \
        fits; `mark`). Photos (the user's \
        own, for thumbnails): list/show (a board), save (`file`, `note` what it is: only the \
        user's), remove. Characters (a series' cast): list, show, save (`name`, `set` {voice, \
        note, makers: {<shot maker>: {settings} or null}}, `references` pictures; again \
        changes it), remove.",
    schema: schema::<LibraryArgs>,
    read_only: false,
    run: library,
}];

fn library(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: LibraryArgs = params(args)?;
    match args.kind {
        Kind::Style => style(ctx, args),
        Kind::Preset => super::presets::library(ctx, args),
        Kind::Layout => layout(args),
        Kind::Sound => sound(ctx, args),
        Kind::Meme => meme(ctx, args),
        Kind::Music => music(ctx, args),
        Kind::Image => image(ctx, args),
        Kind::Photo => photo(args),
        Kind::Character => character(args),
    }
}

/// `kind: character` (GEN-2): a series' cast, each with its voice, looks and maker blocks.
fn character(args: LibraryArgs) -> Result<Vec<Output>, String> {
    use crate::character_library as characters;
    let dir = characters::dir();
    let shown = |c: &characters::Character| {
        let looks: Vec<String> = c
            .looks
            .iter()
            .map(|l| characters::look_path(&dir, c, l).display().to_string())
            .collect();
        serde_json::to_string_pretty(&json!({
            "name": c.name,
            "voice": c.voice,
            "note": c.note,
            "looks": looks,
            "makers": c.makers,
        }))
        .unwrap_or_default()
    };
    match (args.op, args.name) {
        (Op::List, None) => {
            let all = characters::list(&dir);
            if all.is_empty() {
                return text(
                    "No characters yet: `op: save` with `name`, `set` {voice, makers} and \
                     `references` (look pictures)."
                        .to_string(),
                );
            }
            text(
                all.iter()
                    .map(|c| {
                        format!(
                            "- {} (voice {}{}){}",
                            c.name,
                            if c.voice.is_empty() { "none" } else { &c.voice },
                            if c.makers.is_empty() {
                                String::new()
                            } else {
                                format!(
                                    "; {}",
                                    c.makers.keys().cloned().collect::<Vec<_>>().join(", ")
                                )
                            },
                            if c.note.is_empty() {
                                String::new()
                            } else {
                                format!(": {}", c.note)
                            }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        }
        (Op::List | Op::Show, Some(which)) => text(shown(&characters::find(&dir, &which)?)),
        (Op::Save, Some(name)) => {
            let change: characters::Change = match args.set {
                Some(set) => serde_json::from_value(set)
                    .map_err(|e| format!("`set` takes voice, note and makers: {e}"))?,
                None => Default::default(),
            };
            let looks: Vec<std::path::PathBuf> = args
                .references
                .iter()
                .map(std::path::PathBuf::from)
                .collect();
            let saved = characters::save(&dir, &name, change, &looks)?;
            text(format!(
                "Saved character {}:\n{}",
                saved.name,
                shown(&saved)
            ))
        }
        (Op::Remove, Some(which)) => {
            let gone = characters::remove(&dir, &which)?;
            text(format!("Removed character {}.", gone.name))
        }
        (Op::Show | Op::Save | Op::Remove, None) => Err("Give the character's `name`".into()),
        _ => Err("Characters take list, show, save or remove".into()),
    }
}

/// `kind: photo` (PUB-1): the user's own pictures for thumbnails.
fn photo(args: LibraryArgs) -> Result<Vec<Output>, String> {
    use crate::photo_library as photos;
    let dir = photos::dir();
    match args.op {
        Op::List | Op::Show => {
            let shown: Vec<photos::Photo> = match &args.name {
                Some(which) => vec![photos::find(&dir, which)?],
                None => photos::list(&dir),
            };
            if shown.is_empty() {
                return text(
                    "The photo library is empty: ask the user for pictures of themselves, their \
                     product or screens (`op: save` with `file` and `note`, what it is)."
                        .to_string(),
                );
            }
            let mut lines = vec!["Photos, numbered as on the board:".to_string()];
            lines.extend(shown.iter().enumerate().map(|(n, p)| {
                let copied = match p.kind {
                    photos::PhotoKind::Look => " (a look to copy)",
                    photos::PhotoKind::Thing => "",
                };
                format!("{}. {}: {}{copied}", n + 1, p.id, p.label)
            }));
            Ok(vec![
                Output::Png(photos::board(&dir, &shown)?),
                Output::Text(lines.join("\n")),
            ])
        }
        Op::Save => {
            let file = args.file.ok_or("Give `file`, the picture (full path)")?;
            let label = args
                .note
                .ok_or("Give `note`: what the picture is, as the image model will read it")?;
            let added = photos::add(&dir, std::path::Path::new(&file), &label)?;
            text(format!("Saved photo {}: {}.", added.id, added.label))
        }
        Op::Remove => {
            let which = args.name.ok_or("Give `name`, the photo's id")?;
            let gone = photos::remove(&dir, &which)?;
            text(format!("Removed photo {}.", gone.id))
        }
        _ => Err("Photos take list, show, save or remove".into()),
    }
}

/// One picture as a line: id, size, what it depicts, where it goes; * when its licence asks
/// for credit or isn't known.
fn image_line(image: &crate::image_library::Image) -> String {
    let size = match (image.width, image.height) {
        (Some(w), Some(h)) => format!("{w}x{h}"),
        _ => "svg".into(),
    };
    format!(
        "{}{} {size}: {}. {}",
        image.id,
        if image.free() { "" } else { "*" },
        image.depicts.trim_end_matches('.'),
        image.placement
    )
}

const UNFREE_NOTE: &str = "* real material from elsewhere whose licence asks for credit or a \
    check (its `rights` in show): not without the user's word, and credit as it says.";

/// The looks `list` shows, and why: `look` (or `all`), else the project style's, else all.
fn image_looks(ctx: &Ctx, look: Option<&str>) -> Result<(Vec<String>, String), String> {
    use crate::image_library as images;
    let all = || {
        images::catalog()
            .looks
            .iter()
            .map(|l| l.id.clone())
            .collect::<Vec<_>>()
    };
    match look.map(str::trim).filter(|l| !l.is_empty()) {
        Some(l) if l.eq_ignore_ascii_case("all") => Ok((all(), "every look".into())),
        Some(l) => {
            let found = images::look(l).ok_or_else(|| {
                format!("No look {l}; the looks are {} (or all)", all().join(", "))
            })?;
            Ok((vec![found.id.clone()], format!("look {}", found.id)))
        }
        None => match with_reader(ctx.state, |r| {
            Ok((
                images::look_of(r.document(), None),
                r.document().style.clone(),
            ))
        })
        .ok()
        {
            Some((found, style)) => {
                let whose = if found.id == images::INK {
                    "a faceless video's".to_string()
                } else {
                    format!("style {}'s", crate::style::store::resolve(&style).name)
                };
                Ok((
                    vec![found.id.clone()],
                    format!(
                        "look {} ({whose}; `look` for another, all for every one)",
                        found.id
                    ),
                ))
            }
            None => Ok((all(), "every look (no project open)".into())),
        },
    }
}

/// The words said while graphic `asset_id` plays (its first clip), times from its start.
fn site_words(ctx: &Ctx, asset_id: &str) -> Result<Vec<(u64, String)>, String> {
    let span = with_reader(ctx.state, |reader| {
        let document = reader.document();
        Ok(document
            .sequence
            .clips()
            .map(|(_, clip)| clip)
            .filter(|clip| clip.asset == asset_id)
            .min_by_key(|clip| clip.start_us)
            .map(|clip| (clip.start_us, clip.end_us())))
    })?;
    let Some((start, end)) = span else {
        return Ok(Vec::new());
    };
    let words = super::actions::speech(ctx, None)
        .map(|speech| speech.words())
        .unwrap_or_default();
    Ok(words
        .into_iter()
        .filter(|(at, _, _, _)| (start..end).contains(at))
        .map(|(at, _, _, text)| (at - start, text))
        .collect())
}

fn image(ctx: &Ctx, args: LibraryArgs) -> Result<Vec<Output>, String> {
    use crate::image_library as images;
    match args.op {
        Op::List => {
            let (looks, why) = image_looks(ctx, args.look.as_deref())?;
            let wanted: Vec<&str> = looks.iter().map(String::as_str).collect();
            let query = args.query.as_deref().unwrap_or_default();
            if query.trim().is_empty() {
                let shown = |look: &str| wanted.contains(&look) || look == images::SOURCED;
                let mut lines = vec![format!(
                    "Pictures of {why}, in groups (group, count, matched on; `query` finds \
                     pictures, `show` a group shows them):"
                )];
                for look in images::catalog().looks.iter().filter(|l| shown(&l.id)) {
                    lines.push(format!("{}: {}", look.id, look.description));
                    for topic in images::catalog()
                        .topics
                        .iter()
                        .filter(|t| t.look == look.id)
                    {
                        if topic.id != look.id {
                            lines.push(format!(" {}: {}", topic.id, topic.description));
                        }
                        lines.extend(topic.groups.iter().map(|g| {
                            format!(
                                "  {}/{} {}{}: {}",
                                topic.id,
                                g.id,
                                g.count,
                                if g.sourced { "*" } else { "" },
                                if g.terms.is_empty() {
                                    g.description.clone()
                                } else {
                                    g.terms.join(", ")
                                }
                            )
                        }));
                    }
                }
                lines.push(UNFREE_NOTE.into());
                return text(lines.join("\n"));
            }
            let found = images::search(query, Some(&wanted));
            if found.is_empty() {
                return text(format!(
                    "No picture of {why} matches \"{query}\". `list` with no query shows its \
                     groups."
                ));
            }
            let mut lines = vec![format!(
                "{} of {why} for \"{query}\", best first{}:",
                plural(found.len(), "picture"),
                if found.len() > images::MAX_FOUND {
                    format!(" (the first {})", images::MAX_FOUND)
                } else {
                    String::new()
                }
            )];
            lines.extend(found.iter().take(images::MAX_FOUND).map(|i| image_line(i)));
            if found.iter().any(|i| !i.free()) {
                lines.push(UNFREE_NOTE.into());
            }
            text(lines.join("\n"))
        }
        Op::Show => {
            let name = args
                .name
                .ok_or("Give a picture's id or a group's (as `list` names them) as `name`")?;
            let shown: Vec<&images::Image> = match images::group(&name) {
                Some((_, _, found)) => found,
                None => vec![images::find(&name)?],
            };
            let mut lines: Vec<String> = shown.iter().map(|i| image_line(i)).collect();
            for image in shown.iter().filter(|i| !i.free()) {
                lines.push(format!(
                    "{}: {} ({}).",
                    image.id,
                    image.rights.as_deref().unwrap_or("its licence isn't known"),
                    image.licence.source.as_deref().unwrap_or("no source")
                ));
            }
            let board = images::board(&shown)?;
            Ok(vec![Output::Text(lines.join("\n")), Output::Jpeg(board)])
        }
        Op::Use if args.site.is_some() => {
            let graphic = args
                .graphic
                .ok_or("Give the `graphic` (id of a `website` graphic) the page goes into")?;
            let url = args.site.unwrap_or_default();
            let before = opened(ctx)?;
            let words = site_words(ctx, &graphic)?;
            let (brought, notes) = commands::graphics::project_graphic_site_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                graphic.clone(),
                &url,
                args.focus.as_deref(),
                &words,
            )?;
            let mut lines = vec![format!(
                "The page is in graphic {graphic} as {} ({}x{} px).",
                brought.src, brought.width, brought.height
            )];
            lines.extend(notes);
            text(applied(ctx, "library", &before, lines)?)
        }
        Op::Use if args.page.is_some() => {
            let graphic = args
                .graphic
                .ok_or("Give the `graphic` (id) the picture goes into")?;
            let url = args
                .file
                .ok_or("Give the picture's web address as `file` (the image itself)")?;
            let page = args.page.unwrap_or_default();
            let before = opened(ctx)?;
            let (brought, licence) = commands::graphics::project_graphic_picture_web_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                graphic.clone(),
                &url,
                &page,
                &commands::graphics::Web,
            )?;
            let mut lines = brought_lines(&graphic, &brought, Some(true));
            lines.pop();
            lines.push(if licence.credit.is_empty() {
                format!("{} on its page: no credit needed.", licence.name)
            } else {
                format!(
                    "{} on its page: \"{}\" goes into the description at upload.",
                    licence.name, licence.credit
                )
            });
            text(applied(ctx, "library", &before, lines)?)
        }
        Op::Use if args.file.is_some() => {
            let graphic = args
                .graphic
                .ok_or("Give the `graphic` (id) the picture goes into")?;
            let source = args.source.ok_or(
                "Say who to credit as `source` (\"Screenshot: example.com\"), or \"\" when \
                 the picture is the user's own or you made it",
            )?;
            let credited = !source.trim().is_empty();
            let before = opened(ctx)?;
            let brought = commands::graphics::project_graphic_picture_file_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                graphic.clone(),
                std::path::Path::new(args.file.as_deref().unwrap_or_default()),
                source,
            )?;
            text(applied(
                ctx,
                "library",
                &before,
                brought_lines(&graphic, &brought, Some(credited)),
            )?)
        }
        Op::Draw => {
            let graphic = args
                .graphic
                .ok_or("Give the `graphic` (id) the picture goes into")?;
            let brief = args
                .brief
                .ok_or("Describe the picture in `brief`: what it shows")?;
            let before = opened(ctx)?;
            let brought = commands::graphics::project_graphic_picture_draw_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                graphic.clone(),
                brief,
                args.mark,
                None,
            )?;
            text(applied(
                ctx,
                "library",
                &before,
                brought_lines(&graphic, &brought, None),
            )?)
        }
        Op::Use => {
            let image = images::find(
                args.name
                    .as_deref()
                    .ok_or("Give the picture's id as `name`")?,
            )?;
            let graphic = args
                .graphic
                .ok_or("Give the `graphic` (id) the picture goes into")?;
            let before = opened(ctx)?;
            let (_, shown) = commands::graphics::project_graphic_picture_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                graphic.clone(),
                &image.src(),
                image.bytes(),
                None,
            )?;
            let mut lines = vec![format!(
                "Copied {} into graphic {graphic}{}{}.",
                image.id,
                if shown {
                    " as its `picture`".to_string()
                } else {
                    format!(": use it as src=\"{}\"", image.src())
                },
                match (image.width, image.height) {
                    (Some(w), Some(h)) => format!(" ({w}x{h})"),
                    _ => String::new(),
                }
            )];
            if !image.free() {
                lines.push(format!(
                    "Its licence asks: {}. Only with the user's word; `check` flags it.",
                    image.rights.as_deref().unwrap_or("its licence isn't known")
                ));
            }
            let (ours, _) = image_looks(ctx, None)?;
            if image.look != images::SOURCED && !ours.contains(&image.look) {
                lines.push(format!(
                    "It is drawn for the {} look, not this project's ({}): a video keeps one \
                     look, so `check` flags it.",
                    image.look,
                    ours.join(", ")
                ));
            }
            text(applied(ctx, "library", &before, lines)?)
        }
        _ => Err("Images take `op` list, show, use or draw".into()),
    }
}

/// What `use` with a file and `draw` say: where the picture went and what it asks for.
fn brought_lines(
    graphic: &str,
    brought: &commands::graphics::PictureBrought,
    // A file: whether it has a credit to give; `None` for a drawn picture.
    file: Option<bool>,
) -> Vec<String> {
    let mut lines = vec![if brought.shown {
        format!(
            "Put it into graphic {graphic} as its `picture` ({}x{}).",
            brought.width, brought.height
        )
    } else {
        format!(
            "Put it into graphic {graphic}: use it as src=\"{}\" ({}x{}).",
            brought.src, brought.width, brought.height
        )
    }];
    if let Some(credited) = file {
        lines.push(format!(
            "Show it as what it is: a real screen only where it is one.{}",
            if credited {
                " `check` asks for its credit in the description."
            } else {
                ""
            }
        ));
    } else {
        lines.push(format!(
            "Drawn{}: it stands for the idea, never shown as a real screen or event. Look at \
             it with `frame_render` before going on; `check` asks for the AI disclosure.",
            brought
                .cost_usd
                .map(|c| format!(" for ${c:.3}"))
                .unwrap_or_default()
        ));
    }
    lines
}

/// The open project's style name, if a project is open.
/// `op: suggest` (LOOP-1): a change learned across projects, waiting for the user in Settings ›
/// Suggestions; nothing changes until they accept it.
pub(super) fn suggest(
    ctx: &Ctx,
    kind: crate::suggestions::Kind,
    name: String,
    args: LibraryArgs,
) -> Result<Vec<Output>, String> {
    let id = commands::suggestions::suggestion_add_impl(crate::suggestions::Ask {
        kind,
        name,
        set: args.set,
        rule: args.rule,
        why: args.example.unwrap_or_default(),
        projects: Vec::new(),
        by: ctx.agent.clone(),
    })?;
    text(format!(
        "Suggested {id}. It waits for the user in Settings › Suggestions (never autopilot); \
         nothing changes until they accept it.\n{}",
        commands::suggestions::suggestions_text()
    ))
}

fn project_style(ctx: &Ctx) -> Option<String> {
    with_reader(ctx.state, |reader| Ok(reader.document().style.clone())).ok()
}

fn style(ctx: &Ctx, args: LibraryArgs) -> Result<Vec<Output>, String> {
    use crate::style::store;
    let named = || {
        args.name
            .clone()
            .or_else(|| project_style(ctx))
            .unwrap_or_else(|| crate::style::DEFAULT.into())
    };
    match args.op {
        Op::List => {
            let ours = project_style(ctx).map(|s| store::current_name(&store::dir(), &s));
            let styles: Vec<Value> = store::list()
                .iter()
                .map(|s| {
                    json!({
                        "name": s.name,
                        "builtIn": crate::style::is_builtin(&s.name),
                        "parts": s.parts,
                        "captions": s.captions.style.label(),
                        "thisProject": ours.as_deref() == Some(s.name.as_str()),
                    })
                })
                .collect();
            pretty(&json!({ "styles": styles, "folder": store::dir().display().to_string() }))
        }
        Op::Show => text(brief(&store::load(&named())?)),
        Op::Use => {
            if args.name.is_none() && args.color_set.is_none() {
                return Err("Give the style's `name`, or `colorSet` (light or dark)".into());
            }
            let before = opened(ctx)?;
            let mut lines = Vec::new();
            let mut revision = before.revision;
            if let Some(name) = &args.name {
                let name = store::load(name)?.name;
                revision = commands::style::project_style_set_impl(
                    ctx.state,
                    before.handle.clone(),
                    revision,
                    name.clone(),
                )?
                .revision;
                lines.push(format!("The project is dressed in style {name}."));
            }
            if let Some(set) = &args.color_set {
                let set = crate::style::parts::ColorSet::parse(set)?;
                commands::style::project_color_set_impl(
                    ctx.state,
                    before.handle.clone(),
                    revision,
                    set,
                )?;
                lines.push(format!("It wears the {} colour set.", set.as_str()));
            }
            lines.push("Graphics render again by themselves.".into());
            text(applied(ctx, "library", &before, lines)?)
        }
        Op::Part => part(args),
        Op::Set => {
            let patch = args.set.ok_or("Give the fields to change in `set`")?;
            // A style can't name a font it doesn't carry: a font changed here must be there.
            let current = store::load(&named())?;
            let next = current.patched(&patch)?;
            let kit = next.kit();
            let folder = kit.type_folder();
            for ((which, font, weights), (_, before, _)) in next
                .font_weights(&kit)
                .into_iter()
                .zip(current.font_weights(&current.kit()))
            {
                if font != before {
                    crate::captions::fonts::availability(&font, folder.as_deref(), &weights)
                        .map_err(|why| format!("Not saved: the {which} font. {why}"))?;
                }
            }
            let (saved, copied) = commands::style::style_patch_impl(
                ctx.state,
                &named(),
                &patch,
                args.save_as.as_deref(),
            )?;
            if copied && args.save_as.is_none() {
                return text(format!(
                    "{} is built in, so the change went into a copy, style {}, which the project \
                     wears now. Graphics render again by themselves.",
                    named(),
                    saved.name
                ));
            }
            if copied && opened(ctx).is_ok() {
                return text(format!(
                    "Saved style {} for every project. This project wears it now (one undo \
                     step): graphics you add are made in it.",
                    saved.name
                ));
            }
            text(format!(
                "Saved style {} for every project. Projects using it redraw; graphics render \
                 again by themselves.",
                saved.name
            ))
        }
        Op::Remove => {
            let name = args.name.ok_or("Give the style's `name`")?;
            commands::style::style_remove_impl(ctx.state, name.clone())?;
            text(format!(
                "Removed style {name}. Projects that used it take {} until it is brought back in \
                 Settings > Styles.",
                crate::style::DEFAULT
            ))
        }
        Op::Look => super::look_check::look(ctx, &args.references),
        Op::Kit => kit_intake(ctx, &args.references),
        Op::Preview => {
            let before = opened(ctx)?;
            let base = store::load(&named())?;
            let style = match &args.set {
                Some(patch) => base.patched(patch)?,
                None => base,
            };
            let stills =
                commands::graphics::style_preview_impl(ctx.state, before.handle.clone(), style)?;
            let mut out = vec![Output::Text(format!(
                "Not applied. {}: `set` to keep it.",
                stills
                    .iter()
                    .map(|s| format!("\"{}\"", s.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))];
            use base64::Engine;
            for still in stills {
                let data = still.image.trim_start_matches("data:image/png;base64,");
                out.push(Output::Png(
                    base64::engine::general_purpose::STANDARD
                        .decode(data)
                        .map_err(|e| e.to_string())?,
                ));
            }
            Ok(out)
        }
        Op::Check => {
            let style = store::load(&named())?;
            let mut out = json!({
                "style": style.name,
                "problems": problems(&style),
            });
            // With a project open, also its graphics that don't follow its style.
            if let Ok(before) = opened(ctx) {
                let plans = commands::graphics::graphics_in_line_plan_impl(
                    ctx.state,
                    before.handle.clone(),
                )?;
                let view = commands::style::styles_impl(ctx.state, Some(before.handle))?;
                out["notInLine"] = json!(plans
                    .iter()
                    .map(|p| json!({ "graphic": p.graphic, "name": p.name, "changes": p.changes }))
                    .collect::<Vec<_>>());
                out["ownStyleOrTokens"] = json!(view
                    .own
                    .iter()
                    .map(|(name, style, tokens)| json!({
                        "name": name, "style": style, "tokens": tokens,
                    }))
                    .collect::<Vec<_>>());
            }
            pretty(&out)
        }
        // One undo step at once, like every pass: no Accept card for graphics.
        Op::BringInLine => {
            let before = opened(ctx)?;
            let plans =
                commands::graphics::graphics_in_line_plan_impl(ctx.state, before.handle.clone())?;
            if plans.is_empty() {
                return Err(
                    "Every graphic follows the video's look already: nothing to bring in line"
                        .into(),
                );
            }
            let mut lines = vec![format!(
                "Brought {} in line with the style; each renders again.",
                plural(plans.len(), "graphic")
            )];
            lines.extend(plans.iter().map(|p| p.line()));
            commands::graphics::project_graphics_in_line_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                plans,
            )?;
            text(applied(ctx, "bring_in_line", &before, lines)?)
        }
        Op::Suggest => suggest(ctx, crate::suggestions::Kind::Style, named(), args),
        Op::Propose => {
            let out = propose(&args.references, args.brief.as_deref())?;
            // The Style panel's request is taken up (STY-3).
            crate::style::request::clear(&ctx.host.config_dir());
            Ok(out)
        }
        Op::Save
        | Op::Reset
        | Op::ProposeRule
        | Op::Versions
        | Op::Restore
        | Op::Draw
        | Op::Cues
        | Op::Score => Err(
            "Styles take list, show, use, set, remove, preview, check, bring_in_line or propose"
                .into(),
        ),
    }
}

/// How a style is copied from references (KIT-10): seven steps, each with the tool it uses.
const COPY_STEPS: &str = "\nNothing is made yet. Copy the style in seven steps. Every number \
you write says where it was measured; a guess is marked a guess.\n\
1. Collect: a video link goes through `video_research` `get` (behind `more`), then its id \
here.\n\
2. Find the graphics: `video_research` `frames` with `atS` every 0.5 to 1 s where graphics \
show; name each graphic stretch with a kind.\n\
3. Measure: `colours` with `atS` (`region` for one graphic) for the colour roles; corners, \
shadows, grounds and text from `frames` `sharp: true`; fonts matched by setting candidates at \
the text's measured width (a guess until then); motion from `rhythm`.\n\
4. Read every graphic stretch as an editor would: its job for the viewer (show the thing \
named, make an idea concrete, compare, count, pin a number, signpost, recap, prove, a joke, \
bridge), its trigger in the words, its timing against speech; the rhythm (`video_research` \
`shots` names shot types) and running devices; what it never does. Show the user a table of \
scene types (job, trigger, timing, look, 2-3 timestamped examples) before making anything.\n\
5. Rebuild 3 signature graphics on the parts: a palette, type and motion pack (`op: part` \
with `set`), then `op: set` with `saveAs` (a working name) and `parts`: the project wears it \
from then on, so every graphic is made in it. Show `video_research` `compare` (the reference \
beside ours at the same moments), fix what differs, show it again.\n\
6. Make it the user's own: `graphic_add` `options: 3` on one of them; they pick by number.\n\
7. On the user's pick only: the look goes to the style, the jobs to a preset. `op: set` on \
that style (`name`) with `ownGraphics` (at most 4, each for one of the preset's kinds), \
`references` ([{\"file\": full path, \"note\": what it gives}]) and `design` (its \
design.md), then `op: check`. `library` `kind: preset` `op: set` with `saveAs` (or `name`, one \
of theirs) and `kinds` (the scene types: name, job, trigger, timing, look, examples; built-in \
or library graphics in their `graphics`: make a new one only for a job none does), `playbook` ({\"from\": research id, \
\"lengthS\", \"timeline\": every graphic stretch [{\"startS\", \"endS\", \"kind\", \"full\"}], \
\"rhythm\", \"devices\", \"never\"}). After each video, offer the picks and fixes as lines for its design.md; add \
them only on the user's yes.";

const MAX_REFERENCES: usize = 8;
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];
const CLIP_EXTENSIONS: &[&str] = &["mp4", "mov", "webm", "mkv", "m4v"];
/// A clip is read at two frames a second (the rate references are read at), up to a board.
const BOARD_FRAMES: u32 = 24;

/// The first step of a style from references: each reference as the agent can see it (an
/// image, a clip as one board of frames, a library graphic's contact sheet and source), then
/// what to do next. Nothing is made or saved.
fn propose(references: &[String], brief: Option<&str>) -> Result<Vec<Output>, String> {
    if references.is_empty() {
        return Err(
            "Give `references`: image or clip files (full paths), or graphics library \
             items (id or name). If the user has none, ask for one; you can still work from \
             their words."
                .into(),
        );
    }
    if references.len() > MAX_REFERENCES {
        return Err(format!("Give at most {MAX_REFERENCES} references"));
    }
    let library = crate::graphics::library::dir();
    let mut lines = vec!["References, in the order of the images below:".to_string()];
    let mut images = Vec::new();
    for (i, reference) in references.iter().enumerate() {
        let n = i + 1;
        let reference = reference.trim();
        if let Ok(item) = crate::graphics::library::view(&library, reference) {
            let source = std::path::Path::new(&item.folder).join(crate::graphics::ENTRY);
            let sheet = item.sheet.as_ref().and_then(|s| std::fs::read(s).ok());
            lines.push(format!(
                "{n}. Library graphic {} ({}): {} Source: {}{}",
                item.item.label,
                item.id,
                item.item.use_when,
                source.display(),
                if sheet.is_some() {
                    " (its contact sheet below)"
                } else {
                    " (no contact sheet: read its source)"
                }
            ));
            images.extend(sheet.map(Output::Png));
            continue;
        }
        if let Ok(found) = crate::video_research::load(&crate::video_research::root(), reference) {
            lines.push(format!(
                "{n}. Researched video \"{}\" ({}, {}): read it with `video_research` `id: {}` \
                 (`frames`, `colours`, `rhythm`, `compare`)",
                found.title,
                found.id,
                super::tools::clock(found.duration_us),
                found.id
            ));
            continue;
        }
        let path = std::path::Path::new(reference);
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if !path.is_absolute() || !path.is_file() {
            lines.push(format!(
                "{n}. {reference}: no such file (give a full path) or library graphic"
            ));
        } else if ext == "svg" {
            lines.push(format!("{n}. {reference}: an SVG, read it as a file"));
        } else if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
            images.push(Output::Jpeg(crate::media::ffmpeg::still_jpeg(path, 1280)?));
            lines.push(format!("{n}. Image {reference}"));
        } else if CLIP_EXTENSIONS.contains(&ext.as_str()) {
            let length = crate::media::ffmpeg::duration_us(path)? as f64 / 1e6;
            let every = (length / BOARD_FRAMES as f64).max(0.5);
            let frames = ((length / every).floor() as u32).clamp(1, BOARD_FRAMES);
            images.push(Output::Jpeg(crate::media::ffmpeg::board_jpeg(
                path, every, frames, 320, 6,
            )?));
            lines.push(format!(
                "{n}. Clip {reference} ({length:.1} s): a board of {frames} frames, one every \
                 {every:.2} s from its start, left to right in rows of 6"
            ));
        } else {
            lines.push(format!(
                "{n}. {reference}: not an image ({}) or clip ({})",
                IMAGE_EXTENSIONS.join(", "),
                CLIP_EXTENSIONS.join(", ")
            ));
        }
    }
    if let Some(brief) = brief.map(str::trim).filter(|b| !b.is_empty()) {
        lines.push(format!("\nThe user's words: {brief}"));
    }
    lines.push(COPY_STEPS.into());
    let mut out = vec![Output::Text(lines.join("\n"))];
    out.extend(images);
    Ok(out)
}

/// Intake into parts (KIT-8): a folder of HTML graphics measured into the four parts' terms,
/// each graphic checked on its files, and the steps to convert them. Nothing is saved.
fn kit_intake(ctx: &Ctx, references: &[String]) -> Result<Vec<Output>, String> {
    use crate::style::intake;
    // Videos researched with `video_research`: RES-2's measures in the parts' terms.
    let root = crate::video_research::root();
    let ids: Vec<&str> = references.iter().map(|r| r.trim()).collect();
    if !ids.is_empty()
        && ids
            .iter()
            .all(|id| crate::video_research::load(&root, id).is_ok())
    {
        return text(super::video_research::kit_intake(&root, &ids, &|| {
            ctx.stopped()
        })?);
    }
    let folder = match references {
        [one] => std::path::PathBuf::from(one.trim()),
        _ => {
            return Err(
                "Give one folder (full path) of HTML graphics, or `video_research` ids, \
                 in `references`"
                    .into(),
            )
        }
    };
    let graphics = intake::find(&folder)?;
    let found = intake::measure(&graphics);
    let mut lines = vec![format!(
        "Intake of {}: {} graphic(s){}.",
        folder.display(),
        graphics.len(),
        if graphics.len() >= intake::MOST {
            format!(" (the first {})", intake::MOST)
        } else {
            String::new()
        }
    )];
    lines.push(format!(
        "Colours (graphics using each, likely role): {}.",
        found
            .colours
            .iter()
            .map(|(s, n, role)| match role {
                Some(role) => format!("{} {n} {role}", s.hex()),
                None => format!("{} {n}", s.hex()),
            })
            .collect::<Vec<_>>()
            .join(", ")
    ));
    lines.push(if found.fonts.is_empty() {
        "Fonts: none written.".into()
    } else {
        format!(
            "Fonts: {}.",
            found
                .fonts
                .iter()
                .take(6)
                .map(|(f, n)| format!("{f} ({n})"))
                .collect::<Vec<_>>()
                .join(", ")
        )
    });
    let packs = intake::packs();
    lines.push(match intake::median(&found.durations) {
        Some(d) => format!(
            "Motion: {} timing(s), {d:.2} s at the median{}; nearest motion pack `{}`.",
            found.durations.len(),
            if found.eases.is_empty() {
                String::new()
            } else {
                format!(
                    ", eases {}",
                    found
                        .eases
                        .iter()
                        .take(4)
                        .map(|(e, n)| format!("{e} ({n})"))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
            intake::nearest_pack(d, &packs).unwrap_or_default()
        ),
        None => "Motion: no timings written (by eye from a `sample`).".into(),
    });
    let blocked = found
        .graphics
        .iter()
        .filter(|g| !g.blockers().is_empty())
        .count();
    lines.push(format!(
        "Each graphic ({} convert as they are; {blocked} have a problem converting won't fix):",
        found.graphics.len() - blocked
    ));
    for g in &found.graphics {
        let raw = format!(
            "{} raw colour(s), {} other raw value(s){}",
            g.raw_colours,
            g.raw_other,
            if g.on_contract { ", on the parts" } else { "" }
        );
        let convert = g.to_convert();
        let convert = if convert.is_empty() {
            "nothing to convert".to_string()
        } else {
            format!("to convert: {}", convert.join(", ").to_lowercase())
        };
        let blockers = g.blockers();
        lines.push(if blockers.is_empty() {
            format!("- {}: {raw}; {convert}.", g.name)
        } else {
            format!(
                "- {}: {raw}; {convert}; fails: {}.",
                g.name,
                blockers
                    .iter()
                    .map(|c| c.reason.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        });
    }
    lines.push(
        "Nothing is saved. Next: 1. Show the user the colours as roles (light and dark), the \
         fonts and the pack; on their yes save them with `op: part` (`colours`, `type`, \
         `motion`, `set`). 2. Convert each graphic in a project (`graphic_write_file`): raw \
         colours to `var(--color-<role>)`, fonts and tweens to the type and motion parts; what \
         can't convert goes in its manifest `signature` with why. `graphic_check` each and list \
         those that still fail, with the reason. 3. Keep them in the user's library \
         (`library_save`), never bundled: their licences are unknown."
            .into(),
    );
    Ok(vec![Output::Text(lines.join("\n"))])
}

/// One of a kind's graphics: a bundled template by name, else a library item with its source.
fn graphic_line(graphic: &str) -> String {
    if crate::graphics::templates::find(graphic).is_ok() {
        return format!("  - template {graphic}");
    }
    match crate::graphics::library::view(&crate::graphics::library::dir(), graphic) {
        Ok(item) => format!(
            "  - {} ({}): {} Source: {}",
            item.item.label,
            item.id,
            item.item.use_when,
            std::path::Path::new(&item.folder)
                .join(crate::graphics::ENTRY)
                .display()
        ),
        Err(_) => format!("  - {graphic}: not in the graphics library"),
    }
}

pub(super) fn kind_lines(kind: &crate::preset::scenes::GraphicKind) -> Vec<String> {
    let short = kind
        .shorts
        .map(|slot| format!(" In a short: {}.", slot.describe()))
        .unwrap_or_default();
    let mut head = format!("- {}:", kind.name);
    for (what, text) in [
        ("job", &kind.job),
        ("trigger", &kind.trigger),
        ("timing", &kind.timing),
        ("look", &kind.look),
    ] {
        if !text.is_empty() {
            head.push_str(&format!(" {what}: {text};"));
        }
    }
    let mut out = vec![format!("{}.{short}", head.trim_end_matches(';'))];
    out.extend(
        kind.examples
            .iter()
            .map(|e| format!("  - in the reference: {e}")),
    );
    out.extend(kind.graphics.iter().map(|g| graphic_line(g)));
    out
}

/// A rhythm in words: graphics a minute, full-screen share, longest gap, per scene type.
pub(crate) fn rhythm_line(r: &crate::preset::scenes::Rhythm) -> String {
    format!(
        "{:.1} graphics a minute, {:.0}% of the time full screen, at most {:.0} s with none; \
         a minute: {}",
        r.per_minute,
        r.full_share * 100.0,
        r.longest_gap_s,
        r.by_kind
            .iter()
            .map(|(k, n)| format!("{k} {n:.1}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// The playbook's lines for the brief: the reference's rhythm (with its shot types, RES-8),
/// devices and what it never does.
pub(super) fn playbook_lines(p: &crate::preset::scenes::Playbook) -> Vec<String> {
    let mut out = Vec::new();
    if !p.timeline.is_empty() {
        out.push(format!(
            "Rhythm over the reference's {}: {}.",
            super::graphic_board::seconds(p.length_s),
            rhythm_line(&crate::preset::scenes::rhythm(&p.spans(), p.length_s))
        ));
    }
    if !p.rhythm.is_empty() {
        out.push(format!("Where they cluster: {}", p.rhythm));
    }
    if let Some(mix) = p.from.as_deref().and_then(|id| {
        let found = crate::video_research::load(&crate::video_research::root(), id).ok()?;
        super::video_research::mix_line(&found)
    }) {
        out.push(mix);
    }
    out.extend(p.devices.iter().map(|d| format!("- running device: {d}")));
    out.extend(p.never.iter().map(|d| format!("- never: {d}")));
    out
}

/// `library kind: style op: part`: every part, one part, or a part saved.
fn part(args: LibraryArgs) -> Result<Vec<Output>, String> {
    use crate::style::parts;
    let Some(kind) = args.part.as_deref() else {
        let view = parts::view();
        let names = |v: Vec<String>| v.join(", ");
        return text(format!(
            "Parts (name them in a style's `parts`; `part` + `name` shows one):\n\
             - colours: {}\n- type: {}\n- motion: {}\n- grounds (a type part's `ground`): {}\n\
             Roles: {}. Verbs: {}.",
            names(view.colours.into_iter().map(|p| p.name).collect()),
            names(view.type_.into_iter().map(|p| p.name).collect()),
            names(view.motion.into_iter().map(|p| p.name).collect()),
            names(view.grounds),
            parts::ROLES.join(", "),
            parts::VERBS.join(", "),
        ));
    };
    let kind_of = parts::Kind::parse(kind)?;
    let name = args.name.ok_or("Give the part's `name`")?;
    if let Some(mut part) = args.set {
        // A motion pack's own verbs come as its `script`.
        let script = part
            .as_object_mut()
            .and_then(|o| o.remove("script"))
            .and_then(|s| s.as_str().map(str::to_string));
        let saved = parts::save(&parts::PartInput {
            kind: kind.into(),
            name,
            part,
            script,
        })?;
        return text(format!(
            "Saved the {kind} part {saved}. Styles naming it change with it; graphics render again by themselves."
        ));
    }
    let shown = match kind_of {
        parts::Kind::Colours => serde_json::to_string_pretty(&parts::palette(&name)?),
        parts::Kind::Type => serde_json::to_string_pretty(&parts::type_part(&name)?),
        parts::Kind::Motion => {
            let pack = parts::motion(&name)?;
            let mut shown = serde_json::to_string_pretty(&pack).map_err(|e| e.to_string())?;
            if let Some(script) = &pack.script {
                shown.push_str(&format!("\n\nIts own verbs:\n{script}"));
            }
            Ok(shown)
        }
        parts::Kind::Ground => Ok(parts::ground(&name)?.css),
    }
    .map_err(|e| e.to_string())?;
    text(format!(
        "The {kind} part {name}{}:\n{shown}",
        if parts::is_builtin(kind_of, &name) {
            " (built in: save a change under a name of your own)"
        } else {
            ""
        }
    ))
}

fn section(out: &mut Vec<String>, title: &str, lines: Vec<String>) {
    if !lines.is_empty() {
        out.push(format!("\n## {title}"));
        out.extend(lines);
    }
}

fn bullets(items: &[String]) -> Vec<String> {
    items.iter().map(|i| format!("- {i}")).collect()
}

/// What an agent reads before it makes a graphic in `style`: its settings, how its graphics
/// move, its parts, its kinds and their graphics, its rules and sounds, then its `set` fields.
fn brief(style: &crate::style::Style) -> String {
    use crate::style::store;
    let kit = style.kit();
    let roles = |set: crate::style::parts::ColorSet| {
        kit.colours
            .set(set)
            .named()
            .iter()
            .map(|(role, value)| format!("{role} {value}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let fonts: Vec<String> = style
        .fonts_status()
        .into_iter()
        .map(|(which, status)| match status {
            Ok(how) => format!("{which} font {how}"),
            Err(why) => format!("{which} font NOT AVAILABLE: {why}"),
        })
        .collect();
    let look = &style.graphics;
    let tokens = look
        .values(&kit)
        .into_iter()
        .map(|(name, value)| format!("{name} {value}"))
        .collect::<Vec<_>>()
        .join("; ");
    let mut out = vec![
        format!(
            "# Style {}{}",
            style.name,
            if crate::style::is_builtin(&style.name) {
                " (built in)"
            } else {
                ""
            }
        ),
        format!(
            "Parts: colours {}, type {}, motion {} (ground {}). Fonts: {}. Logo: {}.",
            kit.colours.name,
            kit.type_.name,
            kit.motion.name,
            kit.ground.name,
            if fonts.is_empty() {
                "the system's".to_string()
            } else {
                fonts.join("; ")
            },
            style.logo.as_deref().unwrap_or("none")
        ),
        format!(
            "Colour roles, as var(--color-ROLE). Light: {}. Dark: {}.",
            roles(crate::style::parts::ColorSet::Light),
            roles(crate::style::parts::ColorSet::Dark)
        ),
        format!(
            "Motion ({}): {}; verbs from motion.js: {}.",
            kit.motion.name,
            kit.motion.description,
            crate::style::parts::VERBS.join(", ")
        ),
        format!(
            "Tuning: size {}, roundness {}, speed {}, energy {}, density {}. Tokens (read \
             as --type-*, --surface-*, --motion-*): {tokens}.",
            look.size, look.roundness, look.speed, look.energy, look.density
        ),
    ];
    if style.motion.is_empty() && style.own_graphics.is_empty() {
        out.push(
            "It has no motion rules yet: only its parts. Adding them changes the \
             user's style, so ask first."
                .into(),
        );
    }
    section(&mut out, "Motion", bullets(&style.motion));
    section(
        &mut out,
        "Graphics of its own, each for one of the preset's kinds (which graphics, and when: \
         `library` `kind: preset` `op: show`)",
        style
            .own_graphics
            .iter()
            .flat_map(|own| [format!("- {}:", own.kind), graphic_line(&own.graphic)])
            .collect(),
    );
    section(&mut out, "Look rules", bullets(&style.rules));
    let mut sound = Vec::new();
    if !style.sound.policy.is_empty() {
        sound.push(style.sound.policy.clone());
    }
    if !style.sound.cues.is_empty() {
        let library = crate::sound_library::list(&crate::sound_library::dir()).unwrap_or_default();
        sound.extend(style.sound.cues.iter().map(|cue| {
            match library.iter().find(|s| s.id == cue.sound) {
                Some(s) => format!(
                    "- {}: {} ({}, {:.2} s)",
                    cue.role,
                    s.id,
                    s.name,
                    s.duration_us as f64 / 1e6
                ),
                None => format!("- {}: {}, not in the sound library", cue.role, cue.sound),
            }
        }));
        sound.push(format!(
            "Each replaces the sound of its role on the graphics that bring one (roles: {}).",
            crate::graphics::templates::sound_roles().join(", ")
        ));
    }
    section(&mut out, "Sound", sound);
    let folder = store::folder_of(style);
    section(
        &mut out,
        "References",
        style
            .references
            .iter()
            .map(|r| {
                let path = folder
                    .as_ref()
                    .map(|f| f.join(&r.file).display().to_string())
                    .unwrap_or_else(|| r.file.clone());
                if r.note.is_empty() {
                    format!("- {path}")
                } else {
                    format!("- {path}: {}", r.note)
                }
            })
            .collect(),
    );
    if !style.design.is_empty() {
        section(&mut out, "Design (design.md)", vec![style.design.clone()]);
    }
    let p = &style.portrait;
    let mut short = vec![format!(
        "Look × size {}, energy {}, speed {}; captions {}.",
        p.graphics.size,
        p.graphics.energy,
        p.graphics.speed,
        p.caption_style.unwrap_or(style.captions.style).label()
    )];
    short.extend(bullets(&p.motion));
    section(&mut out, "In a short (9:16)", short);
    // The parts written out above aren't repeated as fields.
    let settings = crate::style::Style {
        motion: Vec::new(),
        own_graphics: Vec::new(),
        rules: Vec::new(),
        references: Vec::new(),
        design: String::new(),
        sound: Default::default(),
        portrait: crate::style::Portrait {
            motion: Vec::new(),
            ..style.portrait.clone()
        },
        ..style.clone()
    };
    out.push(format!(
        "\nFields, for `set` (motion, ownGraphics [{{kind, graphic}}] (at most 4), rules, references, design and sound as \
         above; a list given replaces the whole list): {}\nParts: `op: part`. Backgrounds: {}.",
        serde_json::to_string(&settings).unwrap_or_default(),
        crate::project::layout::BACKGROUND_PRESETS.join(", ")
    ));
    out.join("\n")
}

/// What is wrong with `style` itself: fonts that aren't there, graphics and sounds missing
/// from their libraries, reference files gone.
fn problems(style: &crate::style::Style) -> Vec<String> {
    let mut out: Vec<String> = style
        .fonts_status()
        .into_iter()
        .filter_map(|(which, status)| status.err().map(|why| format!("The {which} font: {why}")))
        .collect();
    let library = crate::graphics::library::dir();
    for graphic in style
        .own_graphics
        .iter()
        .map(|own| &own.graphic)
        .filter(|g| crate::graphics::templates::find(g).is_err())
    {
        match crate::graphics::library::view(&library, graphic) {
            Err(_) => out.push(format!(
                "The graphic {graphic} is not in the graphics library"
            )),
            Ok(item) if !item.item.general => out.push(format!(
                "The graphic {} was saved as is (failed: {})",
                item.item.label,
                item.item.failed.join(", ")
            )),
            Ok(_) => {}
        }
    }
    let sounds = crate::sound_library::dir();
    for cue in &style.sound.cues {
        if crate::sound_library::find(&sounds, &cue.sound).is_err() {
            out.push(format!(
                "The {} cue's sound {} is not in the sound library",
                cue.role, cue.sound
            ));
        }
    }
    if let Some(folder) = crate::style::store::folder_of(style) {
        for reference in &style.references {
            if !folder.join(&reference.file).is_file() {
                out.push(format!(
                    "The reference {} is missing from the style's folder",
                    reference.file
                ));
            }
        }
    }
    out
}

/// Where in the open video each media file plays first, by its path: a clip seen twice is a joke
/// told twice (MEM-3).
fn played_at(ctx: &Ctx) -> std::collections::HashMap<String, u64> {
    let opened = ctx.state.opened_project.lock();
    opened
        .as_ref()
        .map(|r| first_plays(r.document()))
        .unwrap_or_default()
}

fn first_plays(
    document: &crate::project::revision::EditDocument,
) -> std::collections::HashMap<String, u64> {
    let mut found = std::collections::HashMap::new();
    for clip in document.sequence.tracks.iter().flat_map(|t| &t.clips) {
        let Some(asset) = document.assets.iter().find(|a| a.id == clip.asset) else {
            continue;
        };
        let at = found.entry(asset.path.clone()).or_insert(clip.start_us);
        *at = clip.start_us.min(*at);
    }
    found
}

/// `kind: meme`: the user's reaction clips; `use` lays one over the frame.
fn meme(ctx: &Ctx, args: LibraryArgs) -> Result<Vec<Output>, String> {
    use crate::commands::memes;
    match args.op {
        Op::List => {
            let found = memes::meme_library_list_impl(args.query.clone())?;
            if found.is_empty() && args.query.is_none() {
                return text(
                    "No meme clips: none is built in, and the user has added none (Media, \
                     Memes & B-roll). Propose no reaction clips.",
                );
            }
            let played = played_at(ctx);
            let mut lines = vec![format!(
                "{} of the user's (id, length, tags; * needs credit or unknown licence: not \
                 without the user's word):",
                plural(found.len(), "meme clip")
            )];
            lines.extend(found.iter().map(|m| {
                let mut line = format!(
                    "{}{} {:.1}s {}",
                    m.id,
                    if m.licence.kind.needs_no_credit() {
                        ""
                    } else {
                        "*"
                    },
                    m.duration_us as f64 / 1e6,
                    m.tags.join(",")
                );
                if let Some(at) = played.get(&m.path) {
                    line.push_str(&format!(
                        " (IN THIS VIDEO at {}: take another)",
                        super::tools::clock(*at)
                    ));
                }
                line
            }));
            text(lines.join("\n"))
        }
        Op::Use => {
            let id = args.name.ok_or("Give the clip's id as `name` (op: list)")?;
            let at = match (args.at_us, args.at_word) {
                (Some(at), _) => at,
                (None, Some(word)) => super::actions::word_edited_us(ctx, None, &word)?,
                (None, None) => return Err("Give `atUs` or `atWord`".into()),
            };
            let length = match args.until_us {
                Some(until) if until <= at => {
                    return Err("`untilUs` is not after the clip's start".into())
                }
                Some(until) => Some(until - at),
                None => None,
            };
            // The preset's meme clips a minute are kept here (AUTO-4).
            let (limit, taken) = with_reader(ctx.state, |r| {
                Ok((
                    crate::limits::of(r.document()).memes_per_minute,
                    crate::limits::memes(r.document()),
                ))
            })?;
            if let Some(limit) = limit {
                if !crate::limits::room_in_a_minute(&taken, at, limit) {
                    return Err(crate::limits::refusal(
                        "meme clip",
                        at,
                        &format!("{limit} a minute"),
                    ));
                }
            }
            let before = opened(ctx)?;
            let played = played_at(ctx);
            let twice = crate::meme_library::find(&crate::meme_library::dir(), &id)
                .ok()
                .and_then(|m| played.get(&m.path).copied());
            let placed = memes::project_meme_place_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                id.clone(),
                at,
                length,
                None,
            )?;
            let mut line = format!(
                "Placed {id} at {} as clip {} (media {}), over the whole frame.",
                super::tools::clock(at),
                placed.clip_id,
                placed.asset_id
            );
            if let Some(first) = twice {
                line.push_str(&format!(
                    " It already plays at {}: use another clip unless the user wants it twice.",
                    super::tools::clock(first)
                ));
            }
            text(applied(ctx, "library", &before, vec![line])?)
        }
        _ => Err("Meme clips take `op`: list or use".into()),
    }
}

fn sound(ctx: &Ctx, args: LibraryArgs) -> Result<Vec<Output>, String> {
    use crate::commands::sounds;
    match args.op {
        Op::List => {
            let found = sounds::sound_library_list_impl(args.query.clone())?;
            let mut lines = vec![format!(
                "{} (id, length, tags; * needs credit or unknown licence: not without the user's \
                 word):",
                plural(found.len(), "sound")
            )];
            lines.extend(found.iter().map(|s| {
                format!(
                    "{}{} {:.2}s {}",
                    s.id,
                    if s.licence.kind.needs_no_credit() {
                        ""
                    } else {
                        "*"
                    },
                    s.duration_us as f64 / 1e6,
                    s.tags.join(",")
                )
            }));
            if args.query.is_none() {
                lines.push(
                    "By job (for the same job twice, take another of its sounds unless the user \
                     wants one sound throughout):"
                        .into(),
                );
                lines.extend(
                    crate::sound_library::by_job(&found)
                        .into_iter()
                        .filter(|(_, ids)| !ids.is_empty())
                        .map(|(job, ids)| format!("{job}: {}", ids.join(", "))),
                );
            }
            text(lines.join("\n"))
        }
        Op::Use => {
            let id = args
                .name
                .ok_or("Give the sound's id as `name` (op: list)")?;
            let at = match (args.at_us, args.at_word) {
                (Some(at), _) => at,
                (None, Some(word)) => super::actions::word_edited_us(ctx, None, &word)?,
                (None, None) => return Err("Give `atUs` or `atWord`".into()),
            };
            let before = opened(ctx)?;
            let placed = sounds::project_sound_place_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                id.clone(),
                at,
                None,
            )?;
            let line = format!(
                "Placed {id} at {} as clip {} (media {}).",
                super::tools::clock(at),
                placed.clip_id,
                placed.asset_id
            );
            text(applied(ctx, "library", &before, vec![line])?)
        }
        Op::Cues => {
            if args.set.is_some() {
                return Err(
                    "Each graphic's template names its sound: `op: cues` takes no `set`. \
                     A style swaps a role's sound in its `sound.cues`."
                        .into(),
                );
            }
            let before = opened(ctx)?;
            let placed =
                sounds::project_graphic_sounds_impl(ctx.state, &before.handle, before.revision)?;
            if placed.project.is_none() {
                return text(String::from(
                    "Every graphic already has its sound (or has none of its own).",
                ));
            }
            let mut lines = vec![format!(
                "Placed {}, each graphic's own, tied to it:",
                plural(placed.placed.len(), "sound")
            )];
            lines.extend(placed.placed.iter().map(|(at, sound, graphic)| {
                format!("{} {sound} ({graphic})", super::tools::clock(*at))
            }));
            text(applied(ctx, "library", &before, lines)?)
        }
        _ => Err(
            "Sounds take `op: list`, `use` or `cues`; the user adds their own in the app".into(),
        ),
    }
}

fn music(ctx: &Ctx, args: LibraryArgs) -> Result<Vec<Output>, String> {
    use crate::commands::music;
    match args.op {
        Op::List => {
            let found = music::music_library_list_impl(args.query.clone())?;
            let mut lines = vec![format!(
                "{} (id, length, moods; ~ downloads on first use):",
                plural(found.len(), "track")
            )];
            lines.extend(found.iter().map(|t| {
                let s = t.duration_us / 1_000_000;
                format!(
                    "{}{} {}:{:02} {}",
                    t.id,
                    if t.downloaded { "" } else { "~" },
                    s / 60,
                    s % 60,
                    t.tags.join(",")
                )
            }));
            text(lines.join(
                "
",
            ))
        }
        Op::Use => {
            let id = args
                .name
                .ok_or("Give the track's id as `name` (op: list)")?;
            let short = args
                .short
                .as_deref()
                .map(|s| super::actions::short_named(ctx, s).map(|s| s.id))
                .transpose()?;
            let at = match (args.at_us, args.at_word) {
                (Some(at), _) => at,
                (None, Some(_)) if short.is_some() => {
                    return Err("In a short, place music with `atUs` on its own timeline".into())
                }
                (None, Some(word)) => super::actions::word_edited_us(ctx, None, &word)?,
                (None, None) => 0,
            };
            let before = opened(ctx)?;
            let placed = music::project_music_place_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                id.clone(),
                at,
                args.until_us,
                args.hard,
                false,
                short.clone(),
            )?;
            let bed = &placed.bed;
            let mut line = format!(
                "{id} plays {}-{} on the {}Music track ({}, media {}).",
                super::tools::clock(bed.start_us),
                super::tools::clock(bed.end_us),
                if short.is_some() { "short's " } else { "" },
                plural(bed.clip_ids.len(), "clip"),
                placed.asset_id
            );
            if let Some(bpm) = bed.bpm {
                line.push_str(&format!(
                    " At {bpm} BPM it starts, repeats and ends on a bar."
                ));
            }
            if let Some(db) = bed.under_speech_db {
                line.push_str(&format!(" Music now sits {db} dB under the speech."));
            }
            text(applied(ctx, "library", &before, vec![line])?)
        }
        Op::Score => score(ctx, args.moods),
        _ => Err(
            "Music takes `op: list`, `use` or `score`; the user adds their own in the app".into(),
        ),
    }
}

/// `score`: the video's music from its moods in one call and one undo step (AUTO-4). The app
/// picks a track a mood, stops it dead on each fail the moments found and brings it back at
/// full on the verdict (`music_library::score`); what was on the music tracks goes.
fn score(ctx: &Ctx, moods: Vec<MoodArg>) -> Result<Vec<Output>, String> {
    use crate::commands::music;
    use crate::project::history::as_one_step;
    if moods.is_empty() {
        return Err("Give `moods`: each with `mood` and `atUs` or `atWord`".into());
    }
    let mut at: Vec<(u64, String)> = Vec::new();
    for m in &moods {
        let us = match (m.at_us, &m.at_word) {
            (Some(us), _) => us,
            (None, Some(word)) => super::actions::word_edited_us(ctx, None, word)?,
            (None, None) => 0,
        };
        at.push((us, m.mood.trim().to_string()));
    }
    at.sort_by_key(|(us, _)| *us);
    let (fails, verdicts, end) = with_reader(ctx.state, |reader| {
        let document = reader.document();
        let fails: Vec<u64> = crate::moments::load(reader.root(), document)
            .map(|stored| {
                stored
                    .moments
                    .iter()
                    .filter(|m| m.kind == crate::moments::Kind::Fail && !m.unsure)
                    .map(|m| m.at_us)
                    .collect()
            })
            .unwrap_or_default();
        let verdicts: Vec<u64> = document
            .parts
            .iter()
            .flat_map(|p| &p.answers)
            .filter_map(|a| a.at.edited(document))
            .collect();
        Ok((fails, verdicts, document.duration_us()))
    })?;
    let starts: Vec<u64> = at.iter().map(|(us, _)| *us).collect();
    let pieces = crate::music_library::score(&starts, end, &fails, &verdicts);
    if pieces.is_empty() {
        return Err("No mood plays long enough to place music".into());
    }
    // A track for each mood, a new one each where the library has one.
    let mut tracks: Vec<String> = Vec::new();
    for (_, mood) in &at {
        let found = music::music_library_list_impl(Some(mood.clone()))?;
        let pick = found
            .iter()
            .find(|t| !tracks.contains(&t.id))
            .or(found.first())
            .map(|t| t.id.clone())
            .ok_or_else(|| format!("No music for \"{mood}\": `op: list` shows the tags"))?;
        tracks.push(pick);
    }
    let before = opened(ctx)?;
    let mut lines = Vec::new();
    as_one_step(|| -> Result<(), String> {
        let cleared = commands::mutate_opened(ctx.state, before.handle.clone(), |reader| {
            let mut next = reader.document().clone();
            let music: Vec<String> = next
                .sequence
                .clips()
                .filter(|(t, c)| {
                    crate::sequence::clip_role(&next.assets, t, c)
                        == Some(crate::sequence::Role::Music)
                })
                .map(|(_, c)| c.id.clone())
                .collect();
            for track in &mut next.sequence.tracks {
                track.clips.retain(|c| !music.contains(&c.id));
            }
            reader.name_next_step("Score the video's music".into());
            if next == *reader.document() {
                reader.clear_next_step();
                return Ok(reader.summary.clone());
            }
            reader.commit_document(before.revision, next)
        })?;
        let mut revision = cleared.revision;
        for piece in &pieces {
            let id = &tracks[piece.mood];
            let placed = music::project_music_place_impl(
                ctx.state,
                before.handle.clone(),
                revision,
                id.clone(),
                piece.start_us,
                Some(piece.end_us),
                piece.hard,
                piece.to_next,
                None,
            )?;
            revision = placed.project.revision;
            lines.push(format!(
                "{} ({id}) {}-{}{}",
                at[piece.mood].1,
                super::tools::clock(placed.bed.start_us),
                super::tools::clock(placed.bed.end_us),
                if piece.hard {
                    ", in at full, stops dead"
                } else {
                    ""
                }
            ));
        }
        Ok(())
    })?;
    let mut said = vec![format!(
        "Music in {} (the level is the app's; fails stop it, verdicts bring it back):",
        plural(lines.len(), "piece")
    )];
    said.extend(lines);
    text(applied(ctx, "library", &before, said)?)
}

fn layout(args: LibraryArgs) -> Result<Vec<Output>, String> {
    use crate::layouts::favourites;
    let dir = favourites::dir();
    match args.op {
        Op::List => {
            let all = favourites::list(&dir);
            pretty(&json!({
                "favourites": all.iter().map(|f| json!({
                    "name": f.name,
                    "layout": super::layouts::describe(&f.layout),
                })).collect::<Vec<_>>(),
                "note": "Built-in layouts, and saving or using one: the `layouts` tool.",
            }))
        }
        Op::Show => {
            let name = args.name.ok_or("Give the favourite's `name`")?;
            let (name, layout) = favourites::named(&dir, &name)
                .ok_or_else(|| format!("There is no favourite layout \"{name}\""))?;
            pretty(&json!({ "name": name, "layout": layout }))
        }
        Op::Remove => {
            let name = args.name.ok_or("Give the favourite's `name`")?;
            let left = favourites::remove(&dir, &name)?;
            text(format!(
                "Forgot \"{name}\"; {} left.",
                plural(left.len(), "favourite")
            ))
        }
        _ => Err("Use or save a layout with the `layouts` tool".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(output: Vec<Output>) -> String {
        match output.into_iter().next() {
            Some(Output::Text(text)) => text,
            _ => panic!("expected text"),
        }
    }

    /// MEM-3: a clip already in the video is named with the first time it plays.
    #[test]
    fn a_clip_in_the_video_is_known_by_where_it_first_plays() {
        let mut document = crate::project::revision::EditDocument::from_recording(
            crate::sequence::tests::recording("rec", 2_000_000, &[]),
        )
        .unwrap();
        for track in &mut document.sequence.tracks {
            let mut again = track.clips.clone();
            track.clips.iter_mut().for_each(|c| c.start_us += 4_000_000);
            again.iter_mut().for_each(|c| c.start_us += 9_000_000);
            // The later one first: the order they were added in does not matter.
            again.append(&mut track.clips);
            track.clips = again;
        }
        let played = first_plays(&document);
        assert!(!played.is_empty());
        assert!(played.values().all(|at| *at == 4_000_000), "{played:?}");
    }

    /// Dogfood: a picture the agent made itself (`source: ""`) was told `check` asks for its
    /// credit. Only a file with someone to credit is.
    #[test]
    fn a_picture_with_no_web_origin_asks_no_credit() {
        let brought = commands::graphics::PictureBrought {
            project: None,
            src: "images/ship.png".into(),
            width: 10,
            height: 10,
            cost_usd: None,
            shown: true,
        };
        let own = brought_lines("g1", &brought, Some(false)).join("\n");
        assert!(!own.contains("credit"), "{own}");
        let credited = brought_lines("g1", &brought, Some(true)).join("\n");
        assert!(credited.contains("asks for its credit"), "{credited}");
        let picture = crate::graphics::pictures::Picture {
            file: "images/ship.png".into(),
            origin: crate::graphics::pictures::Origin::File,
            source: String::new(),
            from: None,
            brief: None,
            model: None,
            cost_usd: None,
            licence: None,
            page: None,
            mark: None,
        };
        assert_eq!(picture.credit(), None);
    }

    /// `score`: the whole video's music in one call and one undo step, replacing what was there.
    #[test]
    fn the_music_is_scored_in_one_call() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let mut ctx = Ctx::new(&host, "agent", false);
        let song = dir.path().join("song.wav");
        let status = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=330:duration=12",
            ])
            .arg(&song)
            .status()
            .unwrap();
        assert!(status.success());
        let _library = crate::music_library::TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let library_dir = crate::music_library::dir();
        let mine = crate::music_library::add(
            &library_dir,
            &song,
            Some("Score test".into()),
            vec!["scoretest".into()],
            crate::sequence::Licence {
                kind: crate::sequence::LicenceKind::NoCredit,
                source: None,
            },
        )
        .unwrap();
        let music = |ctx: &Ctx| -> usize {
            let opened = ctx.state.opened_project.lock();
            let document = opened.as_ref().unwrap().document();
            document
                .sequence
                .clips()
                .filter(|(t, c)| {
                    crate::sequence::clip_role(&document.assets, t, c)
                        == Some(crate::sequence::Role::Music)
                })
                .count()
        };
        let args = json!({ "kind": "music", "op": "score",
            "moods": [{ "atUs": 0, "mood": "scoretest" }] });
        let tool = super::super::tools::find("library").unwrap();
        let out = said(super::super::tools::call(tool, &mut ctx, args.clone()).unwrap());
        let again = super::super::tools::call(tool, &mut ctx, args);
        crate::music_library::remove(&library_dir, &mine.id).unwrap();
        assert!(out.contains("Music in 1 piece"), "{out}");
        assert!(out.contains(&mine.id), "{out}");
        again.unwrap();
        // Scored again, it replaced what was there; one undo takes it all.
        assert_eq!(music(&ctx), 1);
        super::super::tools::call(
            super::super::tools::find("undo").unwrap(),
            &mut ctx,
            json!({}),
        )
        .unwrap();
        assert_eq!(music(&ctx), 1);
        super::super::tools::call(
            super::super::tools::find("undo").unwrap(),
            &mut ctx,
            json!({}),
        )
        .unwrap();
        assert_eq!(music(&ctx), 0);
    }

    #[test]
    fn an_agent_finds_a_sound_and_places_it() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let ctx = Ctx::new(&host, "agent", false);
        let list = said(library(&ctx, json!({ "kind": "sound", "query": "whoosh" })).unwrap());
        assert!(list.starts_with("7 sounds"), "{list}");
        assert!(list.contains("\nwhoosh-whip 0.38s "), "{list}");
        let placed = said(
            library(
                &ctx,
                json!({ "kind": "sound", "op": "use", "name": "whoosh-fast", "atUs": 1_000_000 }),
            )
            .unwrap(),
        );
        assert!(
            placed.starts_with("Placed whoosh-fast at 0:01.00"),
            "{placed}"
        );
        assert!(library(&ctx, json!({ "kind": "sound", "op": "use", "name": "pop" })).is_err());
        // Status and scan count the placed sounds, not list them as the recording's own: a
        // myths video places dozens (dogfood, 2 Jan).
        let run = |name: &str| {
            let mut ctx = Ctx::new(&host, "agent", false);
            said(
                super::super::tools::call(
                    super::super::tools::find(name).unwrap(),
                    &mut ctx,
                    json!({}),
                )
                .unwrap(),
            )
        };
        let status = run("status");
        assert!(
            status.contains("; 1 file of music and sound effects (`timeline_get` lists them)."),
            "{status}"
        );
        assert!(!status.contains("(background)"), "{status}");
        assert!(!run("scan").contains("Other sound:"));
    }

    #[test]
    fn an_agent_finds_a_picture_and_copies_it_into_a_graphic() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let ctx = Ctx::new(&host, "agent", false);
        // The lesson wears App, so it sees the light look and the sourced pictures.
        let groups = said(library(&ctx, json!({ "kind": "image" })).unwrap());
        assert!(groups.contains("look light (style App's"), "{groups}");
        assert!(groups.contains("\n  light/devices 6: "), "{groups}");
        assert!(groups.contains("\n  sourced/people 4*: "), "{groups}");
        assert!(!groups.contains("broadsheet/"), "{groups}");
        let laptop = said(library(&ctx, json!({ "kind": "image", "query": "a laptop" })).unwrap());
        assert!(
            laptop.contains("\nlight/devices/laptop 1024x768: "),
            "{laptop}"
        );
        assert!(!laptop.contains("neon/"), "{laptop}");
        let found = said(
            library(
                &ctx,
                json!({ "kind": "image", "query": "server cooling fan", "look": "broadsheet" }),
            )
            .unwrap(),
        );
        assert!(
            found.contains("\nbroadsheet/ai-assets/compute/server-cooling-fan 1024x768: "),
            "{found}"
        );
        assert!(library(&ctx, json!({ "kind": "image", "look": "pastel" })).is_err());
        let shown = library(
            &ctx,
            json!({ "kind": "image", "op": "show", "name": "broadsheet/ai-assets/compute" }),
        )
        .unwrap();
        assert!(matches!(&shown[1], Output::Jpeg(j) if j.starts_with(&[0xFF, 0xD8])));
        let tool = crate::mcp::tools::find("graphic_add").unwrap();
        (tool.run)(
            &ctx,
            json!({ "template": "blank", "atUs": 0, "lengthUs": 1_000_000 }),
        )
        .unwrap();
        let graphic = with_reader(ctx.state, |r| {
            Ok(r.document()
                .assets
                .iter()
                .find(|a| a.is_graphic())
                .unwrap()
                .id
                .clone())
        })
        .unwrap();
        let used = said(
            library(
                &ctx,
                json!({ "kind": "image", "op": "use", "name": "sam-altman", "graphic": graphic }),
            )
            .unwrap(),
        );
        assert!(
            used.contains("use it as src=\"images/sourced-sam-altman.webp\""),
            "{used}"
        );
        assert!(used.contains("CC BY-SA 4.0"), "{used}");
        assert!(!used.contains("look"), "{used}");
        let stranger = said(
            library(
                &ctx,
                json!({ "kind": "image", "op": "use", "name": "server-rack-open", "graphic": graphic }),
            )
            .unwrap(),
        );
        assert!(
            stranger.contains("drawn for the broadsheet look, not this project's (light)"),
            "{stranger}"
        );
        let report = with_reader(ctx.state, |r| {
            Ok(crate::check::run(r.root(), r.document(), &[]))
        })
        .unwrap();
        assert!(report
            .findings
            .iter()
            .any(|f| f.kind == crate::check::Kind::ImageLicence
                && f.detail.contains("sourced-sam-altman.webp")));
        assert!(report
            .findings
            .iter()
            .any(|f| f.kind == crate::check::Kind::ImageLook
                && f.detail.contains("broadsheet-server-rack-open.webp")));
    }

    #[test]
    fn a_style_proposal_shows_each_reference_and_saves_nothing() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let image = dir.path().join("board.png");
        image::RgbaImage::from_pixel(1600, 900, image::Rgba([250, 250, 250, 255]))
            .save(&image)
            .unwrap();
        let clip = dir.path().join("reel.mp4");
        let made = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg("testsrc=size=640x360:rate=30:duration=4")
            .args(["-pix_fmt", "yuv420p"])
            .arg(&clip)
            .status()
            .unwrap();
        assert!(made.success());
        let host = crate::mcp::tests_support::BareHost::default();
        let ctx = Ctx::new(&host, "agent", false);
        let out = library(
            &ctx,
            json!({ "kind": "style", "op": "propose", "brief": "calm, lots of white",
                "references": [image.display().to_string(), clip.display().to_string(), "nothing.png"] }),
        )
        .unwrap();
        let text = match &out[0] {
            Output::Text(text) => text.clone(),
            _ => panic!("expected text"),
        };
        assert!(
            text.contains("1. Image ") && text.contains("calm, lots of white"),
            "{text}"
        );
        // Four seconds at two frames a second.
        assert!(
            text.contains("(4.0 s): a board of 8 frames, one every 0.50 s"),
            "{text}"
        );
        assert!(text.contains("3. nothing.png: no such file"), "{text}");
        assert!(text.contains("seven steps") && text.contains("On the user's pick only"));
        let jpegs = out[1..]
            .iter()
            .filter(|o| matches!(o, Output::Jpeg(b) if b.starts_with(&[0xFF, 0xD8])))
            .count();
        assert_eq!(jpegs, 2, "the image and the clip's board");
        assert!(library(&ctx, json!({ "kind": "style", "op": "propose" })).is_err());
    }

    #[test]
    fn a_folder_of_ten_graphics_comes_in_as_parts_each_passing_or_listed_with_its_reason() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..10 {
            let folder = dir.path().join(format!("g{i}"));
            std::fs::create_dir_all(&folder).unwrap();
            let extra = if i == 3 {
                "<link rel=\"stylesheet\" href=\"https://fonts.example.com/x.css\">"
            } else {
                ""
            };
            std::fs::write(
                folder.join("index.html"),
                format!(
                    "<html><head>{extra}<style>body {{ background: #101820; color: #F2F2F2; \
                     font-family: 'Space Grotesk'; }} b {{ color: #FEE715; }}</style></head>\
                     <body><b>Hi</b><script>gsap.from('b', {{ duration: 0.35, ease: \
                     \"back.out\" }})</script></body></html>"
                ),
            )
            .unwrap();
        }
        let host = crate::mcp::tests_support::BareHost::default();
        let ctx = Ctx::new(&host, "agent", false);
        let out = library(
            &ctx,
            json!({ "kind": "style", "op": "kit",
                "references": [dir.path().display().to_string()] }),
        )
        .unwrap();
        let Output::Text(said) = &out[0] else {
            panic!("text")
        };
        for line in [
            "10 graphic(s).",
            "#FEE715 10 accent",
            "Fonts: Space Grotesk (10).",
            "0.35 s at the median, eases back.out (10); nearest motion pack `",
            "(9 convert as they are; 1 have a problem converting won't fix)",
            "- g3: ",
            "fonts.example.com",
        ] {
            assert!(said.contains(line), "{line:?} in:\n{said}");
        }
        // Every graphic is listed: passing, or with its reason.
        for i in 0..10 {
            assert!(said.contains(&format!("- g{i}: ")), "g{i} in:\n{said}");
        }
        assert!(library(&ctx, json!({ "kind": "style", "op": "kit" })).is_err());
    }
}
