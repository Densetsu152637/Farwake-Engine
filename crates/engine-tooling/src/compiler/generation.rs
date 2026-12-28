//! Running generations and hot-replacement between them.

use super::native::NativeCompiler;
use super::process::*;
use super::{
    BuildArtifact, BuildFailure, CompileRequest, GENERATION_SEQUENCE, cancelled, failure, io_error,
};
use crate::play_host::channel::{Accepted, EditorLink, OutputRelay};
use crate::runtime_entry::play_channel::{NONCE_VARIABLE, Nonce};
use process_wrap::std::ChildWrapper;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

/// How long a running generation gets to finish its own cooperative shutdown
/// (game `on_destroy` hooks, saves, device teardown) after the stop request before
/// it is force-killed. Forcing a live game loses state and fails an editor reload,
/// so the deadline must tolerate a loaded machine (a debug build under concurrent
/// compilation measurably needs more than 2 seconds); an exiting game returns at
/// once, so only a hung one waits it out.
pub const GRACEFUL_STOP_TIMEOUT: Duration = Duration::from_secs(30);

/// What a launcher starts a generation for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenerationRole {
    /// Editor play and hot reload: another generation may replace this one while it runs. It
    /// presents on its main thread, whatever the project and the caller's environment say, so
    /// a reload has one thread to unwind. Its standard output is the caller's; editor play, which
    /// opens the play channel, forwards it there.
    Replaceable,
    /// `engine run` and the MCP run tools: nothing replaces the generation, so the project's
    /// `threading.render_thread` and an inherited `ENGINE_PIPELINED` apply. Its standard
    /// output is piped for [`RunningGeneration::take_stdout`].
    SingleRun,
}
impl GenerationRole {
    /// The value the launcher gives [`engine_desktop::PIPELINED_ENV_VAR`], which overrides the
    /// generation's own choice; `None` leaves the variable as inherited.
    pub(crate) fn pipelined_override(self) -> Option<&'static str> {
        match self {
            Self::Replaceable => Some("0"),
            Self::SingleRun => None,
        }
    }
}

/// Owns and reaps a child process. Dropping it cancels a still-running child.
#[must_use]
pub struct RunningGeneration {
    /// The build this process runs.
    pub artifact: BuildArtifact,
    child: Box<dyn ChildWrapper>,
    stdin: Option<ChildStdin>,
    stdout: Option<ChildStdout>,
    channel: Option<EditorLink>,
    ready_file: PathBuf,
    stop_file: PathBuf,
    started: bool,
    tree_released: bool,
    #[cfg(test)]
    fail_cleanup_once: bool,
}

/// How a generation process ended.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GenerationExit {
    /// The process reported success.
    pub success: bool,
    /// The exit code, when it has one.
    pub code: Option<i32>,
    /// The exit followed a stop request or a forced stop.
    pub cancelled: bool,
    /// The process tree was killed.
    pub forced: bool,
}

impl RunningGeneration {
    /// Prepares a generation and starts its gameplay.
    ///
    /// # Errors
    ///
    /// Returns the failures of [`Self::prepare`] and [`Self::start`].
    pub fn spawn(artifact: BuildArtifact, arguments: &[OsString]) -> Result<Self, BuildFailure> {
        let mut running = Self::prepare(artifact, arguments, &AtomicBool::new(false))?;
        running.start()?;
        Ok(running)
    }

    /// Start the executable behind its readiness barrier, as a
    /// [`GenerationRole::Replaceable`] generation. No gameplay runs until
    /// `start` is called, so preparation cannot claim save/window ownership.
    ///
    /// # Errors
    ///
    /// Returns the failures of [`Self::prepare_as`].
    pub fn prepare(
        artifact: BuildArtifact,
        arguments: &[OsString],
        cancel: &AtomicBool,
    ) -> Result<Self, BuildFailure> {
        Self::prepare_as(GenerationRole::Replaceable, artifact, arguments, cancel)
    }

    /// As [`Self::prepare`], for the given `role`, which decides where the standard
    /// output goes and whether the generation may use a render thread.
    ///
    /// # Errors
    ///
    /// Returns a failure when the process cannot be spawned or observed, when `cancel`
    /// is raised (`compiler.cancelled`), when it exits before readiness
    /// (`process.ready`) or when it is not ready within 5 seconds
    /// (`process.ready_timeout`).
    pub fn prepare_as(
        role: GenerationRole,
        artifact: BuildArtifact,
        arguments: &[OsString],
        cancel: &AtomicBool,
    ) -> Result<Self, BuildFailure> {
        Self::launch(role, artifact, arguments, cancel, None)
    }

    /// As [`Self::prepare`], with the play channel: the standard input stays open after the start,
    /// and the standard output is forwarded to `sink` without the frames of the channel.
    pub(crate) fn prepare_with_channel(
        artifact: BuildArtifact,
        arguments: &[OsString],
        cancel: &AtomicBool,
        accepted: Accepted,
        sink: OutputRelay,
    ) -> Result<Self, BuildFailure> {
        let channel: ChannelSetup = (accepted, sink);
        Self::launch(
            GenerationRole::Replaceable,
            artifact,
            arguments,
            cancel,
            Some(channel),
        )
    }

    fn launch(
        role: GenerationRole,
        artifact: BuildArtifact,
        arguments: &[OsString],
        cancel: &AtomicBool,
        channel: Option<ChannelSetup>,
    ) -> Result<Self, BuildFailure> {
        let control = format!(
            "control-{}",
            GENERATION_SEQUENCE.fetch_add(1, Ordering::Relaxed)
        );
        let ready_file = artifact.directory.join(format!("{control}.ready"));
        let stop_file = artifact.directory.join(format!("{control}.stop"));
        let mut command = generation_command(
            role,
            &artifact.executable,
            arguments,
            &ready_file,
            &stop_file,
        );
        let channel = channel.map(|(accepted, sink)| {
            let nonce = Nonce::generate();
            open_channel(&mut command, nonce);
            (nonce, accepted, sink)
        });
        let mut child = spawn_owned(command)?;
        // Acquire ownership before starting the reader so a thread creation
        // failure still runs the generation's process cleanup.
        let mut result = Self {
            artifact,
            stdin: child.stdin().take(),
            stdout: child.stdout().take(),
            child,
            channel: None,
            ready_file,
            stop_file,
            started: false,
            tree_released: false,
            #[cfg(test)]
            fail_cleanup_once: false,
        };
        // Forward before readiness so a full pipe cannot block startup.
        if let Some((nonce, accepted, sink)) = channel {
            let stdout = result.stdout.take().ok_or_else(|| {
                failure(
                    "process.channel",
                    "Editor play requires a piped game stdout",
                )
            })?;
            result.channel =
                Some(EditorLink::new(nonce, accepted, stdout, sink).map_err(io_error)?);
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err(cancelled());
            }
            if let Some(exit) = result.try_wait()? {
                return Err(failure(
                    "process.ready",
                    format!("Generation exited before readiness: {:?}", exit.code),
                ));
            }
            if result.ready_file.is_file() {
                return Ok(result);
            }
            if std::time::Instant::now() >= deadline {
                return Err(failure(
                    "process.ready_timeout",
                    "Generation did not reach its startup barrier",
                ));
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
    /// Releases a prepared generation from its readiness barrier.
    ///
    /// # Errors
    ///
    /// Returns `process.started` when already started, `process.start` when the control
    /// pipe is closed, or `compiler.io` when writing to it fails.
    pub fn start(&mut self) -> Result<(), BuildFailure> {
        let stdin = self.release_start_barrier()?;
        if let Some(channel) = &mut self.channel {
            channel.attach_input(stdin).map_err(io_error)?;
        }
        self.started = true;
        Ok(())
    }

    /// Browser Play keeps stdin open so EOF signals the loss of its launcher.
    /// The editor needs exclusive access to this pipe for play messages.
    pub(crate) fn start_with_lifetime_pipe(&mut self) -> Result<ChildStdin, BuildFailure> {
        if self.channel.is_some() {
            return Err(failure(
                "process.start",
                "The editor play channel owns the control pipe",
            ));
        }
        let stdin = self.release_start_barrier()?;
        self.started = true;
        Ok(stdin)
    }

    fn release_start_barrier(&mut self) -> Result<ChildStdin, BuildFailure> {
        if self.started {
            return Err(failure("process.started", "Generation has already started"));
        }
        let mut stdin = self
            .stdin
            .take()
            .ok_or_else(|| failure("process.start", "Generation control pipe is closed"))?;
        stdin
            .write_all(b"start\n")
            .and_then(|()| stdin.flush())
            .map_err(io_error)?;
        Ok(stdin)
    }

    /// The piped standard output of a [`GenerationRole::SingleRun`] generation, once.
    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.stdout.take()
    }
    /// The play channel of a generation that was prepared with one.
    pub(crate) fn channel_mut(&mut self) -> Option<&mut EditorLink> {
        self.channel.as_mut()
    }
    /// Takes the play channel of an ended game, with all of its output that arrives in bounded
    /// time.
    pub(crate) fn take_channel(&mut self) -> Option<EditorLink> {
        let mut channel = self.channel.take()?;
        channel.close_input();
        channel.drain();
        Some(channel)
    }
    /// Fault injection for lifecycle tests: retaining this handle keeps the real
    /// prepared child alive while activation exercises a missing control pipe.
    #[cfg(test)]
    pub(crate) fn take_start_pipe_for_test(&mut self) -> Option<ChildStdin> {
        self.stdin.take()
    }

    #[cfg(test)]
    pub(crate) fn fail_cleanup_once_for_test(&mut self) {
        self.fail_cleanup_once = true;
    }

    fn release_descendants(&mut self) -> Result<(), BuildFailure> {
        // A later Stop or Drop must not signal a process group again once
        // this generation released it. The OS can reuse the group number.
        if self.tree_released {
            return Ok(());
        }
        #[cfg(test)]
        if std::mem::take(&mut self.fail_cleanup_once) {
            return Err(failure(
                "process.cleanup",
                "injected descendant cleanup failure",
            ));
        }
        terminate_tree(&mut self.child)?;
        self.tree_released = true;
        Ok(())
    }
    /// The operating system process ID.
    pub fn id(&self) -> u32 {
        self.child.id()
    }
    /// The exit status, or `None` while the process runs.
    ///
    /// # Errors
    ///
    /// Returns `compiler.io` when the process status cannot be read.
    pub fn try_wait(&mut self) -> Result<Option<GenerationExit>, BuildFailure> {
        self.child.try_wait().map_err(io_error).map(|status| {
            status.map(|s| GenerationExit {
                success: s.success(),
                code: s.code(),
                cancelled: false,
                forced: false,
            })
        })
    }
    /// Stops the generation, waiting `GRACEFUL_STOP_TIMEOUT` before killing it.
    ///
    /// # Errors
    ///
    /// Returns the failures of [`Self::stop_with_timeout`].
    pub fn stop(&mut self) -> Result<GenerationExit, BuildFailure> {
        self.stop_with_timeout(GRACEFUL_STOP_TIMEOUT)
    }
    /// Requests a cooperative shutdown of a started generation and kills the process
    /// tree when it does not exit within `timeout`; a generation that was never started
    /// is killed at once.
    ///
    /// # Errors
    ///
    /// Returns a failure when the status cannot be read, the stop request cannot be
    /// written, or the process tree cannot be terminated or reaped.
    pub fn stop_with_timeout(&mut self, timeout: Duration) -> Result<GenerationExit, BuildFailure> {
        if let Some(exit) = self.try_wait()? {
            // End descendants that outlived the leader; its status is known.
            self.release_descendants()?;
            return Ok(exit);
        }
        if self.started {
            fs::write(&self.stop_file, b"stop").map_err(io_error)?;
            let deadline = std::time::Instant::now() + timeout;
            while std::time::Instant::now() < deadline {
                if let Some(mut exit) = self.try_wait()? {
                    // Descendants can retain the game's stdout after a
                    // cooperative exit. Release them before draining it.
                    self.release_descendants()?;
                    exit.cancelled = true;
                    return Ok(exit);
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
        terminate_tree(&mut self.child)?;
        let status = reap(&mut self.child)?;
        self.tree_released = true;
        Ok(GenerationExit {
            success: false,
            code: status.code(),
            cancelled: true,
            forced: true,
        })
    }
    /// Waits for the process to exit, stopping it when `cancel` is raised.
    ///
    /// # Errors
    ///
    /// Returns the failures of [`Self::try_wait`] and [`Self::stop`].
    pub fn wait(&mut self, cancel: &AtomicBool) -> Result<GenerationExit, BuildFailure> {
        loop {
            if cancel.load(Ordering::Acquire) {
                return self.stop();
            }
            if let Some(exit) = self.try_wait()? {
                return Ok(exit);
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
}
impl Drop for RunningGeneration {
    fn drop(&mut self) {
        if !self.tree_released && self.stop().is_err() {
            let _ = terminate_tree(&mut self.child);
            let _ = reap(&mut self.child);
        }
        // The game has ended: let its last output reach the launcher.
        if let Some(channel) = &self.channel {
            channel.drain();
        }
        let _ = fs::remove_file(&self.ready_file);
        let _ = fs::remove_file(&self.stop_file);
    }
}

/// The accepted kinds and the destination of the game's output of a generation with a channel.
type ChannelSetup = (Accepted, OutputRelay);

/// Gives a generation the nonce of its channel and takes its standard output.
fn open_channel(command: &mut Command, nonce: Nonce) {
    command
        .stdout(Stdio::piped())
        .env(NONCE_VARIABLE, nonce.to_hex());
}

/// Candidate compilation/readiness happen before the previous process is stopped.
/// The candidate's gameplay starts only after successful graceful old teardown.
///
/// ```
/// use engine_tooling::compiler::{GenerationManager, NativeCompiler};
///
/// let manager = GenerationManager::new(NativeCompiler::new("cargo", "rustc"));
/// assert!(manager.active.is_none());
/// ```
pub struct GenerationManager {
    /// Builds the candidates and remembers the last good artifact.
    pub compiler: NativeCompiler,
    /// The running generation, if any.
    pub active: Option<RunningGeneration>,
}
impl GenerationManager {
    /// A manager with no active generation.
    #[must_use]
    pub fn new(compiler: NativeCompiler) -> Self {
        Self {
            compiler,
            active: None,
        }
    }
    /// Builds a candidate and replaces the active generation with it.
    ///
    /// # Errors
    ///
    /// Returns the build, readiness, cancellation or activation failure.
    /// `process.teardown` means the previous generation did not shut down cleanly and
    /// the candidate was not activated.
    pub fn rebuild_and_replace(
        &mut self,
        request: &CompileRequest,
        arguments: &[OsString],
        cancel: &AtomicBool,
    ) -> Result<&mut RunningGeneration, BuildFailure> {
        let previous_good = self.compiler.last_good.clone();
        let candidate = self.compiler.compile(request, cancel)?;
        if cancel.load(Ordering::Acquire) {
            self.compiler.last_good = previous_good;
            return Err(cancelled());
        }
        let mut running = match RunningGeneration::prepare(candidate, arguments, cancel) {
            Ok(running) => running,
            Err(error) => {
                self.compiler.last_good = previous_good;
                return Err(error);
            }
        };
        if cancel.load(Ordering::Acquire) {
            self.compiler.last_good = previous_good;
            return Err(cancelled());
        }
        if let Some(old) = self.active.as_mut() {
            match old.stop() {
                Ok(exit) if exit.success && !exit.forced => {}
                Ok(_) => {
                    self.compiler.last_good = previous_good;
                    return Err(failure(
                        "process.teardown",
                        "Previous generation did not shut down cleanly; candidate not activated",
                    ));
                }
                Err(error) => {
                    self.compiler.last_good = previous_good;
                    return Err(error);
                }
            }
        }
        if let Err(error) = running.start() {
            self.compiler.last_good = previous_good;
            return Err(error);
        }
        Ok(self.active.insert(running))
    }
}

/// The command of a generation with its control files, standard output and render-thread
/// override for `role`.
fn generation_command(
    role: GenerationRole,
    executable: &Path,
    arguments: &[OsString],
    ready_file: &Path,
    stop_file: &Path,
) -> Command {
    let mut command = Command::new(executable);
    command
        .args(arguments)
        .stdin(Stdio::piped())
        .env("ENGINE_GENERATION_READY_FILE", ready_file)
        .env("ENGINE_GENERATION_STOP_FILE", stop_file)
        // Only `open_channel` sets it: a generation never inherits the channel of another one.
        .env_remove(NONCE_VARIABLE);
    if role == GenerationRole::SingleRun {
        command.stdout(Stdio::piped());
    }
    if let Some(value) = role.pipelined_override() {
        command.env(engine_desktop::PIPELINED_ENV_VAR, value);
    }
    command
}

#[cfg(test)]
mod lifecycle_regressions {
    use super::super::process::run_compiler;
    use super::*;

    /// What the launcher itself sets the variable to; `None` when it leaves it as inherited.
    fn launcher_value(role: GenerationRole) -> Option<String> {
        let path = Path::new("file");
        generation_command(role, path, &[], path, path)
            .get_envs()
            .find(|(name, _)| *name == engine_desktop::PIPELINED_ENV_VAR)
            .map(|(_, value)| value.unwrap().to_str().unwrap().to_owned())
    }

    #[test]
    fn a_replaceable_generation_never_inherits_a_render_thread() {
        // What the generation will read, whatever this process's own variable says.
        let value = launcher_value(GenerationRole::Replaceable);
        assert_eq!(value.as_deref(), Some("0"));
        assert!(!engine_desktop::resolve_pipelined(true, value.as_deref()).unwrap());
    }

    #[test]
    fn a_single_run_keeps_the_callers_render_thread_variable() {
        assert_eq!(launcher_value(GenerationRole::SingleRun), None);
    }

    #[test]
    fn a_generation_never_inherits_an_existing_play_nonce() {
        let path = Path::new("file");
        for role in [GenerationRole::SingleRun, GenerationRole::Replaceable] {
            assert!(
                generation_command(role, path, &[], path, path)
                    .get_envs()
                    .any(|(name, value)| name == NONCE_VARIABLE && value.is_none())
            );
        }
    }

    #[test]
    fn cancellation_remains_live_after_leader_exits_with_inherited_pipes() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("probe.rs");
        let executable = temp
            .path()
            .join(if cfg!(windows) { "probe.exe" } else { "probe" });
        fs::write(
            &source,
            r#"fn main(){
            if std::env::args().any(|a|a=="--warm"){
                return;
            }
            if std::env::args().any(|a|a=="--child"){
                std::thread::sleep(std::time::Duration::from_secs(60));
            }else{
                std::process::Command::new(std::env::current_exe().unwrap()).arg("--child")
                    .stdin(std::process::Stdio::null()).spawn().unwrap();
            }
        }"#,
        )
        .unwrap();
        let cargo = Path::new(env!("CARGO"));
        let rustc = cargo
            .parent()
            .unwrap()
            .join(if cfg!(windows) { "rustc.exe" } else { "rustc" });
        assert!(
            Command::new(rustc)
                .arg(&source)
                .arg("-o")
                .arg(&executable)
                .status()
                .unwrap()
                .success()
        );
        // The first launch of a freshly linked binary can take seconds on macOS runners while
        // the system assesses it; launch it once so the timed run measures only cancellation.
        assert!(
            Command::new(&executable)
                .arg("--warm")
                .status()
                .unwrap()
                .success()
        );
        let cancel = AtomicBool::new(false);
        let started = std::time::Instant::now();
        let output = thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(150));
                cancel.store(true, Ordering::Release);
            });
            run_compiler(Command::new(executable), &cancel).unwrap()
        });
        assert!(output.cancelled);
        // A hang guard well under the descendant's 60 s sleep, not a latency bound.
        let elapsed = started.elapsed();
        assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
    }
}
