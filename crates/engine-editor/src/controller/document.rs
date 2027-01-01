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
            if self.document.replace(candidate).is_some() {
                self.host.discard_play_messages();
            }
            self.manifest = Some(manifest.as_ref().to_path_buf());
            self.features_project_opened();
            self.selection.0 = self
                .document
                .as_ref()
                .and_then(|d| d.snapshot().entities.first().map(|e| e.id.clone()))
                .into_iter()
                .collect();
            Ok(())
        })();
        self.finish("Project opened", result)
    }

    /// Reads the open project from disk again, as [`open`](Self::open) does.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::NoProject`] when nothing is open, and otherwise
    /// fails as [`open`](Self::open) does. `NoProject` is returned without being
    /// recorded in the status or log.
    pub fn reload(&mut self, discard_unsaved: bool) -> Result<()> {
        let path = self.manifest.clone().ok_or(EditorError::NoProject)?;
        self.open(path, discard_unsaved)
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
