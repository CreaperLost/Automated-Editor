//! The graphics look: how a style takes its parts (`crate::style::parts`). The type and surface
//! part and the motion pack give every token; five global controls scale them (size,
//! roundness, speed, energy, density) and tokens set by hand win. It is part of every render's
//! hash, so a change restyles every graphic that uses it.
//!
//! At render time it becomes the parts' contract on the composition element (`--color-*`,
//! `--type-*`, `--surface-*`, `--ground`, `--motion-*`), in a style that comes after the
//! composition's own, so it wins. A graphic may override tokens of its own.
use crate::style::parts::{ColorSet, Kit};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The style block's id in a staged composition.
pub const STYLE_ID: &str = "aeroedits-look";

/// The ranges of the global controls (1 leaves the preset as it is).
pub const SIZE_RANGE: (f32, f32) = (0.75, 1.35);
pub const ROUNDNESS_RANGE: (f32, f32) = (0.0, 2.5);
pub const SPEED_RANGE: (f32, f32) = (0.5, 2.0);
pub const ENERGY_RANGE: (f32, f32) = (0.0, 2.0);
pub const DENSITY_RANGE: (f32, f32) = (0.7, 1.4);
const MAX_TOKEN_CHARS: usize = 160;

fn one() -> f32 {
    1.0
}

/// How a style takes its parts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    /// Type sizes, as a multiple of the type part's.
    #[serde(default = "one")]
    pub size: f32,
    /// Corner radii, as a multiple of the type part's (0 is square).
    #[serde(default = "one")]
    pub roundness: f32,
    /// How fast things move: 2 plays every entrance in half the time.
    #[serde(default = "one")]
    pub speed: f32,
    /// How far things travel as they come in (0 only fades them). It scales the motion a
    /// graphic already has and adds none.
    #[serde(default = "one")]
    pub energy: f32,
    /// Padding, gaps and margins, as a multiple of the type part's.
    #[serde(default = "one")]
    pub density: f32,
    /// Tokens set by hand, by name (`radius`, `ease`...), over the rest.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tokens: BTreeMap<String, String>,
}

/// On a 9:16 canvas graphics take the look tuned for a phone: these multiply its controls (1
/// keeps it as it is), so a change to the look reaches the shorts too.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShortsLook {
    /// Bigger type reads on a phone.
    #[serde(default = "shorts_size")]
    pub size: f32,
    /// A little more travel as things come in.
    #[serde(default = "shorts_energy")]
    pub energy: f32,
    /// A little quicker.
    #[serde(default = "shorts_speed")]
    pub speed: f32,
}

/// The range of each of a short's multiples.
pub const SHORTS_RANGE: (f32, f32) = (0.5, 2.0);

fn shorts_size() -> f32 {
    1.15
}
fn shorts_energy() -> f32 {
    1.25
}
fn shorts_speed() -> f32 {
    1.1
}

impl Default for ShortsLook {
    fn default() -> Self {
        Self {
            size: shorts_size(),
            energy: shorts_energy(),
            speed: shorts_speed(),
        }
    }
}

impl Default for Look {
    fn default() -> Self {
        Self {
            size: 1.0,
            roundness: 1.0,
            speed: 1.0,
            energy: 1.0,
            density: 1.0,
            tokens: BTreeMap::new(),
        }
    }
}

impl Look {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn validate(&self) -> Result<(), String> {
        for (name, value, (lo, hi)) in [
            ("size", self.size, SIZE_RANGE),
            ("roundness", self.roundness, ROUNDNESS_RANGE),
            ("speed", self.speed, SPEED_RANGE),
            ("energy", self.energy, ENERGY_RANGE),
            ("density", self.density, DENSITY_RANGE),
        ] {
            if !(lo..=hi).contains(&value) {
                return Err(format!("The look's {name} must be {lo} to {hi}"));
            }
        }
        check_tokens(&self.tokens)
    }

    /// This look with a 9:16 canvas's multiples applied, kept within the controls' ranges.
    pub fn scaled(&self, by: &ShortsLook) -> Look {
        let scaled = |v: f32, by: f32, (lo, hi): (f32, f32)| (v * by).clamp(lo, hi);
        Look {
            size: scaled(self.size, by.size, SIZE_RANGE),
            energy: scaled(self.energy, by.energy, ENERGY_RANGE),
            speed: scaled(self.speed, by.speed, SPEED_RANGE),
            ..self.clone()
        }
    }

    /// Every token's value: the parts', scaled by the global controls, then the tokens set
    /// by hand.
    pub fn values(&self, kit: &Kit) -> BTreeMap<&'static str, String> {
        let t = &kit.type_;
        let m = &kit.motion;
        let vmin = |v: f32| format!("{}vmin", round(v));
        let ms = |v: f32| format!("{}", (v / self.speed).round());
        let mut out: BTreeMap<&'static str, String> = BTreeMap::from([
            ("title", vmin(t.title * self.size)),
            ("heading", vmin(t.heading * self.size)),
            ("body", vmin(t.text * self.size)),
            ("label", vmin(t.label_size * self.size)),
            ("title-weight", t.title_weight.to_string()),
            ("title-tracking", format!("{}em", t.title_tracking)),
            ("label-tracking", format!("{}em", t.label_tracking)),
            ("label-case", t.label_case.clone()),
            ("leading", t.leading.to_string()),
            ("radius", vmin(t.radius * self.roundness)),
            ("radius-small", vmin(t.radius_small * self.roundness)),
            ("border", vmin(t.border)),
            ("pad", vmin(t.pad * self.density)),
            ("gap", vmin(t.gap * self.density)),
            ("margin", format!("{}vw", round(t.margin * self.density))),
            ("align", t.align.clone()),
            ("shadow-mix", format!("{}%", t.shadow)),
            ("duration", ms(m.duration)),
            ("stagger", ms(m.stagger)),
            ("out", ms(m.out)),
            ("ease", m.css_ease.clone()),
            ("gsap-ease", m.ease.clone()),
            ("distance", vmin(m.distance * self.energy)),
            ("entry", m.entry.clone()),
        ]);
        for (name, value) in &self.tokens {
            if let Some((&key, _)) = out.get_key_value(name.as_str()) {
                out.insert(key, value.clone());
            }
        }
        out
    }

    /// The style a render adds for this look on `kit` in colour set `set`, with a graphic's
    /// own `overrides` after it: the parts' contract.
    pub fn css(&self, kit: &Kit, set: ColorSet, overrides: &BTreeMap<String, String>) -> String {
        let mut values = self.values(kit);
        for (name, value) in overrides {
            if let Some((&key, _)) = values.get_key_value(name.as_str()) {
                values.insert(key, value.clone());
            }
            // A role of its own (`color-accent`), over the palette's.
            if let Some(key) = ROLE_TOKENS.iter().find(|t| **t == name) {
                values.insert(key, value.clone());
            }
        }
        let mut css = String::from("[data-composition-id] {\n");
        css.push_str(&crate::style::parts::contract(kit, set, &values));
        css.push_str("}\n");
        css
    }
}

/// The app look's accent, for a palette whose accent is not a colour.
pub const ACCENT: &str = "#0071E3";

fn round(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

/// Every token name a look has, for the editor and agents.
pub fn token_names() -> Vec<&'static str> {
    Look::default()
        .values(&Kit::of(&Default::default()))
        .into_keys()
        .collect()
}

/// A graphic's own colour roles, over its palette's: `color-` and the role (KIT-1's roles).
pub const ROLE_TOKENS: [&str; 10] = [
    "color-ground",
    "color-surface",
    "color-ink",
    "color-muted",
    "color-line",
    "color-accent",
    "color-accent-2",
    "color-on-accent",
    "color-good",
    "color-bad",
];

/// Tokens set by hand must be ones a look has, with plain CSS values; a role (`color-accent`)
/// takes a #RRGGBB colour.
pub fn check_tokens(tokens: &BTreeMap<String, String>) -> Result<(), String> {
    let names = token_names();
    for (name, value) in tokens {
        if ROLE_TOKENS.contains(&name.as_str()) {
            crate::project::layout::parse_hex_rgb(value)
                .map_err(|_| format!("The role {name} takes a #RRGGBB colour, not \"{value}\""))?;
            continue;
        }
        if !names.contains(&name.as_str()) {
            return Err(format!(
                "A look has no token \"{name}\" (it has: {}, and the roles {})",
                names.join(", "),
                ROLE_TOKENS.join(", ")
            ));
        }
        if value.trim().is_empty()
            || value.chars().count() > MAX_TOKEN_CHARS
            || value.contains([';', '{', '}', '<', '>', '"', '\\'])
        {
            return Err(format!("\"{value}\" is not a value for the look's {name}"));
        }
    }
    Ok(())
}

/// `html` with `css` as the last style in its head, so it wins over the composition's own (and
/// before the style's, which only adds font faces and `--brand-logo`).
pub fn inject_css(html: &str, css: &str) -> String {
    crate::style::brand::inject_style(html, STYLE_ID, css)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_graphic_takes_a_role_of_its_own_over_the_palettes() {
        let kit = Kit::of(&Default::default());
        let own = BTreeMap::from([("color-accent".to_string(), "#E11D48".to_string())]);
        let css = Look::default().css(&kit, ColorSet::Light, &own);
        assert!(css.contains("--color-accent: #E11D48;"), "{css}");
        assert!(css.contains("--color-ink: #1D1D1F;"), "{css}");
        // Checked as a colour, named in the error for anything else.
        assert!(check_tokens(&own).is_ok());
        let bad = BTreeMap::from([("color-accent".to_string(), "red".to_string())]);
        assert!(check_tokens(&bad).unwrap_err().contains("#RRGGBB"));
        let unknown = BTreeMap::from([("color-sky".to_string(), "#000000".to_string())]);
        assert!(check_tokens(&unknown).unwrap_err().contains("color-accent"));
    }

    #[test]
    fn a_tall_canvas_takes_the_look_tuned_and_follows_it() {
        let mut look = Look::default();
        let by = ShortsLook::default();
        let short = look.scaled(&by);
        assert_eq!(short.size, 1.15);
        assert_eq!(short.energy, 1.25);
        assert_eq!(short.speed, 1.1);
        assert_eq!(short.roundness, 1.0);
        look.size = 1.3;
        look.roundness = 2.0;
        assert_eq!(look.scaled(&by).size, SIZE_RANGE.1);
        assert_eq!(look.scaled(&by).roundness, 2.0);
        let same = ShortsLook {
            size: 1.0,
            energy: 1.0,
            speed: 1.0,
        };
        let kit = Kit::of(&Default::default());
        assert_eq!(look.scaled(&same).values(&kit), look.values(&kit));
    }

    #[test]
    fn the_controls_scale_the_parts_and_tokens_win() {
        let kit = Kit::of(&Default::default());
        let mut look = Look::default();
        assert_eq!(look.values(&kit)["radius"], "2.6vmin");
        assert_eq!(look.values(&kit)["duration"], "700");
        look.roundness = 2.0;
        look.speed = 2.0;
        look.energy = 0.0;
        let values = look.values(&kit);
        assert_eq!(values["radius"], "5.2vmin");
        assert_eq!(values["duration"], "350");
        assert_eq!(values["distance"], "0vmin");
        look.tokens.insert("radius".into(), "0".into());
        assert_eq!(look.values(&kit)["radius"], "0");
        assert!(look.validate().is_ok());
        // Other parts give other numbers.
        let snappy = Kit::of(&crate::style::parts::PartNames {
            type_: "bold".into(),
            motion: "snappy".into(),
            ..Default::default()
        });
        let values = Look::default().values(&snappy);
        assert_eq!(values["gsap-ease"], "back.out(1.6)");
        assert_eq!(values["align"], "left");
    }

    #[test]
    fn bad_looks_are_refused() {
        let bad = |change: fn(&mut Look)| {
            let mut look = Look::default();
            change(&mut look);
            look.validate().is_err()
        };
        assert!(bad(|l| l.speed = 3.0));
        assert!(bad(|l| {
            l.tokens.insert("colour".into(), "red".into());
        }));
        assert!(bad(|l| {
            l.tokens
                .insert("radius".into(), "1px; } body { display: none".into());
        }));
    }

    #[test]
    fn the_css_sets_every_token_on_the_composition_and_a_graphic_can_override() {
        let kit = Kit::of(&Default::default());
        let css = Look::default().css(
            &kit,
            ColorSet::Light,
            &BTreeMap::from([("radius".into(), "0".into())]),
        );
        assert!(css.starts_with("[data-composition-id] {"));
        assert!(
            css.contains("--surface-radius: 0;"),
            "the override reaches the contract"
        );
        assert!(css.contains("--color-accent: #0071E3;"));
        assert!(css.contains("--type-title: 8vmin;"));
        assert!(!css.contains("--look-"), "{css}");
        let html = inject_css("<html><head><style>a{}</style></head></html>", &css);
        assert!(html.find(STYLE_ID).unwrap() > html.find("a{}").unwrap());
    }
}
