use std::any::{Any, TypeId};

use engine_core::Result;
use engine_editor::{
    EditorController, EditorFeature, PlayHost, PlayMessage, PlayRequestId, PlayStatus,
};
use engine_project::Project;

/// A capability that `PlayHost` does not know about.
#[derive(Default)]
struct Pauses {
    requested: u32,
}

/// A host of before the capability: it implements the required methods only.
struct Plain;
impl PlayHost for Plain {
    fn start(&mut self, _: Project) -> Result<()> {
        Ok(())
    }
    fn reload(&mut self, _: Project) -> Result<()> {
        Ok(())
    }
    fn cancel_reload(&mut self) -> Result<()> {
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        Ok(())
    }
    fn poll(&mut self) -> Result<PlayStatus> {
        Ok(PlayStatus::Running)
    }
}

#[derive(Default)]
struct Pausing(Pauses);
impl PlayHost for Pausing {
    fn start(&mut self, _: Project) -> Result<()> {
        Ok(())
    }
    fn reload(&mut self, _: Project) -> Result<()> {
        Ok(())
    }
    fn cancel_reload(&mut self) -> Result<()> {
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        Ok(())
    }
    fn poll(&mut self) -> Result<PlayStatus> {
        Ok(PlayStatus::Running)
    }
    fn capability(&mut self, kind: TypeId) -> Option<&mut dyn Any> {
        (kind == TypeId::of::<Pauses>()).then_some(&mut self.0 as &mut dyn Any)
    }
}

/// A host with a play channel that keeps what it is asked to send.
#[derive(Default)]
struct Talking {
    heard: Vec<String>,
    sent: u64,
}
impl PlayHost for Talking {
    fn start(&mut self, _: Project) -> Result<()> {
        Ok(())
    }
    fn reload(&mut self, _: Project) -> Result<()> {
        self.heard.push("reload called".into());
        Ok(())
    }
    fn cancel_reload(&mut self) -> Result<()> {
        Ok(())
    }
    fn stop(&mut self) -> Result<()> {
        Ok(())
    }
    fn poll(&mut self) -> Result<PlayStatus> {
        Ok(PlayStatus::Running)
    }
    fn offers_play_channel(&self) -> bool {
        true
    }
    fn send_play_message(&mut self, kind: &str, _: serde_json::Value) -> Result<u64> {
        self.heard.push(kind.to_owned());
        self.sent += 1;
        Ok(self.sent)
    }
    fn receive_play_message(&mut self) -> Result<Option<(String, u64, serde_json::Value)>> {
        Ok(self.heard.pop().map(|kind| (kind, self.sent, true.into())))
    }
}

#[test]
fn the_editor_reaches_a_play_channel_only_through_a_host_that_offers_it() {
    let mut plain = EditorController::new(Box::new(Plain));
    assert!(!plain.offers_play_channel());
    assert!(plain.send_play_message("game.go", 1.into()).is_err());
    assert!(plain.listen_play_messages("game.event").is_err());
    assert_eq!(plain.receive_play_message().unwrap(), None);

    let mut talking = EditorController::new(Box::new(Talking::default()));
    assert!(talking.offers_play_channel());
    assert_eq!(talking.send_play_message("game.go", 1.into()).unwrap(), 1);
    assert_eq!(
        talking.receive_play_message().unwrap(),
        Some(("game.go".into(), 1, true.into()))
    );
}

#[derive(Default)]
struct Pending(Option<PlayRequestId>);
impl EditorFeature for Pending {
    fn project_opened(&mut self) {
        self.0 = None;
    }
    fn refuse_changes(&self) -> Result<()> {
        if self.0.is_some() {
            return Err(engine_core::Error::msg("pending request"));
        }
        Ok(())
    }
}

fn project() -> (tempfile::TempDir, std::path::PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let manifest = temp.path().join("project.json");
    std::fs::write(
        &manifest,
        r#"{"schema":1,"name":"feature","startup_scene":"main.json","assets":[]}"#,
    )
    .unwrap();
    std::fs::write(
        temp.path().join("main.json"),
        r#"{"schema":1,"scene_id":"scene:main","entities":[]}"#,
    )
    .unwrap();
    (temp, manifest)
}

#[test]
fn an_external_feature_can_match_a_reply_and_clear_pending_requests_on_project_change() {
    let mut editor = EditorController::new(Box::new(Talking::default()));
    let id = editor.send_play_message("game.go", 1.into()).unwrap();
    editor.feature_mut::<Pending>().0 = Some(id);
    let reply: PlayMessage = editor.receive_play_message().unwrap().unwrap();
    assert_eq!(editor.feature_mut::<Pending>().0, Some(reply.1));
    let (_temp, manifest) = project();
    editor.open(&manifest, false).unwrap();
    assert_eq!(editor.feature_mut::<Pending>().0, None);
}

#[test]
fn a_feature_can_veto_a_running_reload_before_the_host_is_called() {
    let (_temp, manifest) = project();
    let mut editor = EditorController::new(Box::new(Talking::default()));
    editor.open(&manifest, false).unwrap();
    editor.play().unwrap();
    editor.poll().unwrap();
    editor.feature_mut::<Pending>().0 = Some(1);
    assert_eq!(
        editor.reload_play().unwrap_err().to_string(),
        "pending request"
    );
    assert_eq!(editor.receive_play_message().unwrap(), None);
    assert!(editor.is_playing());
    assert!(!editor.is_reloading_play());
    editor.feature_mut::<Pending>().0 = None;
    editor.reload_play().unwrap();
    assert_eq!(
        editor.receive_play_message().unwrap().unwrap().0,
        "reload called"
    );
    editor.stop().unwrap();
}

#[test]
fn a_host_adds_an_optional_capability_and_other_hosts_stay_unchanged() {
    let mut plain = EditorController::new(Box::new(Plain));
    assert!(plain.host_capability::<Pauses>().is_none());

    let mut pausing = EditorController::new(Box::new(Pausing::default()));
    pausing.host_capability::<Pauses>().unwrap().requested += 1;
    assert_eq!(pausing.host_capability::<Pauses>().unwrap().requested, 1);
    assert!(pausing.host_capability::<String>().is_none());
}
