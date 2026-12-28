use std::any::{Any, TypeId};

use engine_core::Result;
use engine_editor::{EditorController, PlayHost, PlayStatus};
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

#[test]
fn a_host_adds_an_optional_capability_and_other_hosts_stay_unchanged() {
    let mut plain = EditorController::new(Box::new(Plain));
    assert!(plain.host_capability::<Pauses>().is_none());

    let mut pausing = EditorController::new(Box::new(Pausing::default()));
    pausing.host_capability::<Pauses>().unwrap().requested += 1;
    assert_eq!(pausing.host_capability::<Pauses>().unwrap().requested, 1);
    assert!(pausing.host_capability::<String>().is_none());
}
