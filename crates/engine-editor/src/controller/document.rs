//! The open project: opening, reading it again, edits and closing.
use super::EditorController;
use crate::EditorError;
use engine_core::Result;
use engine_project::{EditOperation, SceneDocument};
use std::path::Path;

impl EditorController {
    /// The open scene document.
    #[must_use]
    pub fn document(&self) -> Option<&SceneDocument> {
        self.document.as_ref()
    }

    /// The manifest path of the open project.
    #[must_use]
    pub fn manifest(&self) -> Option<&Path> {
        self.manifest.as_deref()
    }

    /// Whether the open document has unsaved edits.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.document.as_ref().is_some_and(SceneDocument::is_dirty)
    }

    /// Opens the project at `manifest`, stopping any play session, and selects
    /// its first entity.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::Unsaved`] when there are unsaved edits and
    /// `discard_unsaved` is false, [`EditorError::Lightmap`] while a lightmap
    /// task writes the project or it is read again, the failure to load the
    /// project, or the host's failure to stop the game. The current document is
    /// kept.
    pub fn open(&mut self, manifest: impl AsRef<Path>, discard_unsaved: bool) -> Result<()> {
        let result = (|| -> Result<()> {
            self.refuse_replace()?;
            if self.is_dirty() && !discard_unsaved {
                return Err(EditorError::Unsaved(
                    "unsaved edits: save or explicitly discard before opening another project",
                )
                .into());
            }
            let candidate = SceneDocument::load(manifest.as_ref())?;
            if self.is_playing() {
                self.stop()?;
            }
            self.document = Some(candidate);
            self.manifest = Some(manifest.as_ref().to_path_buf());
            self.features_project_opened();
            self.selection = self
                .document
                .as_ref()
                .and_then(|d| d.snapshot().entities.first().map(|e| e.id.clone()))
                .into_iter()
                .collect();
            Ok(())
        })();
        self.finish("Project opened", result)
    }

    /// Prepare a replacement without stopping the running game. Activation
    /// happens at poll after readiness and successful previous-game teardown.
    ///
    /// # Errors
    ///
    /// Returns the host's failure to accept the replacement.
    fn reload(&mut self, project: Project) -> Result<()>;
    /// Discard only the pending candidate; retain the previous game.
    ///
    /// # Errors
    ///
    /// Returns the host's failure to discard the candidate; the controller then
    /// still treats the reload as pending.
    fn cancel_reload(&mut self) -> Result<()>;
    /// Stops the game and discards any pending candidate.
    ///
    /// # Errors
    ///
    /// Returns the host's failure to release the generation; the controller then
    /// stays in play mode.
    fn stop(&mut self) -> Result<()>;
    /// Reports the current state of the build or game.
    ///
    /// # Errors
    ///
    /// Returns the host's failure to determine that state.
    fn poll(&mut self) -> Result<PlayStatus>;
    /// Whether this host can bake lightmaps. A host that says no gets none of the calls below, and
    /// the editor does not show the action.
    fn offers_lightmaps(&self) -> bool {
        false
    }

    /// Applies one edit to the scene if it is still at `expected_revision`.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::NoProject`] when nothing is open,
    /// [`EditorError::Lightmap`] while a lightmap task writes the project and
    /// until it has been read again, or the document's
    /// rejection of a stale revision or invalid edit.
    pub fn apply(&mut self, operation: EditOperation, expected_revision: &str) -> Result<()> {
        let result = self.document_mut().and_then(|document| {
            document
                .apply(operation, expected_revision)
                .map(|_| ())
                .map_err(Into::into)
        });
        self.finish("Scene edit applied", result)
    }

    /// Protects unsaved content before a native window closes.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::Unsaved`] when there are unsaved edits and
    /// `discard_unsaved` is false, [`EditorError::Lightmap`] while a lightmap
    /// task writes the project or it is read again, or the host's failure to stop
    /// the game.
    pub fn close(&mut self, discard_unsaved: bool) -> Result<()> {
        let result = (|| -> Result<()> {
            self.refuse_replace()?;
            if self.is_dirty() && !discard_unsaved {
                return Err(EditorError::Unsaved(
                    "unsaved edits: save or explicitly discard before closing",
                )
                .into());
            }
            self.stop()
        })();
        self.finish("Editor closed", result)
    }

    /// Register a graph through the same write guard as scene edits.
    pub(crate) fn create_behavior_tree(&mut self, name: &str) -> Result<()> {
        self.document_mut()?.create_behavior_tree(name)?;
        Ok(())
    }

    /// The document for an edit, a save or play. Refused while a lightmap task writes the scene file,
    /// and until the project has been read again after that.
    pub(super) fn document_mut(&mut self) -> Result<&mut SceneDocument> {
        self.refuse_changes()?;
        Ok(self.document.as_mut().ok_or(EditorError::NoProject)?)
    }
}
