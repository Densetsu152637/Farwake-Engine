//! The extension points, used from a module of their own.
use super::*;

/// A feature as a later module would add it: its state, its hooks and its operation.
mod visit_counter {
    use super::super::{EditorController, features::EditorFeature};

    #[derive(Default)]
    pub(super) struct Visits {
        pub(super) count: u32,
        pub(super) projects: u32,
        pub(super) saves: u32,
        pub(super) locked: bool,
    }

    impl EditorFeature for Visits {
        fn project_opened(&mut self) {
            self.projects += 1;
        }
        fn scene_saved(&mut self) {
            self.saves += 1;
        }
        fn refuse_changes(&self) -> engine_core::Result<()> {
            if self.locked {
                return Err(crate::EditorError::Unavailable("locked by the visit counter").into());
            }
            Ok(())
        }
    }

    impl EditorController {
        pub(super) fn visit(&mut self) {
            self.feature_mut::<Visits>().count += 1;
        }
    }
}

struct Idle;
impl PlayHost for Idle {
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

#[test]
fn a_feature_of_its_own_module_keeps_state_and_hears_about_the_document() {
    let directory = tempfile::tempdir().unwrap();
    let manifest = directory.path().join("project.json");
    std::fs::write(
        &manifest,
        r#"{"schema":1,"name":"feature","startup_scene":"main.json","assets":[]}"#,
    )
    .unwrap();
    std::fs::write(
        directory.path().join("main.json"),
        r#"{"schema":1,"scene_id":"scene:main","entities":[]}"#,
    )
    .unwrap();
    let mut editor = EditorController::new(Box::new(Idle));
    editor.visit();
    editor.visit();
    editor.open(&manifest, false).unwrap();
    editor.save().unwrap();
    let visits = editor.feature_mut::<visit_counter::Visits>();
    assert_eq!((visits.count, visits.projects, visits.saves), (2, 1, 1));
    visits.locked = true;
    let error = editor.save().unwrap_err();
    assert_eq!(error.to_string(), "locked by the visit counter");
    assert!(editor.play().is_err());
    assert!(!editor.is_playing());
}
