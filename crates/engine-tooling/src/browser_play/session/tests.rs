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
