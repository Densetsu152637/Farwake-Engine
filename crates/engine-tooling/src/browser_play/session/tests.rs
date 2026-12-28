use super::*;
use std::path::Path;

fn session(root: &Path) -> Session {
    Session::stopped(ProjectSource {
        manifest: root.join("missing.json"),
        saves: root.join("saves"),
        configure: |_| Ok(()),
    })
}

fn control(epoch: u64, action: Action) -> Api {
    Api::Control(Control { epoch, action })
}

#[test]
fn reload_and_play_after_stop_get_fresh_handler_registrations() {
    use crate::browser_play::launcher_tests::{prepare, start, wait_for};
    // Isolate the game's real, process-wide handler registry from editor tests.
    if let Some(ready) = std::env::var_os("ENGINE_GENERATION_READY_FILE") {
        start(Path::new(&ready));
        registration_attempts(Path::new(&ready).parent().unwrap());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let mut child = prepare(
        dir.path(),
        "browser_play::session::tests::reload_and_play_after_stop_get_fresh_handler_registrations",
    );
    let _launcher = child.start_with_lifetime_pipe().unwrap();
    assert!(wait_for(|| child.try_wait().unwrap().is_some()));
    assert!(child.stop().unwrap().success);
}

fn registration_attempts(root: &Path) {
    use crate::runtime_entry::play_channel::{ChannelError, register};
    use engine_core::{EngineApp, Error};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static RELEASED: AtomicUsize = AtomicUsize::new(0);
    struct Capture;
    impl Drop for Capture {
        fn drop(&mut self) {
            RELEASED.fetch_add(1, Ordering::Relaxed);
        }
    }
    fn configure(_: &mut EngineApp) -> engine_core::Result<()> {
        let capture = Capture;
        register(
            "game.add",
            Box::new(move |_, body| {
                let _keep_alive = &capture;
                body.as_u64()
                    .map(|n| (n + 1).into())
                    .ok_or_else(|| "a number".into())
            }),
        )
        .map_err(|e| Error::msg(e.to_string()))?;
        assert_eq!(
            register("game.add", Box::new(|_, body| Ok(body))),
            Err(ChannelError::Taken)
        );
        Ok(())
    }
    let mut session = session(root);
    std::fs::write(&session.source.manifest,
        r#"{"schema":1,"name":"browser","startup_scene":"main.scene.json","assets":[],"inputActions":{}}"#).unwrap();
    std::fs::write(
        root.join("main.scene.json"),
        r#"{"schema":1,"scene_id":"scene:main","entities":[]}"#,
    )
    .unwrap();
    std::fs::create_dir(&session.source.saves).unwrap();
    session.source.configure = configure;
    drop(session.source.load_runtime().unwrap());
    // Exercise the real restart commands but deliberately fail before GPU setup.
    session.source.configure = |app| {
        configure(app)?;
        Err(Error::msg("stop before graphics"))
    };
    for (attempt, action) in [(2, Action::Reload), (3, Action::Play)] {
        session.control(Action::Stop).unwrap();
        assert_eq!(
            session.control(action).unwrap_err().to_string(),
            "stop before graphics"
        );
        assert_eq!(RELEASED.load(Ordering::Relaxed), attempt);
    }
    // A registration outside the browser attempt belongs to its original caller.
    register("game.add", Box::new(|_, body| Ok(body))).unwrap();
    session.source.configure = configure;
    drop(session.source.load_runtime().unwrap());
    assert_eq!(RELEASED.load(Ordering::Relaxed), 4);
    assert_eq!(
        register("game.add", Box::new(|_, body| Ok(body))),
        Err(ChannelError::Taken)
    );
}

#[test]
fn only_one_controller_can_end_a_session_and_stale_commands_are_ignored() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session(dir.path());
    session.handle("alice", control(1, Action::End));
    assert!(!session.ended());
    session.handle("alice", Api::Status);
    session.handle("bob", Api::Status);
    session.handle("bob", control(1, Action::End));
    assert!(!session.ended());
    session.handle("alice", control(1, Action::Stop));
    assert_eq!(session.status.epoch, 2);
    session.handle("alice", control(1, Action::End));
    assert!(!session.ended());
    session.handle("alice", control(2, Action::End));
    assert!(session.ended());
}

#[test]
fn disconnect_releases_controller_and_invalidates_the_previous_epoch() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session(dir.path());
    session.handle("alice", Api::Status);
    session.advance(session.last_request + LEASE);
    session.handle("bob", Api::Status);
    session.handle("alice", control(2, Action::End));
    session.handle("bob", control(1, Action::End));
    assert!(!session.ended());
    session.handle("bob", control(2, Action::End));
    assert!(session.ended());
}

#[test]
fn failed_reload_removes_previous_frame_and_keeps_end_session_available() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session(dir.path());
    session.handle("alice", Api::Status);
    session.status.details.active_scripts = 1;
    session.status.details.ticks = 45;
    session.pixels = Some(Rc::new(vec![10, 20, 30, 255]));
    session.handle("alice", control(1, Action::Reload));
    assert!(matches!(session.status.state, State::Error));
    assert_eq!(session.status.details.active_scripts, 0);
    assert!(session.pixels.is_none());
    session.handle("alice", control(session.status.epoch, Action::Stop));
    assert_eq!(session.status.details.ticks, 45);
    session.handle("alice", control(session.status.epoch, Action::End));
    assert!(session.ended());
}

#[test]
fn only_fresh_input_in_a_playing_epoch_is_acknowledged() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session(dir.path());
    session.handle("alice", Api::Status);
    let input = |epoch, sequence| {
        Api::parse("/v1/input", format!(
        r#"{{"epoch":{epoch},"sequence":{sequence},"focused":true,"events":[{{"type":"down","token":"Key:Right"}}],"pointer":null}}"#
    ).as_bytes()).unwrap()
    };
    session.handle("alice", input(1, 5));
    assert_eq!(session.status.sequence, 0);
    session.status.state = State::Playing;
    session.handle("alice", input(1, 5));
    session.handle("alice", input(1, 4));
    session.handle("alice", input(2, 6));
    assert_eq!(session.status.sequence, 5);
    session.handle("alice", control(1, Action::Stop));
    session.handle("alice", input(1, 7));
    assert_eq!(session.status.sequence, 0);
}

#[test]
fn a_slow_frame_consumer_cannot_queue_old_frames() {
    let dir = tempfile::tempdir().unwrap();
    let mut session = session(dir.path());
    let frame = || Frame { after: 0, epoch: 1 };
    session.status.frame = 1;
    session.pixels = Some(Rc::new(vec![10, 20, 30, 255]));
    let now = session.next_send;
    let pending = session.latest_frame(frame(), now);
    session.status.frame = 2;
    session.pixels = Some(Rc::new(vec![40, 50, 60, 255]));
    session.latest_frame(frame(), now + FRAME);
    assert_eq!(session.next_send, now + FRAME);
    drop(pending);
    let second = session.latest_frame(frame(), now + FRAME);
    assert_eq!(session.next_send, now + FRAME * 2);
    drop(second);
}
