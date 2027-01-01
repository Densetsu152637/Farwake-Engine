//! Saving the scene without overwriting what another program changed.
use super::EditorController;
use crate::EditorError;
use engine_core::Result;
use engine_project::SceneDocument;

impl EditorController {
    /// Writes the scene to disk, unless another program changed the project after it was read here.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::ChangedOnDisk`] when another program changed the scene
    /// or the manifest, [`EditorError::NoProject`] when nothing is open,
    /// [`EditorError::Lightmap`] while a lightmap task writes the project and
    /// until it has been read again, or the document's
    /// failure to save.
    pub fn save(&mut self) -> Result<()> {
        self.write_scene("Scene saved", SceneDocument::save)
    }

    /// Writes the scene to disk and replaces the change that the last refused save found. For the
    /// answer to [`EditorError::ChangedOnDisk`], after the user has confirmed it;
    /// [`reload`](Self::reload) is the other answer.
    ///
    /// # Errors
    ///
    /// As [`save`](Self::save), with [`EditorError::ChangedOnDisk`] when another program changed a
    /// file again after the refused save: the user must then be asked again.
    pub fn save_over_changes(&mut self) -> Result<()> {
        self.write_scene(
            "Scene saved over the change of another program",
            SceneDocument::save_over_changes,
        )
    }

    fn write_scene(
        &mut self,
        success: &str,
        write: fn(&mut SceneDocument, &str) -> engine_project::Result<String>,
    ) -> Result<()> {
        let result = self.document_mut().and_then(|document| {
            let revision = document.revision().to_owned();
            write(document, &revision).map(|_| ()).map_err(save_error)
        });
        if result.is_ok() {
            self.features_scene_saved();
        }
        self.finish(success, result)
    }
}

/// The failure of a save, with the type of the editor when the user can choose how to go on.
fn save_error(error: engine_project::Error) -> engine_core::Error {
    let first = error.diagnostics.first();
    match first.filter(|found| found.code == SceneDocument::CHANGED_ON_DISK) {
        Some(found) => EditorError::ChangedOnDisk {
            file: found.file.clone(),
        }
        .into(),
        None => error.into(),
    }
}
