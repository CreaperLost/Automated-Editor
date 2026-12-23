//! A colour grade for the camera or screen picture (FX-5): exposure, contrast, saturation and warmth,
//! then an imported `.cube` LUT, baked into one 3D table that the GPU samples with its own
//! filtering and the CPU path samples the same way, so the preview and the export match.
use crate::style::Grade;
use std::path::{Path, PathBuf};

/// The baked table's side: 33 points from 0 to 1 per channel, as most `.cube` files use.
pub const SIZE: usize = 33;
/// A `.cube` file larger than this is refused (a 65³ table is about 7 MB of text).
const MAX_CUBE_BYTES: u64 = 24 * 1024 * 1024;
/// The project folder imported LUTs are copied into.
pub const FOLDER: &str = "luts";

/// A 3D table from colour to colour, red changing fastest, as RGBA bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct Lut {
    pub size: usize,
    pub rgba: Vec<u8>,
    /// Tells tables apart, for the GPU's texture cache.
    pub key: u64,
}

/// A parsed `.cube` 3D LUT (Adobe/Resolve format), values as written.
#[derive(Clone, Debug, PartialEq)]
pub struct Cube {
    pub size: usize,
    /// `size`³ RGB triples, red changing fastest.
    pub table: Vec<[f32; 3]>,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
}

/// Reads a `.cube` file's text: `LUT_3D_SIZE`, optional `DOMAIN_MIN`/`DOMAIN_MAX` and
/// `TITLE`, `#` comments, then the table. A 1D LUT is refused.
pub fn parse_cube(text: &str) -> Result<Cube, String> {
    let mut size = None;
    let mut domain_min = [0.0f32; 3];
    let mut domain_max = [1.0f32; 3];
    let mut table = Vec::new();
    let triple = |rest: &str| -> Result<[f32; 3], String> {
        let values: Vec<f32> = rest
            .split_whitespace()
            .map(|v| v.parse::<f32>().map_err(|_| format!("Not a number: {v}")))
            .collect::<Result<_, _>>()?;
        match values[..] {
            [r, g, b] if r.is_finite() && g.is_finite() && b.is_finite() => Ok([r, g, b]),
            _ => Err(format!("Expected three numbers: {rest}")),
        }
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match word {
            "TITLE" | "LUT_3D_INPUT_RANGE" => {}
            "LUT_1D_SIZE" => return Err("This is a 1D LUT; import a 3D one".into()),
            "LUT_3D_SIZE" => {
                let n: usize = rest
                    .trim()
                    .parse()
                    .map_err(|_| format!("Bad LUT_3D_SIZE: {rest}"))?;
                if !(2..=129).contains(&n) {
                    return Err(format!("LUT_3D_SIZE {n} is outside 2 to 129"));
                }
                size = Some(n);
                table.reserve(n * n * n);
            }
            "DOMAIN_MIN" => domain_min = triple(rest)?,
            "DOMAIN_MAX" => domain_max = triple(rest)?,
            _ if word.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.') => {
                table.push(triple(line)?);
            }
            _ => {}
        }
    }
    let size = size.ok_or("No LUT_3D_SIZE line: not a 3D .cube LUT")?;
    if table.len() != size * size * size {
        return Err(format!(
            "The table has {} entries; LUT_3D_SIZE {size} needs {}",
            table.len(),
            size * size * size
        ));
    }
    if (0..3).any(|c| domain_max[c] <= domain_min[c]) {
        return Err("DOMAIN_MAX must be above DOMAIN_MIN".into());
    }
    Ok(Cube {
        size,
        table,
        domain_min,
        domain_max,
    })
}

impl Cube {
    /// The table at `rgb` (0 to 1), trilinear.
    fn sample(&self, rgb: [f32; 3]) -> [f32; 3] {
        let n = self.size;
        let mut base = [0usize; 3];
        let mut frac = [0f32; 3];
        for c in 0..3 {
            let t = ((rgb[c] - self.domain_min[c]) / (self.domain_max[c] - self.domain_min[c]))
                .clamp(0.0, 1.0)
                * (n - 1) as f32;
            base[c] = (t.floor() as usize).min(n - 2);
            frac[c] = t - base[c] as f32;
        }
        trilinear(n, base, frac, |i| self.table[i])
    }
}

fn trilinear(n: usize, base: [usize; 3], f: [f32; 3], at: impl Fn(usize) -> [f32; 3]) -> [f32; 3] {
    let index = |r: usize, g: usize, b: usize| r + g * n + b * n * n;
    let mut out = [0f32; 3];
    for (corner, weight) in (0..8).map(|k| {
        let (dr, dg, db) = (k & 1, (k >> 1) & 1, (k >> 2) & 1);
        let w = [dr, dg, db]
            .iter()
            .zip(f)
            .map(|(&d, f)| if d == 1 { f } else { 1.0 - f })
            .product::<f32>();
        (index(base[0] + dr, base[1] + dg, base[2] + db), w)
    }) {
        if weight == 0.0 {
            continue;
        }
        let value = at(corner);
        for c in 0..3 {
            out[c] += value[c] * weight;
        }
    }
    out
}

pub(super) fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

pub(super) fn to_srgb(v: f32) -> f32 {
    let v = v.max(0.0);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// How much of a channel's light a full step of warmth or tint moves.
pub(super) const BALANCE: f32 = 0.2;

/// Whether `grade` changes nothing (no table needed).
pub fn is_neutral(grade: &Grade) -> bool {
    grade.exposure == 0.0
        && grade.contrast == 0.0
        && grade.saturation == 0.0
        && grade.warmth == 0.0
        && grade.tint == 0.0
        && (grade.lut.is_empty() || grade.lut_amount <= 0.0)
}

/// What `grade` does to one colour (RGB, 0 to 1, as displayed): exposure, warmth and tint on light,
/// contrast about mid grey, saturation about Rec. 709 luma, then the LUT, `lutAmount` of the
/// way.
pub fn apply(grade: &Grade, cube: Option<&Cube>, rgb: [f32; 3]) -> [f32; 3] {
    let gain = 2f32.powf(grade.exposure.clamp(-2.0, 2.0));
    let warmth = grade.warmth.clamp(-1.0, 1.0) * BALANCE;
    let tint = grade.tint.clamp(-1.0, 1.0) * BALANCE;
    let mut c = rgb.map(to_linear);
    c[0] *= gain * (1.0 + warmth);
    c[1] *= gain * (1.0 - tint);
    c[2] *= gain * (1.0 - warmth);
    let mut c = c.map(|v| to_srgb(v).min(1.0));
    let contrast = 1.0 + grade.contrast.clamp(-1.0, 1.0);
    c = c.map(|v| ((v - 0.5) * contrast + 0.5).clamp(0.0, 1.0));
    let luma = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let saturation = 1.0 + grade.saturation.clamp(-1.0, 1.0);
    c = c.map(|v| (luma + (v - luma) * saturation).clamp(0.0, 1.0));
    if let Some(cube) = cube {
        let amount = grade.lut_amount.clamp(0.0, 1.0);
        let looked = cube.sample(c);
        for i in 0..3 {
            c[i] = (c[i] + (looked[i] - c[i]) * amount).clamp(0.0, 1.0);
        }
    }
    c
}

/// `grade` as one table, or `None` when it changes nothing.
pub fn bake(grade: &Grade, cube: Option<&Cube>) -> Option<Lut> {
    if is_neutral(grade) && cube.is_none() {
        return None;
    }
    let n = SIZE;
    let step = 1.0 / (n - 1) as f32;
    let mut rgba = Vec::with_capacity(n * n * n * 4);
    for b in 0..n {
        for g in 0..n {
            for r in 0..n {
                let out = apply(
                    grade,
                    cube,
                    [r as f32 * step, g as f32 * step, b as f32 * step],
                );
                rgba.extend(out.map(|v| (v * 255.0).round() as u8));
                rgba.push(255);
            }
        }
    }
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    rgba.hash(&mut hasher);
    Some(Lut {
        size: n,
        rgba,
        key: hasher.finish(),
    })
}

impl Lut {
    /// The table at `rgb` (0 to 255), trilinear, as the GPU samples a 3D texture at
    /// `rgb * (n - 1) / n + 0.5 / n` with linear filtering.
    pub fn sample(&self, rgb: [f32; 3]) -> [f32; 3] {
        let n = self.size;
        let mut base = [0usize; 3];
        let mut frac = [0f32; 3];
        for c in 0..3 {
            let t = (rgb[c] / 255.0).clamp(0.0, 1.0) * (n - 1) as f32;
            base[c] = (t.floor() as usize).min(n - 2);
            frac[c] = t - base[c] as f32;
        }
        trilinear(n, base, frac, |i| {
            let p = &self.rgba[i * 4..i * 4 + 3];
            [p[0] as f32, p[1] as f32, p[2] as f32]
        })
    }

    /// A BGRA pixel through the table.
    pub fn apply_bgra(&self, px: [u8; 4]) -> [u8; 4] {
        let [r, g, b] = self.sample([px[2] as f32, px[1] as f32, px[0] as f32]);
        let round = |v: f32| v.round().clamp(0.0, 255.0) as u8;
        [round(b), round(g), round(r), px[3]]
    }
}

/// A LUT file name kept to letters, digits, spaces, `-`, `_` and `.`, ending in `.cube`.
fn clean_name(name: &str) -> Result<String, String> {
    let stem = name
        .strip_suffix(".cube")
        .or_else(|| name.strip_suffix(".CUBE"));
    let stem = stem.ok_or("A LUT is a .cube file")?;
    let stem: String = stem
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
        .collect();
    let stem = stem.trim().trim_matches('.');
    if stem.is_empty() {
        return Err("The LUT needs a name".into());
    }
    Ok(format!("{stem}.cube"))
}

/// Where the project's LUT called `name` is, if the name is a plain file name.
pub fn path_of(root: &Path, name: &str) -> Result<PathBuf, String> {
    if clean_name(name)? != name {
        return Err(format!("Not a LUT name: {name}"));
    }
    Ok(root.join(FOLDER).join(name))
}

/// Reads the project's LUT `name`.
pub fn load(root: &Path, name: &str) -> Result<Cube, String> {
    let path = path_of(root, name)?;
    read_cube(&path)
}

fn read_cube(path: &Path) -> Result<Cube, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() || meta.len() > MAX_CUBE_BYTES {
        return Err(format!("{}: not a LUT file, or over 24 MB", path.display()));
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_cube(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Copies the `.cube` file at `source` into the project's LUTs, checking it first. Answers
/// its name there (an existing LUT of that name is replaced).
pub fn import(root: &Path, source: &Path) -> Result<String, String> {
    let file_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("The LUT has no file name")?;
    let name = clean_name(file_name)?;
    read_cube(source)?;
    let folder = root.join(FOLDER);
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let to = folder.join(&name);
    if std::fs::canonicalize(source).ok() != std::fs::canonicalize(&to).ok() {
        std::fs::copy(source, &to).map_err(|e| format!("{}: {e}", to.display()))?;
    }
    Ok(name)
}

/// The project's LUTs, by name.
pub fn list(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root.join(FOLDER))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| clean_name(name).as_deref() == Ok(name.as_str()))
        .collect();
    names.sort();
    names
}

/// A grade in the project at `root` as one table: `None` when it changes nothing.
/// A LUT that is missing or unreadable is left out (the rest of the grade still applies).
pub fn project_table(root: &Path, grade: &Grade) -> Option<Lut> {
    let cube = (!grade.lut.is_empty() && grade.lut_amount > 0.0)
        .then(|| load(root, &grade.lut))
        .and_then(|loaded| {
            loaded
                .map_err(|e| eprintln!("[grade] LUT left out: {e}"))
                .ok()
        });
    let mut without_lut = grade.clone();
    if cube.is_none() {
        without_lut.lut.clear();
    }
    bake(&without_lut, cube.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity_cube(n: usize) -> String {
        let mut text = format!("TITLE \"identity\"\n# a comment\nLUT_3D_SIZE {n}\n");
        let step = 1.0 / (n - 1) as f32;
        for b in 0..n {
            for g in 0..n {
                for r in 0..n {
                    text.push_str(&format!(
                        "{:.6} {:.6} {:.6}\n",
                        r as f32 * step,
                        g as f32 * step,
                        b as f32 * step
                    ));
                }
            }
        }
        text
    }

    /// A LUT that swaps red and blue.
    fn swap_cube() -> String {
        let mut text = String::from("LUT_3D_SIZE 2\n");
        for b in 0..2 {
            for g in 0..2 {
                for r in 0..2 {
                    text.push_str(&format!("{b} {g} {r}\n"));
                }
            }
        }
        text
    }

    #[test]
    fn a_cube_file_parses_and_bad_ones_say_why() {
        let cube = parse_cube(&identity_cube(5)).unwrap();
        assert_eq!(cube.size, 5);
        assert_eq!(cube.table.len(), 125);
        assert!(parse_cube("LUT_1D_SIZE 4\n0 0 0\n")
            .unwrap_err()
            .contains("1D"));
        assert!(parse_cube("LUT_3D_SIZE 2\n0 0 0\n")
            .unwrap_err()
            .contains("needs 8"));
        assert!(parse_cube("0 0 0\n").unwrap_err().contains("LUT_3D_SIZE"));
        assert!(parse_cube("LUT_3D_SIZE 2\n0 0\n").is_err());
    }

    #[test]
    fn a_neutral_grade_bakes_nothing_and_an_identity_lut_changes_nothing() {
        assert!(bake(&Grade::default(), None).is_none());
        let cube = parse_cube(&identity_cube(17)).unwrap();
        let lut = bake(&Grade::default(), Some(&cube)).unwrap();
        for px in [
            [0u8, 0, 0, 255],
            [10, 128, 250, 255],
            [255, 255, 255, 255],
            [33, 77, 199, 9],
        ] {
            let out = lut.apply_bgra(px);
            for c in 0..4 {
                assert!(
                    (out[c] as i32 - px[c] as i32).abs() <= 1,
                    "{px:?} -> {out:?}"
                );
            }
        }
    }

    #[test]
    fn each_control_moves_colour_the_way_it_says() {
        let grey = [0.5f32; 3];
        let brighter = apply(
            &Grade {
                exposure: 1.0,
                ..Grade::default()
            },
            None,
            grey,
        );
        assert!(brighter[1] > 0.6);
        let warmer = apply(
            &Grade {
                warmth: 1.0,
                ..Grade::default()
            },
            None,
            grey,
        );
        assert!(warmer[0] > grey[0] && warmer[2] < grey[2]);
        let flat = apply(
            &Grade {
                contrast: -1.0,
                ..Grade::default()
            },
            None,
            [0.1, 0.9, 0.3],
        );
        assert!(flat.iter().all(|v| (v - 0.5).abs() < 1e-4));
        let grey_out = apply(
            &Grade {
                saturation: -1.0,
                ..Grade::default()
            },
            None,
            [0.9, 0.1, 0.1],
        );
        assert!((grey_out[0] - grey_out[1]).abs() < 1e-4);
        let swap = parse_cube(&swap_cube()).unwrap();
        let half = Grade {
            lut: "swap.cube".into(),
            lut_amount: 0.5,
            ..Grade::default()
        };
        let mixed = apply(&half, Some(&swap), [1.0, 0.0, 0.0]);
        assert!((mixed[0] - 0.5).abs() < 1e-4 && (mixed[2] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn a_lut_is_imported_into_the_project_and_listed() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("Warm film!.cube");
        std::fs::write(&source, swap_cube()).unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir_all(&root).unwrap();
        let name = import(&root, &source).unwrap();
        assert_eq!(name, "Warm film.cube");
        assert_eq!(clean_name("a?b:c.cube").unwrap(), "abc.cube");
        assert_eq!(list(&root), vec!["Warm film.cube".to_string()]);
        let grade = Grade {
            lut: name,
            ..Grade::default()
        };
        let table = project_table(&root, &grade).unwrap();
        assert_eq!(table.apply_bgra([0, 0, 255, 255]), [255, 0, 0, 255]);
        let bad = dir.path().join("bad.cube");
        std::fs::write(&bad, "LUT_3D_SIZE 3\n").unwrap();
        assert!(import(&root, &bad).is_err());
        assert!(path_of(&root, "../x.cube").is_err());
        // A missing LUT leaves the rest of the grade.
        let missing = Grade {
            lut: "gone.cube".into(),
            exposure: 0.5,
            ..Grade::default()
        };
        assert!(project_table(&root, &missing).is_some());
    }
}
