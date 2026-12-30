//! Exercise the production launch paths without compiling a project. The child
//! is this test executable, restricted to one probe and its own control files.
use super::*;
use crate::compiler::{BuildArtifact, GenerationRole};
use crate::runtime_entry::play_channel::{
    Decoder, Item, Message, NONCE_VARIABLE, Nonce, PING_KIND, READY_KIND, encode,
};
use std::ffi::OsString;
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};
use std::{env, fs};

const TIMEOUT: Duration = Duration::from_secs(10);

fn arguments() -> [OsString; 4] {
    [
        "--exact".into(),
        "play_host::generation_tests::generation_probe".into(),
        "--ignored".into(),
        "--nocapture".into(),
    ]
}

fn artifact(directory: &Path) -> BuildArtifact {
    BuildArtifact {
        directory: directory.to_owned(),
        executable: env::current_exe().unwrap(),
        fingerprint: "probe".into(),
        generation: "probe".into(),
        diagnostics: Vec::new(),
    }
}

#[test]
#[ignore = "child of the generation launcher tests"]
fn generation_probe() {
    let Some(ready) = env::var_os("ENGINE_GENERATION_READY_FILE").map(PathBuf::from) else {
        return;
    };
    let nonce = env::var_os(NONCE_VARIABLE);
    // Write the observation before readiness so the launcher can't race the write.
    let observed = if nonce.is_some() { "channel" } else { "plain" };
    fs::write(ready.with_file_name("observed"), observed).unwrap();
    fs::write(&ready, b"ready").unwrap();
    let mut input = io::stdin().lock();
    let mut start = String::new();
    input.read_line(&mut start).unwrap();
    assert_eq!(start, "start\n");
    let Some(nonce) = nonce else {
        if ready.with_file_name("lifetime").exists() {
            let mut tail = String::new();
            input.read_to_string(&mut tail).unwrap();
            assert_eq!(tail, "launcher");
            return;
        }
        assert_eq!(
            input.read(&mut [0]).unwrap(),
            0,
            "ordinary start must close stdin"
        );
        return;
    };
    let nonce = Nonce::parse(nonce.to_str().unwrap()).unwrap();
    let ready = Message {
        kind: READY_KIND.into(),
        id: 0,
        body: Value::Null,
    };
    let mut output = io::stdout().lock();
    output.write_all(b"game startup\n").unwrap();
    output.write_all(&encode(nonce, &ready).unwrap()).unwrap();
    output.flush().unwrap();
    let request = read_request(nonce, input);
    if request.body == "exit" {
        return;
    }
    if request.body != "unanswered" {
        output.write_all(&encode(nonce, &request).unwrap()).unwrap();
        output.flush().unwrap();
    }
    let stop = PathBuf::from(env::var_os("ENGINE_GENERATION_STOP_FILE").unwrap());
    let deadline = Instant::now() + TIMEOUT;
    while !stop.exists() {
        assert!(Instant::now() < deadline, "probe was not stopped");
        thread::sleep(Duration::from_millis(5));
    }
}

fn read_request(nonce: Nonce, mut input: impl Read) -> Message {
    let mut decoder = Decoder::new(nonce);
    let mut bytes = [0; 512];
    loop {
        let n = input.read(&mut bytes).unwrap();
        assert_ne!(
            n, 0,
            "the editor closed the pipe before sending the request"
        );
        if let Some(item) = decoder.push(&bytes[..n]).into_iter().next() {
            let Item::Message(request) = item else {
                panic!("invalid frame on stdin: {item:?}");
            };
            return request;
        }
    }
}

fn activate(host: &mut NativePlayHost, directory: &Path) {
    activate_with_output(host, directory, channel::OutputRelay::isolated(io::sink()));
}

fn activate_with_output(host: &mut NativePlayHost, directory: &Path, output: channel::OutputRelay) {
    let mut candidate = RunningGeneration::prepare_with_channel(
        artifact(directory),
        &arguments(),
        &AtomicBool::new(false),
        host.accepted.clone(),
        output,
    )
    .unwrap();
    assert_eq!(fs::read(directory.join("observed")).unwrap(), b"channel");
    assert!(candidate.take_stdout().is_none());
    assert_eq!(host.activate(candidate), PlayStatus::Running);
}

fn receive(host: &mut NativePlayHost) -> (String, u64, Value) {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(message) = host.receive_play_message().unwrap() {
            return message;
        }
        assert!(Instant::now() < deadline, "no message from the probe");
        thread::sleep(Duration::from_millis(5));
    }
}

fn game_with_unread_reply(directory: &Path) -> (NativePlayHost, PlayMessage) {
    let mut host = NativePlayHost::with_mode(PlayMode::Headless);
    activate(&mut host, directory);
    let id = host.send_play_message(PING_KIND, "last".into()).unwrap();
    assert_eq!(receive(&mut host), (READY_KIND.into(), 0, Value::Null));
    (host, (PING_KIND.into(), id, "last".into()))
}

fn plain_candidate(directory: &Path) -> RunningGeneration {
    RunningGeneration::prepare(artifact(directory), &arguments(), &AtomicBool::new(false)).unwrap()
}

fn wait_for_stop(host: &mut NativePlayHost) -> (bool, String) {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let PlayStatus::Stopped { success, message } = host.poll().unwrap() {
            return (success, message);
        }
        assert!(Instant::now() < deadline, "play did not stop");
        thread::sleep(Duration::from_millis(5));
    }
}

fn project_without_cargo_manifest(directory: &Path) -> Project {
    let manifest = directory.join("project.json");
    fs::write(
        &manifest,
        r#"{"schema":1,"name":"probe","startup_scene":"main.scene.json","assets":[],"inputActions":{}}"#,
    )
    .unwrap();
    fs::write(
        directory.join("main.scene.json"),
        r#"{"schema":1,"scene_id":"scene:main","entities":[]}"#,
    )
    .unwrap();
    Project::load(manifest).unwrap()
}

#[test]
fn failed_fresh_play_keeps_the_stopped_games_reply() {
    let temp = tempfile::tempdir().unwrap();
    let (mut host, reply) = game_with_unread_reply(temp.path());
    host.stop().unwrap();
    host.start(project_without_cargo_manifest(temp.path()))
        .unwrap();
    let (success, message) = wait_for_stop(&mut host);
    assert!(
        !success && message.contains("project.asset.missing"),
        "{message}"
    );
    assert_eq!(host.receive_play_message().unwrap(), Some(reply));
    assert_eq!(host.receive_play_message().unwrap(), None);
}

#[test]
fn cancelling_fresh_play_keeps_the_exited_games_event() {
    let temp = tempfile::tempdir().unwrap();
    let mut host = NativePlayHost::with_mode(PlayMode::Headless);
    activate(&mut host, temp.path());
    host.send_play_message(PING_KIND, "exit".into()).unwrap();
    let (success, message) = wait_for_stop(&mut host);
    assert!(success, "{message}");
    host.start(project_without_cargo_manifest(temp.path()))
        .unwrap();
    host.stop().unwrap();
    assert_eq!(
        host.receive_play_message().unwrap(),
        Some((READY_KIND.into(), 0, Value::Null))
    );
    assert_eq!(host.receive_play_message().unwrap(), None);
}

#[test]
fn failed_activation_keeps_the_previous_games_final_reply() {
    let temp = tempfile::tempdir().unwrap();
    let (mut host, reply) = game_with_unread_reply(temp.path());
    let mut candidate = plain_candidate(temp.path());
    // Hold the child at the barrier through the liveness check and teardown.
    let start_pipe = candidate.take_start_pipe_for_test().unwrap();
    assert!(matches!(
        host.activate(candidate),
        PlayStatus::Stopped { success: false, message } if message.contains("activation failed")
    ));
    drop(start_pipe);
    assert_eq!(host.receive_play_message().unwrap(), Some(reply));
    assert_eq!(host.receive_play_message().unwrap(), None);
}

#[test]
fn successful_activation_discards_unread_replies_even_without_a_new_channel() {
    let temp = tempfile::tempdir().unwrap();
    let (mut host, _) = game_with_unread_reply(temp.path());
    host.stop().unwrap();
    // A plain successor has no active channel to mask the previous inbox.
    let candidate = plain_candidate(temp.path());
    assert_eq!(host.activate(candidate), PlayStatus::Running);
    assert_eq!(host.receive_play_message().unwrap(), None);
    host.stop().unwrap();
}

#[test]
fn browser_and_editor_keep_their_own_input_pipe_after_startup() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let cancel = AtomicBool::new(false);
    fs::write(root.join("lifetime"), b"").unwrap();
    let mut browser = RunningGeneration::prepare(artifact(root), &arguments(), &cancel).unwrap();
    let mut pipe = browser.start_with_lifetime_pipe().unwrap();
    assert_eq!(browser.start().unwrap_err().code, "process.started");
    pipe.write_all(b"launcher").unwrap();
    drop(pipe);
    assert_eq!(browser.stop_with_timeout(TIMEOUT).unwrap().code, Some(0));

    let mut host = NativePlayHost::with_mode(PlayMode::Headless);
    let mut editor = RunningGeneration::prepare_with_channel(
        artifact(root),
        &arguments(),
        &cancel,
        host.accepted.clone(),
        channel::OutputRelay::isolated(io::sink()),
    )
    .unwrap();
    // Refusal must leave the barrier and the channel intact.
    assert_eq!(
        editor.start_with_lifetime_pipe().unwrap_err().code,
        "process.start"
    );
    assert_eq!(host.activate(editor), PlayStatus::Running);
    let id = host.send_play_message(PING_KIND, 23.into()).unwrap();
    assert_eq!(receive(&mut host), (READY_KIND.into(), 0, Value::Null));
    assert_eq!(receive(&mut host), (PING_KIND.into(), id, 23.into()));
    host.stop().unwrap();
}

#[test]
fn only_editor_play_opens_the_channel_and_only_on_the_standard_streams() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let cancel = AtomicBool::new(false);
    for role in [GenerationRole::SingleRun, GenerationRole::Replaceable] {
        let mut child = match role {
            GenerationRole::SingleRun => {
                RunningGeneration::prepare_as(role, artifact(root), &arguments(), &cancel)
            }
            GenerationRole::Replaceable => {
                RunningGeneration::prepare(artifact(root), &arguments(), &cancel)
            }
        }
        .unwrap();
        assert_eq!(
            fs::read(root.join("observed")).unwrap(),
            b"plain",
            "{role:?}"
        );
        assert!(child.channel_mut().is_none());
        let stdout = child.take_stdout();
        assert_eq!(stdout.is_some(), role == GenerationRole::SingleRun);
        child.start().unwrap();
        let exit = child.stop_with_timeout(TIMEOUT).unwrap();
        assert_eq!(exit.code, Some(0), "{role:?} {exit:?}");
    }

    let mut host = NativePlayHost::with_mode(PlayMode::Headless);
    activate(&mut host, root);
    let id = host.send_play_message(PING_KIND, 17.into()).unwrap();
    assert_ne!(id, 0);
    assert_eq!(receive(&mut host), (READY_KIND.into(), 0, Value::Null));
    assert_eq!(receive(&mut host), (PING_KIND.into(), id, 17.into()));
    host.stop().unwrap();
}

#[test]
fn a_reply_after_reload_cannot_match_an_unanswered_request_from_the_old_game() {
    let temp = tempfile::tempdir().unwrap();
    let mut host = NativePlayHost::with_mode(PlayMode::Headless);
    activate(&mut host, temp.path());
    let old = host
        .send_play_message(PING_KIND, "unanswered".into())
        .unwrap();
    assert_eq!(receive(&mut host), (READY_KIND.into(), 0, Value::Null));
    activate(&mut host, temp.path());
    let new = host
        .send_play_message(PING_KIND, "replacement".into())
        .unwrap();
    assert_eq!(receive(&mut host), (READY_KIND.into(), 0, Value::Null));
    let reply = receive(&mut host);
    host.stop().unwrap();
    assert_eq!(reply, (PING_KIND.into(), new, "replacement".into()));
    assert_ne!(
        reply.1, old,
        "a new generation reused the previous request number"
    );
}

#[test]
fn refused_requests_do_not_spend_numbers_and_exhaustion_never_reuses_the_event_id() {
    let temp = tempfile::tempdir().unwrap();
    let mut host = NativePlayHost::with_mode(PlayMode::Headless);
    host.last_request = u64::MAX - 1;
    activate(&mut host, temp.path());
    let invalid = host.send_play_message("", Value::Null).unwrap_err();
    assert_eq!(
        invalid.downcast_ref::<ChannelError>(),
        Some(&ChannelError::InvalidKind)
    );
    assert_eq!(
        host.send_play_message(PING_KIND, 8.into()).unwrap(),
        u64::MAX
    );
    let exhausted = host.send_play_message(PING_KIND, 9.into()).unwrap_err();
    assert_eq!(
        exhausted.downcast_ref::<ChannelError>(),
        Some(&ChannelError::RequestIdsExhausted)
    );
    assert_eq!(receive(&mut host), (READY_KIND.into(), 0, Value::Null));
    assert_eq!(receive(&mut host), (PING_KIND.into(), u64::MAX, 8.into()));
    host.stop().unwrap();
}

#[test]
fn cleanup_failure_of_an_exited_game_blocks_replacement_until_cleanup_succeeds() {
    let temp = tempfile::tempdir().unwrap();
    let mut host = NativePlayHost::with_mode(PlayMode::Headless);
    activate(&mut host, temp.path());
    host.send_play_message(PING_KIND, "exit".into()).unwrap();
    assert_eq!(receive(&mut host), (READY_KIND.into(), 0, Value::Null));
    let old = host.active.as_mut().unwrap();
    let old_id = old.id();
    let deadline = Instant::now() + TIMEOUT;
    while old.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    old.fail_cleanup_once_for_test();
    let candidate =
        RunningGeneration::prepare(artifact(temp.path()), &arguments(), &AtomicBool::new(false))
            .unwrap();
    let new_id = candidate.id();
    host.worker = Some(thread::spawn(move || Ok(candidate)));
    let deadline = Instant::now() + TIMEOUT;
    while !host.worker.as_ref().unwrap().is_finished() {
        assert!(Instant::now() < deadline);
        thread::yield_now();
    }
    let failure = host.poll().unwrap_err();
    assert!(failure.to_string().contains("descendant cleanup failure"));
    assert_eq!(host.active.as_ref().unwrap().id(), old_id);
    assert_eq!(host.poll().unwrap(), PlayStatus::Running);
    assert_eq!(host.active.as_ref().unwrap().id(), new_id);
    assert!(host.ended.is_none());
    host.stop().unwrap();
}

#[test]
fn a_cooperative_stop_does_not_report_success_before_descendant_cleanup() {
    let temp = tempfile::tempdir().unwrap();
    let mut host = NativePlayHost::with_mode(PlayMode::Headless);
    activate(&mut host, temp.path());
    host.send_play_message(PING_KIND, 1.into()).unwrap();
    host.active.as_mut().unwrap().fail_cleanup_once_for_test();
    let failure = host.stop().unwrap_err();
    assert_eq!(
        failure.downcast_ref::<BuildFailure>().unwrap().code,
        "process.cleanup"
    );
    assert!(host.active.is_some());
    host.stop().unwrap();
    assert!(host.active.is_none());
}

struct BlockedOutput {
    started: Option<std::sync::mpsc::SyncSender<()>>,
    release: std::sync::mpsc::Receiver<()>,
    resumed: std::sync::mpsc::SyncSender<bool>,
}

impl Write for BlockedOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if let Some(started) = self.started.take() {
            started.send(()).unwrap();
            let released = self.release.recv_timeout(Duration::from_secs(30)).is_ok();
            let _ = self.resumed.try_send(released);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn stop_and_restart_keep_exchanging_frames_with_the_same_blocked_launcher() {
    let temp = tempfile::tempdir().unwrap();
    let (started, entered) = std::sync::mpsc::sync_channel(1);
    let (release, wait) = std::sync::mpsc::sync_channel(1);
    let (resumed, completed) = std::sync::mpsc::sync_channel(1);
    let output = channel::OutputRelay::isolated(BlockedOutput {
        started: Some(started),
        release: wait,
        resumed,
    });
    let mut host = NativePlayHost::with_mode(PlayMode::Headless);
    for number in 1..=3 {
        activate_with_output(&mut host, temp.path(), output.clone());
        let id = host.send_play_message(PING_KIND, number.into()).unwrap();
        if number == 1 {
            entered.recv_timeout(TIMEOUT).unwrap();
        }
        assert_eq!(receive(&mut host), (READY_KIND.into(), 0, Value::Null));
        assert_eq!(receive(&mut host), (PING_KIND.into(), id, number.into()));
        host.stop().unwrap();
    }
    release.send(()).unwrap();
    assert!(
        completed.recv_timeout(TIMEOUT).unwrap(),
        "writer timed out before release"
    );
}
