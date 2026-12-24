//! What the app does in the background, in one list (UI-26): finding the person in the camera,
//! cleaning the voice, drawing graphics, transcribing, downloads. Each task says in plain words
//! what it does and why, how far it is, and can be stopped, some paused; one that failed or was
//! stopped stays, with a way to start it again, until the user puts it away. The window's list
//! and an agent's `status` read the same.
//!
//! The list is kept while the app runs. Work left behind (paused, or cut off by closing) starts
//! again by itself when something needs it after a restart, as it did before there was a list.
use parking_lot::Mutex;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// How a task stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    Running,
    Paused,
    /// Told to stop; it ends at its next step.
    Stopping,
    Failed,
    /// Stopped by the user.
    Stopped,
}

/// A task as the window and agents see it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobView {
    pub id: u64,
    /// What sort of task: `voice`, `matte`, `face`, `transcribe`, `download`, `graphics`,
    /// `colour`.
    pub kind: String,
    /// "Cleaning up your voice".
    pub title: String,
    /// Why it runs, in a sentence.
    pub why: String,
    pub state: State,
    /// 0 to 1, once known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fraction: Option<f32>,
    /// What it is on now, or why it failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Seconds left at the pace so far, once there is one to go by.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_s: Option<u64>,
    pub can_pause: bool,
    pub can_retry: bool,
}

type Again = Arc<dyn Fn() + Send + Sync>;

struct Entry {
    id: u64,
    /// One task per key, its kind first: starting it again takes the earlier one's place.
    key: String,
    title: String,
    why: String,
    state: State,
    fraction: Option<f32>,
    detail: Option<String>,
    /// Time worked, without the pauses: up to `since`, and since then while running.
    worked: Duration,
    since: Instant,
    cancel: Arc<AtomicBool>,
    can_pause: bool,
    again: Option<Again>,
}

impl Entry {
    fn worked(&self) -> Duration {
        match self.state {
            State::Running => self.worked + self.since.elapsed(),
            _ => self.worked,
        }
    }

    fn set_state(&mut self, state: State) {
        self.worked = self.worked();
        self.since = Instant::now();
        self.state = state;
    }

    fn view(&self) -> JobView {
        let ended = matches!(self.state, State::Failed | State::Stopped);
        JobView {
            id: self.id,
            kind: self.key.split(' ').next().unwrap_or_default().into(),
            title: self.title.clone(),
            why: self.why.clone(),
            state: self.state,
            fraction: self.fraction,
            detail: self.detail.clone(),
            left_s: self
                .fraction
                .filter(|_| self.state == State::Running)
                .and_then(|f| left_s(f, self.worked())),
            can_pause: self.can_pause && !ended,
            can_retry: self.again.is_some() && ended,
        }
    }
}

/// The time left at the pace so far; nothing to go by in the first seconds and percents.
pub fn left_s(fraction: f32, worked: Duration) -> Option<u64> {
    (fraction >= 0.03 && worked >= Duration::from_secs(2)).then(|| {
        let whole = worked.as_secs_f64() / f64::from(fraction);
        (whole - worked.as_secs_f64()).max(0.0).ceil() as u64
    })
}

type Listener = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct Store {
    entries: Mutex<Vec<Entry>>,
    listener: Mutex<Option<Listener>>,
    /// When the listener last heard of progress.
    told: Mutex<Option<Instant>>,
}

fn store() -> &'static Store {
    static STORE: OnceLock<Store> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

/// Called when the list changes, for progress at most four times a second.
pub fn set_listener(listener: Listener) {
    *store().listener.lock() = Some(listener);
}

pub fn tell() {
    let s = store();
    *s.told.lock() = Some(Instant::now());
    let listener = s.listener.lock().clone();
    if let Some(listener) = listener {
        listener();
    }
}

pub fn tell_progress() {
    let due = store()
        .told
        .lock()
        .is_none_or(|t| t.elapsed() >= Duration::from_millis(250));
    if due {
        tell();
    }
}

/// What a task is, for [`start`].
pub struct Task {
    pub key: String,
    pub title: String,
    pub why: String,
    pub can_pause: bool,
    /// The flag its work already looks at, when it has one.
    pub cancel: Option<Arc<AtomicBool>>,
    /// Starts it again after it failed or was stopped.
    pub again: Option<Again>,
}

impl Task {
    pub fn new(key: impl Into<String>, title: impl Into<String>, why: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            why: why.into(),
            can_pause: false,
            cancel: None,
            again: None,
        }
    }

    pub fn pausable(mut self) -> Self {
        self.can_pause = true;
        self
    }

    pub fn cancelled_by(mut self, flag: Arc<AtomicBool>) -> Self {
        self.cancel = Some(flag);
        self
    }

    pub fn again(mut self, again: impl Fn() + Send + Sync + 'static) -> Self {
        self.again = Some(Arc::new(again));
        self
    }
}

/// A task at work. Its row goes when it is dropped, unless it failed or was stopped.
pub struct Job {
    id: u64,
    cancel: Arc<AtomicBool>,
}

/// Puts `task` in the list.
pub fn start(task: Task) -> Job {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let cancel = task.cancel.unwrap_or_default();
    let mut entries = store().entries.lock();
    entries.retain(|e| e.key != task.key || !matches!(e.state, State::Failed | State::Stopped));
    entries.push(Entry {
        id,
        key: task.key,
        title: task.title,
        why: task.why,
        state: State::Running,
        fraction: None,
        detail: None,
        worked: Duration::ZERO,
        since: Instant::now(),
        cancel: cancel.clone(),
        can_pause: task.can_pause,
        again: task.again,
    });
    drop(entries);
    tell();
    // Once it shows without a word of progress, somebody has to say so.
    let _ = std::thread::Builder::new()
        .name("job-shows".into())
        .spawn(|| {
            std::thread::sleep(SHOW_AFTER + Duration::from_millis(20));
            tell_progress();
        });
    Job { id, cancel }
}

impl Job {
    /// The flag that stops it.
    pub fn cancel_flag(&self) -> &Arc<AtomicBool> {
        &self.cancel
    }

    pub fn progress(&self, fraction: f32, detail: Option<&str>) {
        with(self.id, |e| {
            e.fraction = Some(fraction.clamp(0.0, 1.0));
            if let Some(detail) = detail {
                e.detail = Some(detail.to_string());
            }
        });
        tell_progress();
    }

    /// Between two steps: waits here for as long as the user has it paused. True once it was
    /// told to stop.
    pub fn stop_point(&self) -> bool {
        self.stop_point_or(&AtomicBool::new(false))
    }

    /// [`Self::stop_point`], ending too when `gone` is set: nobody wants it any more.
    pub fn stop_point_or(&self, gone: &AtomicBool) -> bool {
        loop {
            if self.cancel.load(Ordering::SeqCst) || gone.load(Ordering::SeqCst) {
                return true;
            }
            if with(self.id, |e| e.state) != Some(State::Paused) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Ends it: the row goes when it worked, and stays with the reason when it didn't.
    pub fn end<T>(self, result: &Result<T, String>) {
        if let Err(why) = result {
            let stopped = self.cancel.load(Ordering::SeqCst);
            with(self.id, |e| {
                e.set_state(match stopped {
                    true => State::Stopped,
                    false => State::Failed,
                });
                e.detail = (!stopped).then(|| why.clone());
            });
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        store()
            .entries
            .lock()
            .retain(|e| e.id != self.id || matches!(e.state, State::Failed | State::Stopped));
        tell();
    }
}

fn with<T>(id: u64, f: impl FnOnce(&mut Entry) -> T) -> Option<T> {
    store()
        .entries
        .lock()
        .iter_mut()
        .find(|e| e.id == id)
        .map(f)
}

/// Lets the task `key` go on when it was paused: an export needs what it makes.
pub fn resume(key: &str) {
    let mut entries = store().entries.lock();
    if let Some(entry) = entries
        .iter_mut()
        .find(|e| e.key == key && e.state == State::Paused)
    {
        entry.set_state(State::Running);
        drop(entries);
        tell();
    }
}

/// A task that says nothing of its progress shows after this long: a quick one never flashes by.
const SHOW_AFTER: Duration = Duration::from_millis(700);

/// Every task, the oldest first, then the graphics being drawn (they have a line of their own,
/// see [`crate::graphics::render::jobs`]).
pub fn list() -> Vec<JobView> {
    let mut all: Vec<JobView> = store()
        .entries
        .lock()
        .iter()
        .filter(|e| e.state != State::Running || e.fraction.is_some() || e.worked() >= SHOW_AFTER)
        .map(Entry::view)
        .collect();
    all.extend(crate::graphics::render::jobs());
    all
}

/// The graphics' lines, under ids of their own at the far end of the numbers.
pub const GRAPHICS_ID: u64 = 1 << 52;
pub const EXPORT_GRAPHICS_ID: u64 = GRAPHICS_ID + 1;

/// What the user does with a task.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ask {
    Pause,
    Resume,
    Cancel,
    /// Starts one that failed or was stopped again.
    Again,
    /// Puts a failed or stopped one away.
    Dismiss,
}

pub fn ask(id: u64, what: Ask) -> Result<(), String> {
    if id >= GRAPHICS_ID {
        crate::graphics::render::ask(id == EXPORT_GRAPHICS_ID, what);
        tell();
        return Ok(());
    }
    let again = with(id, |e| match (what, e.state) {
        (Ask::Pause, State::Running) if e.can_pause => {
            e.set_state(State::Paused);
            None
        }
        (Ask::Resume, State::Paused) => {
            e.set_state(State::Running);
            None
        }
        (Ask::Cancel, State::Running | State::Paused) => {
            e.cancel.store(true, Ordering::SeqCst);
            e.set_state(State::Stopping);
            None
        }
        (Ask::Again, State::Failed | State::Stopped) => e.again.clone(),
        _ => None,
    })
    .ok_or("That task has ended")?;
    if what == Ask::Dismiss || again.is_some() {
        store()
            .entries
            .lock()
            .retain(|e| e.id != id || !matches!(e.state, State::Failed | State::Stopped));
    }
    if let Some(again) = again {
        again();
    }
    tell();
    Ok(())
}

/// The list as an agent reads it, a line each.
pub fn lines() -> Vec<String> {
    list()
        .into_iter()
        .map(|job| {
            let mut line = job.title.clone();
            match job.state {
                State::Running => {}
                State::Paused => line.push_str(" (paused by the user)"),
                State::Stopping => line.push_str(" (stopping)"),
                State::Failed => line.push_str(" FAILED"),
                State::Stopped => line.push_str(" (stopped by the user)"),
            }
            if let Some(fraction) = job.fraction.filter(|_| job.state != State::Failed) {
                line.push_str(&format!(", {:.0}%", fraction * 100.0));
            }
            if let Some(left) = job.left_s {
                line.push_str(&format!(", about {left} s left"));
            }
            if let Some(detail) = &job.detail {
                line.push_str(&format!(": {detail}"));
            }
            line
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(id: u64) -> Option<JobView> {
        list().into_iter().find(|j| j.id == id)
    }

    #[test]
    fn a_task_pauses_goes_on_and_stops_and_what_failed_stays_with_a_way_to_try_again() {
        let job = start(Task::new("jobs-test", "Testing", "To see it work.").pausable());
        let id = job.id;
        job.progress(0.4, Some("Step 2"));
        let seen = find(id).unwrap();
        assert_eq!((seen.state, seen.fraction), (State::Running, Some(0.4)));
        assert!(seen.can_pause && !seen.can_retry);

        ask(id, Ask::Pause).unwrap();
        assert_eq!(find(id).unwrap().state, State::Paused);
        // The work waits at its next step until it is let on.
        let waited = Instant::now();
        let on = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            ask(id, Ask::Resume).unwrap();
        });
        assert!(!job.stop_point());
        assert!(waited.elapsed() >= Duration::from_millis(150));
        on.join().unwrap();

        // Stopped while paused: it ends, and stays until put away.
        ask(id, Ask::Pause).unwrap();
        ask(id, Ask::Cancel).unwrap();
        assert!(job.stop_point());
        job.end::<()>(&Err("Stopped".into()));
        assert_eq!(find(id).unwrap().state, State::Stopped);
        ask(id, Ask::Dismiss).unwrap();
        assert!(find(id).is_none());

        // Failed: says why, and Try again takes its place.
        let tried = Arc::new(AtomicBool::new(false));
        let mark = tried.clone();
        let job = start(
            Task::new("jobs-test", "Testing", "To see it fail.")
                .again(move || mark.store(true, Ordering::SeqCst)),
        );
        let id = job.id;
        job.end::<()>(&Err("No room on the disk".into()));
        let seen = find(id).unwrap();
        assert_eq!(seen.state, State::Failed);
        assert_eq!(seen.detail.as_deref(), Some("No room on the disk"));
        assert!(seen.can_retry);
        ask(id, Ask::Again).unwrap();
        assert!(tried.load(Ordering::SeqCst) && find(id).is_none());

        // One that worked leaves nothing behind.
        let job = start(Task::new("jobs-test", "Testing", "Fine."));
        let id = job.id;
        job.end(&Ok(()));
        assert!(find(id).is_none());
    }

    #[test]
    fn the_time_left_follows_the_pace() {
        assert_eq!(left_s(0.01, Duration::from_secs(10)), None);
        assert_eq!(left_s(0.5, Duration::from_secs(1)), None);
        assert_eq!(left_s(0.25, Duration::from_secs(10)), Some(30));
    }
}
