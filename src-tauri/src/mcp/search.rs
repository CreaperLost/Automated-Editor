//! `source_search`: what was said, in every transcript, cut or not (see
//! [`crate::source_search`]), and what footage shows, from its notes ([`crate::source_notes`]);
//! a sparse board of one media for writing them.
use super::tools::{clock, params, schema, text, with_reader, Ctx, Output, ToolDef};
use super::views::{draw_text, fill};
use crate::source_search::{self, LIMIT_DEFAULT};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

pub static TOOLS: [ToolDef; 1] = [ToolDef {
    name: "source_search",
    description: "Finds a word or phrase in every transcript: the recording, imported takes and \
        videos, including what the edit cut out. Each hit: stream, recording time, where it \
        plays in the edit (or `cut`, or not on the timeline), word ids and the words around \
        it. Whole words in order; the last may be the start of one; long words match one \
        letter off. Use it to find a moment by what was said, or bring back a cut line \
        (`propose_edit` `restoreCuts`). It also finds footage by its notes (what it shows). \
        `media` alone: a board of 12 frames spread over it and its notes; footage without \
        notes gets them once with `media_import` `notes`, kept by its bytes for every project. \
        `stock`: one board of free stock (Pexels, Pixabay, NASA) to propose. `everywhere`: \
        every project and recording on Home, by words said, the program in front and clicks \
        in it; needs no open project.",
    schema: schema::<SearchArgs>,
    read_only: true,
    run: source_search_tool,
}];

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SearchArgs {
    /// A word or phrase.
    #[serde(default)]
    pub query: String,
    /// A media id: its board and notes.
    #[serde(default)]
    pub media: Option<String>,
    /// Only this stream (`<asset>.<stream>`). Default: every transcribed one.
    #[serde(default)]
    pub stream: Option<String>,
    /// At most this many hits. Default 20, at most 100.
    #[serde(default)]
    pub limit: Option<usize>,
    /// Instead: words for stock, asked of every connected site (Pexels, Pixabay: the user's
    /// keys; NASA) and shown as previews; nothing is downloaded. `media_import` `stock`
    /// proposes the ones to import.
    #[serde(default)]
    pub stock: Option<String>,
    /// Search every project and recording (words, programs in front, clicks), not only the
    /// open one.
    #[serde(default)]
    pub everywhere: bool,
    /// Stock: video (default) or photo.
    #[serde(default)]
    pub stock_kind: crate::stock::StockKind,
    /// Stock: landscape, portrait or square.
    #[serde(default)]
    pub orientation: Option<String>,
}

/// Frames on a media's board.
const BOARD_TILES: u64 = 12;
const BOARD_COLUMNS: u32 = 4;
const TILE_HEIGHT: u32 = 180;

fn source_search_tool(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: SearchArgs = params(args)?;
    if let Some(words) = &args.stock {
        let web = crate::stock::Web::from_keychain()?;
        let root = with_reader(ctx.state, |r| Ok(r.root().to_path_buf())).ok();
        return stock_results(&web, words, &args, root.as_deref());
    }
    let notes_dir = crate::source_notes::dir(&ctx.host.config_dir());
    if let Some(media) = &args.media {
        return media_board(ctx, media, &notes_dir);
    }
    if args.query.trim().is_empty() {
        return Err("Give a `query`, a `media` id for its board, or `stock` words".into());
    }
    if args.everywhere {
        // The open project too, wherever it was saved: Home lists only its own folders.
        let open: Vec<String> =
            with_reader(ctx.state, |r| Ok(r.root().to_string_lossy().into_owned()))
                .into_iter()
                .collect();
        let (projects, recordings) = crate::find::everywhere(&open);
        let found = crate::find::search(
            &projects,
            &recordings,
            &args.query,
            args.limit.unwrap_or(crate::find::LIMIT_DEFAULT),
            &|| false,
        )?;
        return text(crate::find::text(&found, args.query.trim()));
    }
    let (results, assets, root) = with_reader(ctx.state, |reader| {
        Ok((
            source_search::search(
                reader.root(),
                &reader.history().current,
                &args.query,
                args.stream.as_deref(),
                args.limit.unwrap_or(LIMIT_DEFAULT),
            )?,
            reader.document().assets.clone(),
            reader.root().to_path_buf(),
        ))
    })?;
    let mut out = source_search::text(&results, args.query.trim());
    let mut shown = Vec::new();
    for asset in assets.iter().filter(|a| !a.is_graphic() && !a.missing) {
        let Ok(print) = crate::source_notes::fingerprint(&root, asset) else {
            continue;
        };
        let Some(notes) = crate::source_notes::load(&notes_dir, &print) else {
            continue;
        };
        for (at, line) in notes.matching(&args.query) {
            shown.push(match at {
                Some(at) => format!("{} ({}) at {}: {line}", asset.id, asset.name, clock(at)),
                None => format!("{} ({}) shows: {line}", asset.id, asset.name),
            });
        }
    }
    if !shown.is_empty() {
        out.push_str(&format!(
            "\nIn the footage's notes (times on the media's own clock):\n{}",
            shown.join("\n")
        ));
    }
    text(out)
}

/// Stock for `words` from every connected site: one numbered list, best fit first, each
/// clip once, and a board of their previews. `root` marks what the project already has.
pub(crate) fn stock_results(
    fetch: &dyn crate::stock::Fetch,
    words: &str,
    args: &SearchArgs,
    root: Option<&std::path::Path>,
) -> Result<Vec<Output>, String> {
    let (sources, mut notes) = fetch.sources();
    let found = crate::stock::search(
        fetch,
        &sources,
        words,
        args.stock_kind,
        args.orientation.as_deref(),
        args.limit.unwrap_or(crate::stock::LIMIT_DEFAULT),
    )?;
    notes.extend(found.notes);
    let names: Vec<&str> = sources.iter().map(|s| s.name()).collect();
    if found.hits.is_empty() {
        notes.insert(
            0,
            format!("Nothing for \"{}\" on {}.", words.trim(), names.join(", ")),
        );
        return text(notes.join("\n"));
    }
    let mut lines = vec![format!(
        "{} from {}, best fit first, each clip once; nothing downloaded. Numbered as on the \
         board. Propose the ones that fit with `media_import` `stock` (their ids): the user \
         accepts and the app imports them with their licence.",
        found.hits.len(),
        names.join(", ")
    )];
    let mut tiles = Vec::new();
    for (n, hit) in found.hits.iter().enumerate() {
        let had = root.is_some_and(|r| {
            r.join(crate::stock::DIR)
                .join(hit.item.file_name())
                .exists()
        });
        lines.push(format!(
            "{}. {}{}",
            n + 1,
            hit.item.line(),
            if had {
                " (already in this project)"
            } else {
                ""
            }
        ));
        if let Some(picture) = &hit.preview {
            let picture =
                picture.resize(TILE_HEIGHT * 16 / 9, TILE_HEIGHT, image::imageops::Triangle);
            tiles.push((
                format!("{}  {}", n + 1, hit.item.source.name()),
                picture.to_rgba8(),
            ));
        }
    }
    if found
        .hits
        .iter()
        .any(|h| !h.item.licence().kind.needs_no_credit())
    {
        lines.push(
            "NASA's need NASA named as the source in the description (`publish` `op: set`).".into(),
        );
    }
    lines.extend(notes);
    let mut out = vec![Output::Text(lines.join("\n"))];
    if !tiles.is_empty() {
        out.push(Output::Jpeg(board(&tiles)?));
    }
    Ok(out)
}

/// `tiles` side by side, [`BOARD_COLUMNS`] a row, each with its label, as a JPEG.
fn board(tiles: &[(String, image::RgbaImage)]) -> Result<Vec<u8>, String> {
    board_sized(tiles, TILE_HEIGHT, BOARD_COLUMNS)
}

/// `tiles` (each at most `tile_height` high) `columns` a row, each with its label, as a JPEG.
pub(super) fn board_sized(
    tiles: &[(String, image::RgbaImage)],
    tile_height: u32,
    columns: u32,
) -> Result<Vec<u8>, String> {
    let width = tiles.iter().map(|(_, f)| f.width()).max().unwrap_or(1);
    let columns = columns.min(tiles.len() as u32).max(1);
    let rows = (tiles.len() as u32).div_ceil(columns);
    let mut board = image::RgbaImage::from_pixel(
        width * columns,
        tile_height * rows,
        image::Rgba([16, 16, 16, 255]),
    );
    for (i, (label, frame)) in tiles.iter().enumerate() {
        let (x, y) = (
            (i as u32 % columns) * width,
            (i as u32 / columns) * tile_height,
        );
        image::imageops::overlay(&mut board, frame, x as i64, y as i64);
        let label_top = (y + tile_height) as i64 - 20;
        fill(
            &mut board,
            x as i64,
            label_top,
            x as i64 + (8 + 8 * label.chars().count() as i64).max(64),
            (y + tile_height) as i64,
            image::Rgba([0, 0, 0, 200]),
        );
        draw_text(
            &mut board,
            x as i64 + 4,
            (y + tile_height) as i64 - 18,
            label,
            14.0,
            image::Rgba([255, 255, 255, 255]),
        );
    }
    let rgb = image::DynamicImage::ImageRgba8(board).to_rgb8();
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 75)
        .encode_image(&rgb)
        .map_err(|e| format!("Could not encode the board: {e}"))?;
    Ok(jpeg)
}

/// A board of [`BOARD_TILES`] frames spread over media `id`'s picture, and its notes.
fn media_board(ctx: &Ctx, id: &str, notes_dir: &std::path::Path) -> Result<Vec<Output>, String> {
    use crate::sequence::StreamKind;
    let (asset, root) = with_reader(ctx.state, |reader| {
        let asset = reader
            .document()
            .asset(id)
            .cloned()
            .ok_or_else(|| format!("No media {id}"))?;
        Ok((asset, reader.root().to_path_buf()))
    })?;
    let notes = crate::source_notes::fingerprint(&root, &asset)
        .ok()
        .and_then(|print| crate::source_notes::load(notes_dir, &print));
    let mut lines = vec![match &notes {
        Some(n) => format!(
            "{} ({}) has notes; don't describe it again. {}{}",
            asset.id,
            asset.name,
            n.description,
            if n.tags.is_empty() {
                String::new()
            } else {
                format!(" [{}]", n.tags.join(", "))
            }
        ),
        None => format!(
            "{} ({}, {}) has no notes yet: from the board, give `media_import` `notes` once \
             (description, tags, moments at the times shown).",
            asset.id,
            asset.name,
            clock(asset.duration_us)
        ),
    }];
    if let Some(n) = &notes {
        lines.extend(
            n.moments
                .iter()
                .map(|m| format!("{}: {}", clock(m.at_us), m.text)),
        );
    }
    let Some(stream) = asset.streams.iter().find(|s| s.kind == StreamKind::Picture) else {
        lines.push("It has no picture to show.".into());
        return text(lines.join("\n"));
    };
    let source = crate::sequence::sources::stream_source(&root, &asset, &stream.id)?;
    let tiles = if asset.kind == crate::sequence::AssetKind::Image {
        1
    } else {
        BOARD_TILES
    };
    // Footage from elsewhere: one frame per shot, and where shots start (FTG-7).
    let shots = if asset.kind == crate::sequence::AssetKind::Video {
        match &source {
            crate::sequence::sources::StreamSource::Video(file) => {
                crate::media::shots::detect(file).unwrap_or_default()
            }
            _ => Vec::new(),
        }
    } else {
        Vec::new()
    };
    let times: Vec<u64> = if shots.is_empty() {
        (0..tiles)
            .map(|i| asset.duration_us * (2 * i + 1) / (2 * tiles))
            .collect()
    } else {
        let starts: Vec<String> = std::iter::once(0)
            .chain(shots.iter().copied())
            .map(clock)
            .collect();
        lines.push(format!(
            "{} shots, starting at {}; the board shows one frame of each{}.",
            starts.len(),
            starts.join(", "),
            if starts.len() > tiles as usize {
                " (the longest)"
            } else {
                ""
            }
        ));
        crate::media::shots::board_times(&shots, asset.duration_us, tiles as usize)
    };
    let mut frames = Vec::new();
    for at in times {
        let jpeg = crate::commands::thumbs::thumbnail(&root, &asset.id, &source, at, TILE_HEIGHT)?;
        if let Some(jpeg) = jpeg {
            let picture = image::load_from_memory(&jpeg)
                .map_err(|e| format!("Could not read a frame: {e}"))?
                .to_rgba8();
            frames.push((at, picture));
        }
    }
    if frames.is_empty() {
        lines.push("No frame could be read.".into());
        return text(lines.join("\n"));
    }
    let tiles: Vec<(String, image::RgbaImage)> =
        frames.into_iter().map(|(at, f)| (clock(at), f)).collect();
    let jpeg = board(&tiles)?;
    Ok(vec![Output::Text(lines.join("\n")), Output::Jpeg(jpeg)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searching_everywhere_takes_in_the_open_project_wherever_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let out = (crate::mcp::tools::find("source_search").unwrap().run)(
            &ctx,
            serde_json::json!({ "query": "next step", "everywhere": true }),
        )
        .unwrap();
        let Output::Text(found) = &out[0] else {
            panic!("no text")
        };
        assert!(
            found.contains("said project \"Lesson\""),
            "the open project, saved outside Home's folders, was not searched: {found}"
        );
    }

    /// A real search on every site with a key here (NASA needs none):
    /// `STOCK_PROBE="rocket launch" STOCK_PROBE_OUT=/tmp/board.jpg cargo test --lib
    /// stock_probe -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn stock_probe() {
        let words = std::env::var("STOCK_PROBE").unwrap_or_else(|_| "rocket launch".into());
        let web = crate::stock::Web::from_keychain().unwrap();
        let args: SearchArgs = serde_json::from_value(serde_json::json!({
            "stock": words,
            "stockKind": std::env::var("STOCK_PROBE_KIND").unwrap_or_else(|_| "video".into()),
        }))
        .unwrap();
        if let Ok(id) = std::env::var("STOCK_PROBE_ITEM") {
            eprintln!("{:#?}", crate::stock::item(&web, &id));
            return;
        }
        let out = stock_results(&web, &words, &args, None).unwrap();
        for o in &out {
            match o {
                Output::Text(t) => eprintln!("{t}"),
                Output::Jpeg(j) => {
                    if let Ok(path) = std::env::var("STOCK_PROBE_OUT") {
                        std::fs::write(path, j).unwrap();
                    }
                }
                _ => {}
            }
        }
    }
}
