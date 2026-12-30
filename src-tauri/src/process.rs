//! Media tools start helpers of their own: the packaged yt-dlp unpacks itself and
//! runs in a second process, which in turn starts Node and FFmpeg. Stopping only
//! the process we spawned leaves those running, so every tool is supervised as a
//! tree: a process group on Unix, a job object on Windows.
use std::{
    collections::HashMap,
    io,
    process::{ExitStatus, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, PoisonError,
    },
    time::Duration,
};
use tokio::{
    io::AsyncReadExt,
    process::{Child, ChildStdout, Command},
    task::JoinHandle,
};

#[derive(Default)]
struct Registry {
    closing: bool,
    trees: HashMap<u64, Arc<platform::Group>>,
}

/// Owns every running tool so application exit can stop them all.
#[derive(Clone, Default)]
pub struct Supervisor(Arc<Mutex<Registry>>);

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

impl Supervisor {
    pub fn spawn(&self, mut command: Command) -> io::Result<ProcessTree> {
        platform::prepare(&mut command);
        // Spawning under the lock means shutdown cannot miss a tool that is starting.
        let mut registry = self.lock();
        if registry.closing {
            return Err(io::Error::other("StreamVault is closing"));
        }
        let child = command.kill_on_drop(true).spawn()?;
        let group = Arc::new(platform::Group::new(&child)?);
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        registry.trees.insert(id, group.clone());
        drop(registry);
        Ok(ProcessTree {
            id,
            child,
            group,
            running: true,
            supervisor: self.clone(),
        })
    }

    pub fn is_closing(&self) -> bool {
        self.lock().closing
    }

    /// Stops all running tools and refuses to start new ones.
    pub fn shut_down(&self) {
        let mut registry = self.lock();
        registry.closing = true;
        for (_, group) in registry.trees.drain() {
            group.kill();
        }
    }

    /// Runs a command and returns its standard output, or None if it fails, exceeds
    /// the limit, or runs out of time. The whole tree is stopped in every case.
    pub async fn output(
        &self,
        mut command: Command,
        time: Duration,
        limit: u64,
    ) -> Option<Vec<u8>> {
        command.stdout(Stdio::piped()).stderr(Stdio::null());
        let mut tree = self.spawn(command).ok()?;
        let mut stdout = tree.take_stdout()?.take(limit + 1);
        let mut bytes = Vec::new();
        let finished = tokio::time::timeout(time, async {
            stdout.read_to_end(&mut bytes).await.ok()?;
            if bytes.len() as u64 > limit {
                return None;
            }
            tree.wait().await.ok().filter(ExitStatus::success)
        })
        .await;
        matches!(finished, Ok(Some(_))).then_some(bytes)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Registry> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct Errors(Option<JoinHandle<Vec<u8>>>);

impl Errors {
    /// Call after the tool has stopped.
    pub async fn text(self) -> String {
        let Some(reader) = self.0 else {
            return String::new();
        };
        match tokio::time::timeout(Duration::from_secs(1), reader).await {
            Ok(Ok(tail)) => String::from_utf8_lossy(&tail).into_owned(),
            _ => String::new(),
        }
    }
}

/// A running tool and everything it started. Dropping it stops the whole tree.
pub struct ProcessTree {
    id: u64,
    child: Child,
    group: Arc<platform::Group>,
    running: bool,
    supervisor: Supervisor,
}

impl ProcessTree {
    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    /// Keeps reading errors while the tool runs, so a full pipe cannot block it, but
    /// remembers only the last few kilobytes.
    pub fn collect_errors(&mut self) -> Errors {
        Errors(self.child.stderr.take().map(|mut stderr| {
            tokio::spawn(async move {
                let mut chunk = [0_u8; 1024];
                let mut tail = Vec::new();
                while let Ok(count) = stderr.read(&mut chunk).await {
                    if count == 0 {
                        break;
                    }
                    tail.extend_from_slice(&chunk[..count]);
                    let excess = tail.len().saturating_sub(4096);
                    tail.drain(..excess);
                }
                tail
            })
        }))
    }

    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        let status = self.child.wait().await;
        // Clear out any helper that outlived the main process.
        self.stop();
        status
    }

    pub async fn kill(&mut self) {
        self.stop();
        let _ = self.child.kill().await;
    }

    fn stop(&mut self) {
        if self.running {
            self.running = false;
            self.group.kill();
            self.supervisor.lock().trees.remove(&self.id);
        }
    }
}

impl Drop for ProcessTree {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(unix)]
mod platform {
    use std::io;
    use tokio::process::{Child, Command};

    pub struct Group(libc::pid_t);

    pub fn prepare(command: &mut Command) {
        command.process_group(0);
    }

    impl Group {
        pub fn new(child: &Child) -> io::Result<Self> {
            child
                .id()
                .and_then(|id| libc::pid_t::try_from(id).ok())
                .filter(|id| *id > 1)
                .map(Self)
                .ok_or_else(|| io::Error::other("Process has no identifier"))
        }

        pub fn kill(&self) {
            // SAFETY: killpg takes plain integers. The child leads its own group, so
            // this cannot reach StreamVault itself; an empty group is a no-op.
            unsafe {
                libc::killpg(self.0, libc::SIGKILL);
            }
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::{
        io,
        os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    };
    use tokio::process::{Child, Command};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    pub struct Group(OwnedHandle);

    pub fn prepare(_: &mut Command) {}

    impl Group {
        pub fn new(child: &Child) -> io::Result<Self> {
            let process = child
                .raw_handle()
                .ok_or_else(|| io::Error::other("Process has no handle"))?;
            // SAFETY: the job handle is checked before ownership is taken, the limits
            // struct matches the requested information class, and both handles are live.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let job = OwnedHandle::from_raw_handle(job);
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                if SetInformationJobObject(
                    job.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    (&raw const limits).cast(),
                    std::mem::size_of_val(&limits) as u32,
                ) == 0
                    || AssignProcessToJobObject(job.as_raw_handle(), process) == 0
                {
                    return Err(io::Error::last_os_error());
                }
                Ok(Self(job))
            }
        }

        pub fn kill(&self) {
            // SAFETY: the job handle is owned by self and still open.
            unsafe {
                TerminateJobObject(self.0.as_raw_handle(), 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The helper inherits stdout, so the pipe only closes once the helper is gone too.
    fn command_with_helper() -> Command {
        #[cfg(unix)]
        let command = {
            let mut command = Command::new("sh");
            command.args(["-c", "sleep 30 & echo ready; wait"]);
            command
        };
        #[cfg(windows)]
        let command = {
            let mut command = Command::new("cmd");
            command.args(["/C", "ping -n 30 127.0.0.1"]);
            command
        };
        command
    }

    async fn started(supervisor: &Supervisor) -> (ProcessTree, ChildStdout) {
        let mut command = command_with_helper();
        command.stdout(Stdio::piped());
        let mut tree = supervisor.spawn(command).unwrap();
        let mut stdout = tree.take_stdout().unwrap();
        stdout.read_u8().await.unwrap();
        (tree, stdout)
    }

    async fn assert_helper_stopped(mut stdout: ChildStdout) {
        let mut rest = Vec::new();
        tokio::time::timeout(Duration::from_secs(10), stdout.read_to_end(&mut rest))
            .await
            .expect("a helper process survived")
            .unwrap();
    }

    #[tokio::test]
    async fn kill_and_drop_stop_helper_processes() {
        let supervisor = Supervisor::default();
        let (mut tree, stdout) = started(&supervisor).await;
        tree.kill().await;
        assert_helper_stopped(stdout).await;
        let (tree, stdout) = started(&supervisor).await;
        drop(tree);
        assert_helper_stopped(stdout).await;
        assert!(supervisor.lock().trees.is_empty());
    }

    #[tokio::test]
    async fn shutdown_stops_running_tools_and_blocks_new_ones() {
        let supervisor = Supervisor::default();
        let (_tree, stdout) = started(&supervisor).await;
        supervisor.shut_down();
        assert_helper_stopped(stdout).await;
        assert!(supervisor.spawn(command_with_helper()).is_err());
    }

    #[tokio::test]
    async fn output_is_bounded_by_time() {
        let supervisor = Supervisor::default();
        let limit = Duration::from_millis(300);
        assert!(supervisor
            .output(command_with_helper(), limit, 100_000)
            .await
            .is_none());
        assert!(supervisor.lock().trees.is_empty());
    }
}
