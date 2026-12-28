//! Channels (STU-9): thin calls over [`crate::channels`].
use super::AppState;
use crate::channels::{self, Channel};
use std::path::{Path, PathBuf};

fn config() -> PathBuf {
    crate::transcript::settings::config_dir()
}

pub fn channels_list_impl() -> Vec<Channel> {
    channels::list(&config())
}

pub fn channel_save_impl(channel: Channel) -> Result<Vec<Channel>, String> {
    channels::save(&config(), channel)
}

/// The user's answer to a name waiting on channel `id`'s names list.
pub fn channel_name_answer_impl(id: &str, name: &str, yes: bool) -> Result<Vec<Channel>, String> {
    crate::names::answer(&config(), id, name, yes)
}

pub fn channel_remove_impl(id: &str) -> Result<Vec<Channel>, String> {
    channels::remove(&config(), id)
}

/// Puts the project in `path` in channel `channel` (`None`: in none). The open project is
/// changed through its reader, so its next save keeps the channel.
pub fn project_channel_set_impl(
    state: &AppState,
    path: &str,
    channel: Option<String>,
) -> Result<(), String> {
    let channel = channel.filter(|id| !id.is_empty());
    if let Some(id) = &channel {
        if channels::get(&config(), id).is_none() {
            return Err("That channel is not there any more".into());
        }
    }
    let wanted = dunce::canonicalize(path).map_err(|_| "That video's folder is not there")?;
    let mut opened = state.opened_project.lock();
    if let Some(reader) = opened.as_mut().filter(|r| r.root() == wanted) {
        return reader.set_channel(channel);
    }
    channels::set_project(Path::new(&wanted), channel.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_project_keeps_the_channel_it_is_put_in() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new();
        let home = dir.path().to_string_lossy().into_owned();
        let made =
            super::super::create_project_impl(&state, "Myth", Some(&home), None, None).unwrap();
        let path = made.project_path.unwrap();
        // Ids are checked against the user's own channels, which a test can't write: set the
        // reader's file straight.
        state
            .opened_project
            .lock()
            .as_mut()
            .unwrap()
            .set_channel(Some("the-aero".into()))
            .unwrap();
        assert_eq!(
            channels::of_project(Path::new(&path)).as_deref(),
            Some("the-aero")
        );
        let renamed = {
            let mut opened = state.opened_project.lock();
            opened.as_mut().unwrap().rename_project("Myth two").unwrap()
        };
        assert_eq!(renamed.name, "Myth two");
        assert_eq!(
            channels::of_project(Path::new(&path)).as_deref(),
            Some("the-aero")
        );
        project_channel_set_impl(&state, &path, None).unwrap();
        assert_eq!(channels::of_project(Path::new(&path)), None);
    }
}
