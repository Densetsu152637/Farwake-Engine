//! Which entities of the open scene are selected.
use super::EditorController;
use crate::EditorError;
use engine_core::Result;

/// Selected entity IDs in selection order; the last is the active entity.
#[derive(Default)]
pub(super) struct Selection(pub(super) Vec<String>);

impl EditorController {
    /// The active entity: the most recently selected one.
    #[must_use]
    pub fn selected(&self) -> Option<&str> {
        self.selection.0.last().map(String::as_str)
    }

    /// Every selected entity in selection order (the last is active).
    #[must_use]
    pub fn selection(&self) -> &[String] {
        &self.selection.0
    }

    /// Whether `id` is selected.
    #[must_use]
    pub fn is_selected(&self, id: &str) -> bool {
        self.selection.0.iter().any(|selected| selected == id)
    }

    /// Makes `id` the only selected entity, or clears the selection.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::UnknownEntity`] when the open scene has no such
    /// entity, or no scene is open; the selection is unchanged.
    pub fn select(&mut self, id: Option<String>) -> Result<()> {
        self.select_many(id.into_iter().collect())
    }

    /// Replaces the selection. Duplicates collapse (keeping the last position);
    /// the last entry becomes the active entity. Unknown IDs are rejected and
    /// leave the selection unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::UnknownEntity`] for the first ID that is not an
    /// entity of the open scene.
    pub fn select_many(&mut self, ids: Vec<String>) -> Result<()> {
        for id in &ids {
            if !self.has_entity(id) {
                return Err(EditorError::UnknownEntity { id: id.clone() }.into());
            }
        }
        let mut selection: Vec<String> = Vec::with_capacity(ids.len());
        for id in ids {
            selection.retain(|existing| existing != &id);
            selection.push(id);
        }
        self.selection.0 = selection;
        Ok(())
    }

    /// Adds `id` if absent (making it active) or removes it if present.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::UnknownEntity`] when `id` is being added and is not
    /// an entity of the open scene.
    pub fn toggle_selection(&mut self, id: &str) -> Result<()> {
        let mut selection = self.selection.0.clone();
        if let Some(index) = selection.iter().position(|existing| existing == id) {
            selection.remove(index);
        } else {
            selection.push(id.to_owned());
        }
        self.select_many(selection)
    }

    /// Adds `id` to the selection and makes it active.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::UnknownEntity`] when `id` is not an entity of the
    /// open scene.
    pub fn extend_selection(&mut self, id: &str) -> Result<()> {
        let mut selection = self.selection.0.clone();
        selection.push(id.to_owned());
        self.select_many(selection)
    }

    fn has_entity(&self, id: &str) -> bool {
        self.document
            .as_ref()
            .is_some_and(|d| d.snapshot().entities.iter().any(|e| e.id == id))
    }

    pub(super) fn prune_selection(&mut self) {
        let Some(document) = &self.document else {
            self.selection.0.clear();
            return;
        };
        let entities = &document.snapshot().entities;
        self.selection
            .0
            .retain(|id| entities.iter().any(|entity| &entity.id == id));
    }
}
