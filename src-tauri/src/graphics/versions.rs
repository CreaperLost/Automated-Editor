//! Versions of a graphic (GFX-4): a redo is made beside the graphic, not over it. A version is
//! a graphic of its own (its own folder, renders and undo-free source edits), marked in its
//! `graphic.json` as a version of the family's first graphic. One of a family plays: "use"
//! puts another where it plays, on the video's timeline and every short's own, as one undo
//! step, and its render is already there when it was looked at. A small fix (a word, a colour)
//! stays in place; a version is for trying another take of the graphic.
use super::{folder, read_source, write_source};
use crate::project::revision::EditDocument;
use crate::sequence::{Asset, Sequence};
use std::path::Path;

/// The first graphic of `asset_id`'s family: the one its versions are versions of.
pub fn family_root(root: &Path, asset_id: &str) -> String {
    read_source(&folder(root, asset_id))
        .ok()
        .and_then(|s| s.version_of)
        .unwrap_or_else(|| asset_id.to_string())
}

/// Every graphic of `asset_id`'s family in the project, the first one first, then its
/// versions in the order they were made.
pub fn family(document: &EditDocument, root: &Path, asset_id: &str) -> Vec<String> {
    let first = family_root(root, asset_id);
    let mut members: Vec<String> = document
        .assets
        .iter()
        .filter(|a| a.is_graphic() && (a.id == first || family_root(root, &a.id) == first))
        .map(|a| a.id.clone())
        .collect();
    // The first one leads even when its asset was listed later.
    if let Some(at) = members.iter().position(|id| *id == first) {
        let id = members.remove(at);
        members.insert(0, id);
    }
    members
}

/// Whether graphic `asset_id` plays anywhere: the video's timeline or a short's own.
pub fn plays(document: &EditDocument, asset_id: &str) -> bool {
    let on = |sequence: &Sequence| sequence.clips().any(|(_, c)| c.asset == asset_id);
    on(&document.sequence)
        || document
            .shorts
            .iter()
            .filter_map(|s| s.edit.as_ref())
            .any(|e| on(&e.sequence))
}

/// The graphic of `version`'s family that plays now, when `version` itself doesn't.
pub fn playing_instead(document: &EditDocument, root: &Path, version: &str) -> Option<String> {
    if plays(document, version) {
        return None;
    }
    family(document, root, version)
        .into_iter()
        .find(|id| id != version && plays(document, id))
}

/// `document` with every clip of `version`'s family playing `version` instead: the same
/// times, lengths and slots (a short keeps slots by clip).
pub fn swap(document: &EditDocument, root: &Path, version: &str) -> EditDocument {
    let family = family(document, root, version);
    let swap_in = |sequence: &mut Sequence| {
        for track in &mut sequence.tracks {
            for clip in &mut track.clips {
                if clip.asset != version && family.contains(&clip.asset) {
                    clip.asset = version.to_string();
                }
            }
        }
    };
    let mut next = document.clone();
    swap_in(&mut next.sequence);
    for short in &mut next.shorts {
        if let Some(edit) = &mut short.edit {
            swap_in(&mut edit.sequence);
        }
    }
    next
}

/// Copies graphic `from` into a new version of its family (its files, variables, style and
/// look), named like it, with `note` saying what is different. Returns its asset, not yet in
/// the document.
pub fn copy(root: &Path, from: &str, note: Option<&str>) -> Result<Asset, String> {
    let first = family_root(root, from);
    let asset = super::create_from_folder(root, &folder(root, from), None)?;
    let dir = folder(root, &asset.id);
    let made = (|| {
        let mut source = read_source(&dir)?;
        source.version_of = Some(first);
        source.note = note
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(|n| n.chars().take(200).collect());
        write_source(&dir, &source)
    })();
    if let Err(error) = made {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(error);
    }
    Ok(asset)
}

/// What one option (KIT-3) takes over the graphic's style: a palette, a motion pack or both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionParts {
    pub colours: Option<String>,
    pub motion: Option<String>,
}

impl OptionParts {
    /// In a few words, for the version's note.
    pub fn note(&self) -> String {
        match (&self.colours, &self.motion) {
            (Some(c), Some(m)) => format!("option: palette {c}, motion {m}"),
            (Some(c), None) => format!("option: palette {c}"),
            (None, Some(m)) => format!("option: motion {m}"),
            (None, None) => "option".into(),
        }
    }
}

/// The parts of `count - 1` options beside a graphic whose style uses palette `colours` and
/// motion pack `motion`, from the parts there are (`palettes`, `packs`, built-in first): the
/// next one the palette most like the style's; the one after the unusual one, the palette
/// least like it with the motion pack least like the style's (`palette_unlike` and
/// `pack_unlike` rank how far one is); a fourth the style's palette with another pack. Fewer
/// when there are not parts enough.
pub fn option_parts(
    colours: &str,
    motion: &str,
    palettes: &[String],
    packs: &[String],
    palette_unlike: impl Fn(&str) -> f32,
    pack_unlike: impl Fn(&str) -> f32,
    count: usize,
) -> Vec<OptionParts> {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b.trim());
    let mut other_palettes: Vec<&String> = palettes.iter().filter(|p| !same(p, colours)).collect();
    let mut other_packs: Vec<&String> = packs.iter().filter(|p| !same(p, motion)).collect();
    // Palettes most like the style's first, packs least like it first; ties keep the order.
    other_palettes.sort_by(|a, b| palette_unlike(a).total_cmp(&palette_unlike(b)));
    other_packs.sort_by(|a, b| pack_unlike(b).total_cmp(&pack_unlike(a)));
    let mut out = Vec::new();
    if let Some(palette) = other_palettes.first() {
        out.push(OptionParts {
            colours: Some(palette.to_string()),
            motion: None,
        });
    }
    if let Some(pack) = other_packs.first() {
        let palette = other_palettes.last();
        out.push(OptionParts {
            colours: palette.map(|p| p.to_string()),
            motion: Some(pack.to_string()),
        });
    }
    if let Some(pack) = other_packs.get(1).or(other_packs.first()) {
        out.push(OptionParts {
            colours: None,
            motion: Some(pack.to_string()),
        });
    }
    out.dedup();
    out.truncate(count.saturating_sub(1));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_made_beside_the_graphic_and_used_in_its_place() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let first =
            super::super::create(root, "key-point", Some("Rule"), &serde_json::Map::new()).unwrap();
        let mut document = EditDocument::default();
        let (placed, clip) = super::super::place(&document, first.clone(), 0, 3_000_000).unwrap();
        document = placed;

        let second = copy(root, &first.id, Some("bigger text")).unwrap();
        document.assets.push(second.clone());
        // A version of a version still belongs to the first graphic.
        let third = copy(root, &second.id, None).unwrap();
        document.assets.push(third.clone());
        assert_eq!(family_root(root, &third.id), first.id);
        assert_eq!(
            family(&document, root, &third.id),
            [first.id.clone(), second.id.clone(), third.id.clone()]
        );
        let source = read_source(&folder(root, &second.id)).unwrap();
        assert_eq!(source.note.as_deref(), Some("bigger text"));
        assert_eq!(source.name, "Rule");

        // Only the first plays; the others are shown in its place.
        assert_eq!(
            playing_instead(&document, root, &second.id),
            Some(first.id.clone())
        );
        assert_eq!(playing_instead(&document, root, &first.id), None);

        let used = swap(&document, root, &second.id);
        let (_, swapped) = used.sequence.clips().find(|(_, c)| c.id == clip).unwrap();
        assert_eq!(swapped.asset, second.id, "the same clip, now the version");
        assert!(plays(&used, &second.id) && !plays(&used, &first.id));
        // And back: the first is a member like any other.
        let back = swap(&used, root, &first.id);
        assert_eq!(back.sequence, document.sequence);
    }
    #[test]
    fn options_are_another_palette_then_an_unusual_pair() {
        let palettes = ["app", "broadsheet", "slate"].map(String::from);
        let packs = ["calm", "snappy", "firm", "kinetic"].map(String::from);
        let unlike = |name: &str| match name {
            "kinetic" => 3.0,
            "snappy" => 2.0,
            _ => 1.0,
        };
        let palette_unlike = |name: &str| match name {
            "broadsheet" => 5.0,
            _ => 1.0,
        };
        let three = option_parts("app", "calm", &palettes, &packs, palette_unlike, unlike, 3);
        assert_eq!(
            three,
            [
                OptionParts {
                    colours: Some("slate".into()),
                    motion: None
                },
                OptionParts {
                    colours: Some("broadsheet".into()),
                    motion: Some("kinetic".into())
                },
            ]
        );
        assert_eq!(
            three[1].note(),
            "option: palette broadsheet, motion kinetic"
        );
        let four = option_parts("App", "calm", &palettes, &packs, palette_unlike, unlike, 4);
        assert_eq!(four[2].motion.as_deref(), Some("snappy"));
        assert!(four[2].colours.is_none());
        // Only one palette: the options are motion packs.
        let few = option_parts(
            "app",
            "calm",
            &palettes[..1],
            &packs,
            palette_unlike,
            unlike,
            3,
        );
        assert_eq!(few.len(), 2);
        assert!(few.iter().all(|o| o.colours.is_none()));
    }
}
