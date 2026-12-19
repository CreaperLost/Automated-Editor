//! Intake into parts (KIT-8): a folder of HTML graphics someone likes, measured into the four
//! parts' terms: its colours with the palette roles they likely play, its fonts, its motion
//! (GSAP durations and eases, the nearest motion pack), and each graphic's gate checks on its
//! files alone, so the agent converts them onto roles and verbs and lists what fails. Nothing
//! is saved, and imported graphics are never bundled (their licences are unknown).
use super::measure::{self, Swatch};
use crate::graphics::gate::{self, Check, Status};
use std::collections::BTreeMap;
use std::path::Path;

/// Graphics read at most.
pub const MOST: usize = 40;
/// Text files read with a graphic.
const TEXT: [&str; 4] = ["html", "htm", "css", "js"];

/// One graphic found: a folder holding `index.html` (and its other files), or a loose `.html`.
#[derive(Clone, Debug)]
pub struct Graphic {
    pub name: String,
    pub html: String,
    pub files: Vec<(String, String)>,
}

/// What the folder's graphics hold, all together and one by one.
#[derive(Clone, Debug, Default)]
pub struct Intake {
    pub graphics: Vec<Report>,
    /// Colours by how many graphics use them, most first, with a likely role.
    pub colours: Vec<(Swatch, usize, Option<&'static str>)>,
    /// Font families by how many graphics use them, most first.
    pub fonts: Vec<(String, usize)>,
    /// GSAP and CSS durations in seconds, and eases by use.
    pub durations: Vec<f32>,
    pub eases: Vec<(String, usize)>,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub name: String,
    /// The gate's warnings and failures on its files.
    pub problems: Vec<Check>,
    /// Raw colours and other raw values (fonts, radii, timings) to turn into the parts.
    pub raw_colours: usize,
    pub raw_other: usize,
    pub on_contract: bool,
}

/// Checks converting a graphic onto the parts fixes: colours as roles, raw values as tokens,
/// text as variables, a portrait block.
const CONVERTS: [&str; 4] = ["brandColours", "contract", "fixedText", "portrait"];

impl Report {
    pub fn fails(&self) -> bool {
        self.problems.iter().any(|c| c.status == Status::Fail)
    }

    /// What converting it fixes, by check label.
    pub fn to_convert(&self) -> Vec<&str> {
        self.problems
            .iter()
            .filter(|c| CONVERTS.contains(&c.id.as_str()))
            .map(|c| c.label.as_str())
            .collect()
    }

    /// Failures converting it won't fix (it reaches the network, a 3D fault...).
    pub fn blockers(&self) -> Vec<&Check> {
        self.problems
            .iter()
            .filter(|c| c.status == Status::Fail && !CONVERTS.contains(&c.id.as_str()))
            .collect()
    }
}

/// The graphics in `folder`: each sub-folder with an `index.html`, and each loose `.html`.
pub fn find(folder: &Path) -> Result<Vec<Graphic>, String> {
    let mut entries: Vec<_> = std::fs::read_dir(folder)
        .map_err(|e| format!("{}: {e}", folder.display()))?
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    let mut out = Vec::new();
    for path in entries {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if path.is_dir() && path.join("index.html").is_file() {
            let mut files = Vec::new();
            read_texts(&path, &path, &mut files);
            let html = files
                .iter()
                .find(|(p, _)| p == "index.html")
                .map(|(_, t)| t.clone())
                .unwrap_or_default();
            out.push(Graphic { name, html, files });
        } else if path.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("html"))
        {
            let html = std::fs::read_to_string(&path).unwrap_or_default();
            out.push(Graphic {
                name,
                files: vec![("index.html".into(), html.clone())],
                html,
            });
        }
        if out.len() >= MOST {
            break;
        }
    }
    if out.is_empty() {
        return Err(format!(
            "No HTML graphics in {}: give a folder of graphic folders (each with an \
             index.html) or of .html files",
            folder.display()
        ));
    }
    Ok(out)
}

fn read_texts(root: &Path, dir: &Path, out: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "node_modules") {
                read_texts(root, &path, out);
            }
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| TEXT.contains(&e.to_ascii_lowercase().as_str()))
        {
            if let (Ok(text), Ok(rel)) = (std::fs::read_to_string(&path), path.strip_prefix(root)) {
                out.push((rel.to_string_lossy().replace('\\', "/"), text));
            }
        }
    }
}

/// Measures `graphics` together and checks each.
pub fn measure(graphics: &[Graphic]) -> Intake {
    let mut colour_uses: BTreeMap<[u8; 3], usize> = BTreeMap::new();
    let mut font_uses: BTreeMap<String, usize> = BTreeMap::new();
    let mut ease_uses: BTreeMap<String, usize> = BTreeMap::new();
    let mut durations = Vec::new();
    let mut reports = Vec::new();
    for graphic in graphics {
        let all_text: String = graphic
            .files
            .iter()
            .map(|(_, t)| t.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let (colours, others) = gate::hard_coded(&all_text);
        let mut seen = std::collections::BTreeSet::new();
        for rgb in colours.iter().filter_map(|c| parse_colour(c)) {
            if seen.insert(rgb) {
                *colour_uses.entry(rgb).or_default() += 1;
            }
        }
        let mut fonts = std::collections::BTreeSet::new();
        for value in others.iter().filter_map(|o| o.strip_prefix("font-family:")) {
            if let Some(family) = value
                .split(',')
                .next()
                .map(|f| f.trim().trim_matches(['"', '\'']).trim().to_string())
                .filter(|f| !f.is_empty())
            {
                fonts.insert(family);
            }
        }
        for family in fonts {
            *font_uses.entry(family).or_default() += 1;
        }
        let (found, eases) = motion_values(&all_text);
        durations.extend(found);
        for ease in eases {
            *ease_uses.entry(ease).or_default() += 1;
        }
        let mut problems: Vec<Check> = gate::static_checks(&graphic.html, &graphic.files, &[])
            .into_iter()
            .filter(|c| c.status != Status::Pass)
            .collect();
        problems.sort_by_key(|c| c.status != Status::Fail);
        reports.push(Report {
            name: graphic.name.clone(),
            problems,
            raw_colours: colours.len(),
            raw_other: others.len(),
            on_contract: gate::on_contract(&graphic.html),
        });
    }
    // Colours as swatches weighted by how many graphics use them; their likely roles.
    let total: usize = colour_uses.values().sum::<usize>().max(1);
    let mut ranked: Vec<([u8; 3], usize)> = colour_uses.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let swatches: Vec<Swatch> = ranked
        .iter()
        .take(12)
        .map(|(rgb, n)| Swatch {
            rgb: *rgb,
            share: *n as f32 / total as f32,
        })
        .collect();
    let roles = measure::guess_roles(&swatches);
    let colours = swatches
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let n = ranked[i].1;
            let role = roles.iter().find(|(_, j)| *j == i).map(|(r, _)| *r);
            (s.clone(), n, role)
        })
        .collect();
    let by_use = |map: BTreeMap<String, usize>| {
        let mut list: Vec<(String, usize)> = map.into_iter().collect();
        list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        list
    };
    Intake {
        graphics: reports,
        colours,
        fonts: by_use(font_uses),
        durations,
        eases: by_use(ease_uses),
    }
}

/// `#rgb`, `#rrggbb` (alpha dropped) or `rgb(a)(r, g, b...)`.
fn parse_colour(text: &str) -> Option<[u8; 3]> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix('#') {
        let full: String = match hex.len() {
            3 | 4 => hex.chars().take(3).flat_map(|c| [c, c]).collect(),
            6 | 8 => hex[..6].to_string(),
            _ => return None,
        };
        let byte = |i: usize| u8::from_str_radix(&full[i..i + 2], 16).ok();
        return Some([byte(0)?, byte(2)?, byte(4)?]);
    }
    let lower = text.to_ascii_lowercase();
    let inner = lower
        .strip_prefix("rgba(")
        .or_else(|| lower.strip_prefix("rgb("))?
        .trim_end_matches(')');
    let parts: Vec<u8> = inner
        .split([',', ' ', '/'])
        .filter(|p| !p.is_empty())
        .take(3)
        .filter_map(|p| {
            p.trim()
                .parse::<f32>()
                .ok()
                .map(|v| v.clamp(0.0, 255.0) as u8)
        })
        .collect();
    (parts.len() == 3).then(|| [parts[0], parts[1], parts[2]])
}

/// Durations (seconds) and eases written in scripts and styles: GSAP's `duration: 0.6` and
/// `ease: "power3.out"`, CSS's `transition`/`animation` seconds and milliseconds.
fn motion_values(text: &str) -> (Vec<f32>, Vec<String>) {
    let mut durations = Vec::new();
    let mut eases = Vec::new();
    let lower = text.to_ascii_lowercase();
    for (at, _) in lower.match_indices("duration") {
        let rest = lower[at + 8..].trim_start_matches(['"', '\'', ' ']);
        let Some(rest) = rest.strip_prefix(':') else {
            continue;
        };
        let number: String = rest
            .trim_start()
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let unit = &rest.trim_start()[number.len()..];
        if let Ok(v) = number.parse::<f32>() {
            // `ms` is milliseconds; bare numbers above 20 are too (an animation-duration in ms).
            let s = if unit.starts_with("ms") || v > 20.0 {
                v / 1000.0
            } else {
                v
            };
            if s > 0.0 && s <= 10.0 {
                durations.push(s);
            }
        }
    }
    for (at, _) in text.match_indices("ease") {
        let rest = text[at + 4..].trim_start_matches(['"', '\'', ' ']);
        let Some(rest) = rest.strip_prefix(':') else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            continue;
        };
        if let Some(end) = rest[1..].find(quote) {
            let ease = rest[1..1 + end].trim().to_string();
            if !ease.is_empty() && ease.len() < 40 {
                eases.push(ease);
            }
        }
    }
    (durations, eases)
}

/// Every motion pack's name and duration (ms), for [`nearest_pack`].
pub fn packs() -> Vec<(String, f32)> {
    use super::parts;
    parts::names(parts::Kind::Motion)
        .into_iter()
        .filter_map(|name| parts::motion(&name).ok().map(|p| (name, p.duration)))
        .collect()
}

/// The motion pack whose duration is nearest `seconds`, from `packs` (name, duration in ms).
pub fn nearest_pack(seconds: f32, packs: &[(String, f32)]) -> Option<String> {
    let ms = seconds * 1000.0;
    packs
        .iter()
        .min_by(|a, b| (a.1 / ms).ln().abs().total_cmp(&(b.1 / ms).ln().abs()))
        .map(|(name, _)| name.clone())
}

pub fn median(values: &[f32]) -> Option<f32> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted.get(sorted.len() / 2).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(dir: &Path, name: &str, ground: &str, ink: &str, accent: &str, extra: &str) {
        let folder = dir.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("index.html"),
            format!(
                "<!doctype html><html><head><style>\
                 body {{ background: {ground}; color: {ink}; font-family: 'Inter', sans-serif; }}\
                 .tag {{ background: {accent}; border-radius: 12px; }}\
                 </style></head><body><div class=\"tag\">New</div>{extra}\
                 <script>gsap.from('.tag', {{ duration: 0.6, ease: \"power3.out\" }});</script>\
                 </body></html>"
            ),
        )
        .unwrap();
    }

    #[test]
    fn a_folder_of_graphics_reads_as_roles_fonts_and_motion_with_each_checked() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..9 {
            card(
                dir.path(),
                &format!("card-{i}"),
                "#F7F3EA",
                "#1A1A1A",
                "#E4572E",
                "",
            );
        }
        // One reaches the network: it is listed with why.
        card(
            dir.path(),
            "card-net",
            "#F7F3EA",
            "#1A1A1A",
            "#E4572E",
            "<img src=\"https://example.com/a.png\">",
        );
        std::fs::write(dir.path().join("notes.txt"), "not a graphic").unwrap();
        let found = find(dir.path()).unwrap();
        assert_eq!(found.len(), 10);
        let intake = measure(&found);
        assert_eq!(intake.graphics.len(), 10);
        let role = |hex: &str| {
            intake
                .colours
                .iter()
                .find(|(s, _, _)| s.hex() == hex)
                .and_then(|(_, _, r)| *r)
        };
        assert_eq!(role("#E4572E"), Some("accent"), "{:?}", intake.colours);
        assert_eq!(intake.fonts[0], ("Inter".to_string(), 10));
        assert_eq!(median(&intake.durations), Some(0.6));
        assert_eq!(intake.eases[0], ("power3.out".to_string(), 10));
        let net = intake
            .graphics
            .iter()
            .find(|g| g.name == "card-net")
            .unwrap();
        assert!(net.fails(), "{:?}", net.problems);
        assert!(net.problems[0].reason.contains("example.com"));
        assert!(intake
            .graphics
            .iter()
            .all(|g| !g.on_contract && g.raw_colours == 3));
    }

    #[test]
    fn colours_and_motion_values_are_read_in_their_usual_spellings() {
        assert_eq!(parse_colour("#fa0"), Some([255, 170, 0]));
        assert_eq!(parse_colour("#E4572E80"), Some([0xE4, 0x57, 0x2E]));
        assert_eq!(parse_colour("rgba(10, 20, 30, 0.5)"), Some([10, 20, 30]));
        let (d, e) = motion_values(
            "gsap.to(x, { duration: 0.4, ease: 'expo.out' }); .a { animation-duration: 300ms }",
        );
        assert_eq!(d, vec![0.4, 0.3]);
        assert_eq!(e, vec!["expo.out".to_string()]);
        let packs = vec![("snappy".to_string(), 300.0), ("calm".to_string(), 900.0)];
        assert_eq!(nearest_pack(0.4, &packs).as_deref(), Some("snappy"));
        assert_eq!(nearest_pack(0.8, &packs).as_deref(), Some("calm"));
    }
}
