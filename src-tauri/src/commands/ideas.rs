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

/// The idea a project was made from: what to record for it.
pub fn project_idea_impl(path: &str) -> Option<ProjectIdea> {
    page::project_idea(std::path::Path::new(path))
}

/// Ticks a thing to record off (or back on) in the project's record list (STU-6).
pub fn project_idea_tick_impl(path: &str, index: usize, done: bool) -> Result<ProjectIdea, String> {
    page::tick(std::path::Path::new(path), index, done)
}
