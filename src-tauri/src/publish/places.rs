//! The places a video goes (STU-10): YouTube, TikTok and Instagram, all through Zernio. One
//! export goes to the places that are ticked, each its own post with its own caption; what
//! each app refuses or handles differently is checked here before anything is sent.
use super::{Package, Release};
use serde::{Deserialize, Serialize};

/// Where a post goes.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Serialize,
    Deserialize,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    #[default]
    Youtube,
    Tiktok,
    Instagram,
}

impl Place {
    pub const ALL: [Place; 3] = [Place::Youtube, Place::Tiktok, Place::Instagram];

    /// The app's own name, as the page says it.
    pub fn name(self) -> &'static str {
        match self {
            Place::Youtube => "YouTube",
            Place::Tiktok => "TikTok",
            Place::Instagram => "Instagram",
        }
    }

    /// Zernio's name for it.
    pub fn platform(self) -> &'static str {
        match self {
            Place::Youtube => "youtube",
            Place::Tiktok => "tiktok",
            Place::Instagram => "instagram",
        }
    }

    pub fn from_platform(platform: &str) -> Option<Place> {
        Place::ALL.into_iter().find(|p| p.platform() == platform)
    }
}

/// TikTok's and Instagram's limit for a video's caption.
pub const MAX_CAPTION: usize = 2200;
/// Instagram counts at most five hashtags in a post (since December 2025).
pub const MAX_INSTAGRAM_HASHTAGS: usize = 5;
/// The hashtags a caption made from the tags starts with.
const DEFAULT_HASHTAGS: usize = 5;

/// What is known of the file before it goes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Facts {
    pub duration_us: Option<u64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

impl Facts {
    fn wide(&self) -> bool {
        matches!((self.width, self.height), (Some(w), Some(h)) if w > h)
    }
}

/// One place's check: `problems` stop the post, `notes` are said and let it go.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub place: Place,
    /// The caption this place gets (empty for YouTube, which takes the title and description).
    pub caption: String,
    /// The caption was made from the title and tags, not written for this place.
    pub caption_made: bool,
    pub problems: Vec<String>,
    pub notes: Vec<String>,
}

/// `tag` as a hashtag: letters, digits and `_` only, since TikTok and Instagram end a hashtag
/// at a space or a mark ("GTA 6's map" is `#GTA6smap`, "#gaming" is not `##gaming`). None when
/// nothing is left or only digits are (`#2026` is not a hashtag on Instagram).
pub fn hashtag(tag: &str) -> Option<String> {
    let word: String = tag
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    let has_letter = word.chars().any(|c| c.is_alphabetic() || c == '_');
    has_letter.then(|| format!("#{word}"))
}

/// A caption from the title and the first tags as hashtags, each said once whatever its
/// case ("GTA 6" and "gta6" are the same hashtag).
pub fn default_caption(package: &Package) -> String {
    let mut seen = std::collections::HashSet::new();
    let tags: Vec<String> = package
        .tags
        .iter()
        .filter_map(|t| hashtag(t))
        .filter(|t| seen.insert(t.to_lowercase()))
        .take(DEFAULT_HASHTAGS)
        .collect();
    let title = package.title.trim();
    match (title.is_empty(), tags.is_empty()) {
        (_, true) => title.to_string(),
        (true, false) => tags.join(" "),
        (false, false) => format!("{title}\n\n{}", tags.join(" ")),
    }
}

/// The caption `place` gets: its own when one was written, else one from the title and tags.
pub fn caption(package: &Package, place: Place) -> (String, bool) {
    match package.captions.get(&place).map(|c| c.trim()) {
        Some(own) if !own.is_empty() => (own.to_string(), false),
        _ => (default_caption(package), true),
    }
}

fn hashtags(text: &str) -> usize {
    text.split_whitespace()
        .filter(|w| w.len() > 1 && w.starts_with('#'))
        .count()
}

fn seconds(us: u64) -> String {
    let s = us / 1_000_000;
    if s >= 60 {
        format!("{}:{:02}", s / 60, s % 60)
    } else {
        format!("{s} s")
    }
}

/// What `place` would refuse or do differently with this video, before anything is sent.
pub fn check(place: Place, package: &Package, facts: Facts, release: &Release) -> Check {
    let mut out = Check {
        place,
        ..Default::default()
    };
    let length = facts.duration_us;
    match place {
        Place::Youtube => {
            if let Some(problem) = super::package_problem(package) {
                out.problems.push(problem);
            }
            if let (Some(us), false) = (length, facts.wide()) {
                if facts.height.is_some() && us > 180_000_000 {
                    out.notes.push(format!(
                        "It is {}: YouTube shows an upright video over 3:00 as a normal video, not a Short",
                        seconds(us)
                    ));
                }
            }
        }
        Place::Tiktok | Place::Instagram => {
            let (caption, made) = caption(package, place);
            if caption.is_empty() {
                out.problems
                    .push("Give it a caption, or a title to make one from".into());
            }
            if caption.chars().count() > MAX_CAPTION {
                out.problems.push(format!(
                    "Keep the caption to {MAX_CAPTION} characters (it has {})",
                    caption.chars().count()
                ));
            }
            if facts.wide() {
                out.notes.push(format!(
                    "This file is wide; {} shows upright video full screen. Export the 9:16 version for it",
                    place.name()
                ));
            }
            if let Some(us) = length {
                if us < 3_000_000 {
                    out.problems.push(format!(
                        "{} takes videos of 3 seconds or more",
                        place.name()
                    ));
                }
            }
            if place == Place::Tiktok {
                if length.is_some_and(|us| us > 600_000_000) {
                    out.problems
                        .push("TikTok takes videos up to 10 minutes through Zernio".into());
                }
                if matches!(release, Release::Private) {
                    out.notes.push(
                        "TikTok business accounts can't post privately: it goes to your TikTok \
                         inbox as a draft, and you post it from the TikTok app"
                            .into(),
                    );
                }
            } else {
                if length.is_some_and(|us| us > 900_000_000) {
                    out.problems
                        .push("Instagram takes Reels up to 15 minutes".into());
                } else if let Some(us) = length.filter(|us| *us > 90_000_000) {
                    out.notes.push(format!(
                        "It is {}: Meta's guide for posting Reels says 3 to 90 seconds, so a longer one may fail",
                        seconds(us)
                    ));
                }
                let tags = hashtags(&caption);
                if tags > MAX_INSTAGRAM_HASHTAGS {
                    out.problems.push(format!(
                        "Instagram takes at most {MAX_INSTAGRAM_HASHTAGS} hashtags; this caption has {tags}"
                    ));
                }
                if matches!(release, Release::Private) {
                    out.problems.push(
                        "Instagram has no private posts: schedule it, or keep it as a draft in Zernio"
                            .into(),
                    );
                }
            }
            out.caption = caption;
            out.caption_made = made;
        }
    }
    out
}

/// The `platforms` entry of a Zernio post for `place`.
pub fn target(
    place: Place,
    package: &Package,
    account: &str,
    category: &str,
    release: &Release,
) -> serde_json::Value {
    use serde_json::json;
    match place {
        Place::Youtube => {
            let visibility = match release {
                Release::Scheduled { .. } => "public",
                _ => "private",
            };
            json!({
                "platform": "youtube",
                "accountId": account,
                "platformSpecificData": {
                    "title": package.title.trim(),
                    "visibility": visibility,
                    "categoryId": package.category_id.as_deref().unwrap_or(category),
                    // Sent every time: YouTube may block views when it is unset.
                    "madeForKids": false,
                    "containsSyntheticMedia": package.ai_disclosure,
                }
            })
        }
        Place::Tiktok => {
            let mut data = json!({
                // The user saw the video and pressed the button: TikTok asks both.
                "contentPreviewConfirmed": true,
                "expressConsentGiven": true,
                "allowComment": true,
                "allowDuet": true,
                "allowStitch": true,
                "videoMadeWithAi": package.ai_disclosure,
            });
            // No private posts on business accounts: "private" lands in the TikTok inbox.
            if matches!(release, Release::Private) {
                data["draft"] = json!(true);
            } else {
                data["privacyLevel"] = json!("PUBLIC_TO_EVERYONE");
            }
            json!({
                "platform": "tiktok",
                "accountId": account,
                "customContent": caption(package, place).0,
                "platformSpecificData": data,
            })
        }
        Place::Instagram => json!({
            "platform": "instagram",
            "accountId": account,
            "customContent": caption(package, place).0,
            "platformSpecificData": { "shareToFeed": true },
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package() -> Package {
        Package {
            title: "GTA 6 map size, finally".into(),
            description: "What the trailer shows.".into(),
            tags: vec!["GTA 6".into(), "gta6".into(), "Rockstar".into()],
            ..Default::default()
        }
    }

    fn short(seconds: u64) -> Facts {
        Facts {
            duration_us: Some(seconds * 1_000_000),
            width: Some(1080),
            height: Some(1920),
        }
    }

    #[test]
    fn a_caption_is_made_from_the_title_and_tags_until_one_is_written() {
        let mut p = package();
        let (made, is_made) = caption(&p, Place::Tiktok);
        assert!(is_made);
        assert_eq!(made, "GTA 6 map size, finally\n\n#GTA6 #Rockstar");
        p.captions.insert(Place::Instagram, "  Mine  ".into());
        assert_eq!(caption(&p, Place::Instagram), ("Mine".into(), false));
        assert!(caption(&p, Place::Tiktok).1);
    }

    #[test]
    fn made_hashtags_are_clean_and_said_once() {
        let p = Package {
            title: "Map".into(),
            tags: vec![
                "#gaming".into(),
                "GTA 6's map".into(),
                "Gaming".into(),
                "2026".into(),
                "?!".into(),
                "Ελλάδα".into(),
                "speed_run".into(),
                "one".into(),
                "two".into(),
            ],
            ..Default::default()
        };
        assert_eq!(
            default_caption(&p),
            "Map\n\n#gaming #GTA6smap #Ελλάδα #speed_run #one"
        );
    }

    #[test]
    fn each_place_says_what_it_refuses() {
        let p = package();
        let ok = check(Place::Tiktok, &p, short(40), &Release::Draft);
        assert!(ok.problems.is_empty() && ok.notes.is_empty(), "{ok:?}");
        let long = check(Place::Tiktok, &p, short(11 * 60), &Release::Draft);
        assert!(long.problems[0].contains("10 minutes"));
        let private = check(Place::Tiktok, &p, short(40), &Release::Private);
        assert!(private.notes[0].contains("inbox"));
        let ig = check(Place::Instagram, &p, short(40), &Release::Private);
        assert!(ig.problems[0].contains("no private posts"));
        let ig = check(Place::Instagram, &p, short(120), &Release::Draft);
        assert!(ig.problems.is_empty() && ig.notes[0].contains("90 seconds"));
        let mut tagged = package();
        tagged
            .captions
            .insert(Place::Instagram, "#a #b #c #d #e #f".into());
        let ig = check(Place::Instagram, &tagged, short(20), &Release::Draft);
        assert!(ig.problems[0].contains("5 hashtags"));
        let wide = Facts {
            width: Some(1920),
            height: Some(1080),
            ..short(20)
        };
        assert!(check(Place::Tiktok, &p, wide, &Release::Draft).notes[0].contains("9:16"));
        let yt = check(Place::Youtube, &p, short(200), &Release::Private);
        assert!(yt.notes[0].contains("not a Short"));
        assert!(check(
            Place::Youtube,
            &Package::default(),
            short(20),
            &Release::Private
        )
        .problems[0]
            .contains("title"));
    }

    #[test]
    fn tiktok_private_goes_to_the_inbox_and_each_place_gets_its_caption() {
        let mut p = package();
        p.ai_disclosure = true;
        p.captions.insert(Place::Tiktok, "Map leak? #gta6".into());
        let t = target(Place::Tiktok, &p, "tt1", "28", &Release::Private);
        assert_eq!(t["platformSpecificData"]["draft"], true);
        assert_eq!(t["platformSpecificData"]["videoMadeWithAi"], true);
        assert_eq!(t["customContent"], "Map leak? #gta6");
        let at = chrono::Utc::now();
        let t = target(Place::Tiktok, &p, "tt1", "28", &Release::Scheduled { at });
        assert_eq!(
            t["platformSpecificData"]["privacyLevel"],
            "PUBLIC_TO_EVERYONE"
        );
        assert!(t["platformSpecificData"].get("draft").is_none());
        let i = target(Place::Instagram, &p, "ig1", "28", &Release::Draft);
        assert_eq!(i["platform"], "instagram");
        assert!(i["customContent"]
            .as_str()
            .unwrap()
            .starts_with("GTA 6 map size"));
    }
}
