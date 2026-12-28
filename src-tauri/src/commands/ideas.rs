//! The Ideas page (TRK-5): the channels a niche follows, read with no project open. Refresh runs
//! as a background task with Stop; "Make it" makes the idea's project with its record list.
use super::AppState;
use crate::project::OpenedProject;
use crate::tracking::page::{self, IdeasPage, ProjectIdea};

/// The page of `profile`, or of the first one.
pub fn ideas_page_impl(profile: Option<&str>) -> Result<IdeasPage, String> {
    page::build(&crate::video_research::root(), profile, chrono::Utc::now())
}

/// Reads every channel of the profile again, as a task in the background list; says what it read.
pub fn ideas_refresh_impl(profile: &str) -> Result<String, String> {
    let root = crate::video_research::root();
    let title = crate::tracking::load(&root, profile)?.title;
    let job = crate::jobs::start(crate::jobs::Task::new(
        format!("research {profile}"),
        format!("Reading the channels of {title}"),
        "For the Ideas page: their latest videos and views. Stopping keeps the last refresh.",
    ));
    let args = crate::mcp::tracking::TrackArgs {
        profile: Some(profile.into()),
        ..Default::default()
    };
    let result = crate::tracking::source::Web::new().and_then(|web| {
        let source = crate::tracking::source::Keyless::new(web);
        crate::mcp::tracking::refresh(
            &root,
            &source,
            &args,
            chrono::Utc::now(),
            &|fraction, detail| job.progress(fraction as f32, Some(detail)),
            job.cancel_flag(),
        )
    });
    job.end(&result);
    result
}

/// Adds a starter niche (TRK-7) and answers with its page.
pub fn ideas_add_niche_impl(slug: &str) -> Result<IdeasPage, String> {
    let root = crate::video_research::root();
    let niche = crate::tracking::add_starter(&root, slug)?;
    page::build(&root, Some(&niche.slug), chrono::Utc::now())
}

/// `idea`, `making`, `made` or `dropped`.
pub fn idea_status_impl(profile: &str, title: &str, status: &str) -> Result<IdeasPage, String> {
    let root = crate::video_research::root();
    page::set_status(&root, profile, title, status)?;
    page::build(&root, Some(profile), chrono::Utc::now())
}

/// Makes the idea's project in the projects folder, with its record list, and opens it. An idea
/// made before opens its own project again.
pub fn idea_make_impl(
    state: &AppState,
    profile: &str,
    title: &str,
) -> Result<OpenedProject, String> {
    let root = crate::video_research::root();
    if let Some(made) = page::made_project(&root, profile, title) {
        return super::open_project_impl(state, made.to_string_lossy().into_owned());
    }
    let niche = crate::tracking::load(&root, profile)?;
    if let Some(genre) = niche.faceless {
        return make_faceless(state, &root, &niche.slug, title, genre);
    }
    // The video belongs to the channel whose ideas these are (STU-9).
    let channel =
        crate::channels::with_profile(&crate::transcript::settings::config_dir(), profile);
    let folder = crate::project::folder::create_project_folder_in(
        &super::default_projects_dir(),
        title,
        None,
        channel.as_ref().map(|c| c.id.as_str()),
    )?;
    let made = page::made_into(&root, profile, title, &folder)
        .and_then(|_| super::open_project_impl(state, folder.to_string_lossy().into_owned()));
    made.inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&folder);
    })
}

/// A faceless niche's idea (TRK-7) becomes a faceless production of the niche's genre: the
/// idea's title is its topic and its sources are its links.
fn make_faceless(
    state: &AppState,
    root: &std::path::Path,
    profile: &str,
    title: &str,
    genre: crate::faceless::genre::Genre,
) -> Result<OpenedProject, String> {
    use crate::faceless::Format;
    let niche = crate::tracking::load(root, profile)?;
    let idea = niche
        .ideas
        .iter()
        .find(|i| i.title == title)
        .ok_or_else(|| format!("No idea \"{title}\""))?;
    let format = match idea.length {
        crate::tracking::Length::Long => Format::Long,
        crate::tracking::Length::Short => Format::Short,
    };
    let links = idea
        .sources
        .iter()
        .map(|id| format!("https://www.youtube.com/watch?v={id}"))
        .collect();
    // A stickman niche takes the stickman preset's look and method; the rest the explainer's.
    let stickman = genre.shot_makers.iter().any(|m| m == "stickman");
    let preset = crate::preset::store::resolve(match (format, stickman) {
        (Format::Long, false) => crate::preset::FACELESS_LONG,
        (Format::Short, false) => crate::preset::FACELESS_SHORT,
        (Format::Long, true) => crate::preset::STICKMAN_LONG,
        (Format::Short, true) => crate::preset::STICKMAN_SHORT,
    });
    let made = super::faceless::faceless_create_in(
        state,
        title.into(),
        format,
        links,
        preset,
        Some(genre),
    )?;
    let folder = made
        .opened
        .project_path
        .clone()
        .ok_or("The production has no folder")?;
    // Its channel too, as a recorded idea's (STU-9); the faceless preset stays.
    let channel =
        crate::channels::with_profile(&crate::transcript::settings::config_dir(), profile);
    if let Some(channel) = channel {
        if let Some(reader) = state.opened_project.lock().as_mut() {
            reader.set_channel(Some(channel.id))?;
        }
    }
    page::made_into(root, profile, title, std::path::Path::new(&folder))?;
    Ok(made.opened)
}

/// The idea a project was made from: what to record for it.
pub fn project_idea_impl(path: &str) -> Option<ProjectIdea> {
    page::project_idea(std::path::Path::new(path))
}

/// Ticks a thing to record off (or back on) in the project's record list (STU-6).
pub fn project_idea_tick_impl(path: &str, index: usize, done: bool) -> Result<ProjectIdea, String> {
    page::tick(std::path::Path::new(path), index, done)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A faceless niche's idea becomes a production with its record list. Writes to the projects
    /// folder, so run it with a throwaway home: `HOME=$(mktemp -d)
    /// AEROEDITS_RESEARCH_DIR=$(mktemp -d) cargo test --lib a_faceless_idea -- --ignored`.
    #[test]
    #[ignore]
    fn a_faceless_idea_makes_a_production() {
        let root = crate::video_research::root();
        let mut niche = crate::tracking::add_starter(&root, "Stickman stories").unwrap();
        niche.ideas.push(crate::tracking::Idea {
            title: "I Survived 100 Days in a Frozen City".into(),
            sources: vec!["x3BRi6kDwYw".into()],
            record: "Day 1: the cold comes\nDay 50: the bunker".into(),
            length: crate::tracking::Length::Short,
            status: "idea".into(),
            ..Default::default()
        });
        crate::tracking::save(&root, &niche).unwrap();
        // A channel whose ideas come from this niche: the production is put in it.
        let config = crate::transcript::settings::config_dir();
        let channels = crate::channels::save(
            &config,
            crate::channels::Channel {
                id: String::new(),
                name: "Stick tales".into(),
                topic: String::new(),
                language: Default::default(),
                colour: String::new(),
                preset: crate::preset::STICKMAN_SHORT.into(),
                style: String::new(),
                profile: Some("stickman".into()),
                accounts: Default::default(),
                names: Vec::new(),
                names_waiting: Vec::new(),
                names_refused: Vec::new(),
            },
        )
        .unwrap();
        let channel = channels.iter().find(|c| c.name == "Stick tales").unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        let title = "I Survived 100 Days in a Frozen City";
        let opened = idea_make_impl(&host.state, "stickman", title).unwrap();
        let folder = std::path::PathBuf::from(opened.project_path.unwrap());
        let production = crate::faceless::load(&folder).expect("a faceless production");
        assert_eq!(production.genre.shot_makers, ["stickman"]);
        assert_eq!(production.format, crate::faceless::Format::Short);
        // The stickman preset's look and method, 9:16.
        let opened_now = host.state.opened_project.lock();
        let document = opened_now.as_ref().unwrap().document();
        assert_eq!(document.preset, crate::preset::STICKMAN_SHORT);
        assert_eq!(document.layout.aspect_ratio, "9:16");
        drop(opened_now);
        assert_eq!(
            production.links,
            ["https://www.youtube.com/watch?v=x3BRi6kDwYw"]
        );
        assert_eq!(page::project_idea(&folder).unwrap().record.len(), 2);
        assert_eq!(
            crate::channels::of_project(&folder).as_deref(),
            Some(channel.id.as_str())
        );
        let again = idea_make_impl(&host.state, "stickman", title).unwrap();
        assert_eq!(
            again.project_path.as_deref(),
            Some(folder.to_str().unwrap())
        );
    }
}
