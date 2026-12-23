//! Helper programs that end with the app (FIX-12). FFmpeg, the graphics renderer and the video
//! downloader run as programs of their own; when the app was closed by force, one that waited to
//! hand over its output stayed for hours and kept its file from being updated. On Windows each is
//! put in a job of the app's: the system ends everything in it when the app's last handle to it
//! goes, however the app ended. Elsewhere a program that writes to an app that is gone ends by
//! itself. Links and folders the user opens are not started here: those outlive the app.
use std::io;
use std::process::{Child, Command, Output};

pub trait Tied {
    /// [`Command::spawn`], ending with the app.
    fn spawn_tied(&mut self) -> io::Result<Child>;
    /// [`Command::output`], ending with the app. Unlike it, the pipes wanted are asked for by the
    /// caller (`stdout`, `stderr`).
    fn output_tied(&mut self) -> io::Result<Output>;
}

impl Tied for Command {
    fn spawn_tied(&mut self) -> io::Result<Child> {
        let child = self.spawn()?;
        #[cfg(windows)]
        job::add(&child);
        Ok(child)
    }

    fn output_tied(&mut self) -> io::Result<Output> {
        self.spawn_tied()?.wait_with_output()
    }
}

#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use std::sync::OnceLock;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    /// The app's job, as a number: open for as long as the app runs.
    static JOB: OnceLock<usize> = OnceLock::new();

    fn job() -> usize {
        *JOB.get_or_init(|| {
            // SAFETY: plain calls with a zeroed, correctly sized structure; the handle is never
            // closed, and not inherited by the programs started.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return 0;
                }
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let set = SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    std::ptr::from_ref(&limits).cast(),
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if set == 0 {
                    return 0;
                }
                job as usize
            }
        })
    }

    /// Without a job (none could be made) the program runs as it did before.
    pub fn add(child: &Child) {
        let job = job();
        if job != 0 {
            // SAFETY: both handles are open: the job's for good, the child's while `child` is.
            unsafe {
                AssignProcessToJobObject(job as _, child.as_raw_handle() as _);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    use super::*;

    /// Run by the test below, in a program of its own that is then ended by force.
    #[test]
    #[ignore = "a part of `helpers_end_when_the_app_is_ended_by_force`"]
    #[cfg(windows)]
    fn starts_a_helper_and_waits() {
        let child = Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args(["-v", "error", "-nostdin", "-re", "-f", "lavfi", "-i"])
            .args(["anullsrc", "-t", "60", "-f", "null", "-"])
            .spawn_tied()
            .unwrap();
        let to = std::env::var("AEROEDITS_TIED_PID").unwrap();
        std::fs::write(format!("{to}.part"), child.id().to_string()).unwrap();
        std::fs::rename(format!("{to}.part"), to).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(60));
    }

    #[test]
    #[cfg(windows)]
    fn helpers_end_when_the_app_is_ended_by_force() {
        use std::time::{Duration, Instant};
        if !crate::media::ffmpeg::available() {
            return;
        }
        let running = |pid: &str| {
            let list = Command::new("tasklist")
                .args(["/nh", "/fi", &format!("PID eq {pid}")])
                .output()
                .unwrap();
            String::from_utf8_lossy(&list.stdout).contains(pid)
        };
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pid");
        let mut app = Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "tied::tests::starts_a_helper_and_waits",
            ])
            .env("AEROEDITS_TIED_PID", &file)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        while !file.exists() && started.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let pid = std::fs::read_to_string(&file).unwrap();
        assert!(running(&pid), "the helper runs");
        app.kill().unwrap();
        app.wait().unwrap();
        let ended = Instant::now();
        while running(&pid) && ended.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!running(&pid), "the helper ended with it");
    }
}
