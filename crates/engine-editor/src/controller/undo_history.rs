//! Undo and redo of scene edits.
use super::EditorController;
use engine_core::Result;

impl EditorController {
    /// Reverts the latest edit.
    ///
    /// # Errors
    ///
    /// Returns [`crate::EditorError::NoProject`] when nothing is open,
    /// [`crate::EditorError::Lightmap`] while a lightmap task writes the project and
    /// until it has been read again, or the document's
    /// failure to undo, such as an empty history.
    pub fn undo(&mut self) -> Result<()> {
        let result = self.document_mut().and_then(|document| {
            let revision = document.revision().to_owned();
            document.undo(&revision).map(|_| ()).map_err(Into::into)
        });
        self.finish("Undo applied", result)
    }

    /// Reapplies the latest undone edit.
    ///
    /// # Errors
    ///
    /// Returns [`crate::EditorError::NoProject`] when nothing is open,
    /// [`crate::EditorError::Lightmap`] while a lightmap task writes the project and
    /// until it has been read again, or the document's
    /// failure to redo, such as an empty history.
    pub fn redo(&mut self) -> Result<()> {
        let result = self.document_mut().and_then(|document| {
            let revision = document.revision().to_owned();
            document.redo(&revision).map(|_| ()).map_err(Into::into)
        });
        self.finish("Redo applied", result)
    }
}
