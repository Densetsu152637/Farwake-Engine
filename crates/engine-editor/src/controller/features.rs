//! The extension point of the controller. A feature keeps its state and operations in its own
//! module under `controller/`: it implements [`EditorFeature`] for its state, adds its methods in
//! an `impl EditorController` block of that module and reaches the state through
//! [`EditorController::feature_mut`]. No other feature's file changes.
use super::EditorController;
use engine_core::Result;
use std::any::Any;

/// The state of one feature, and what it has to hear about the document. Every method has a default
/// that does nothing.
pub(crate) trait EditorFeature: Any {
    /// Another project was opened: drop what belongs to the former one.
    fn project_opened(&mut self) {}
    /// The scene was written to disk.
    fn scene_saved(&mut self) {}
    /// Refuses to open another project or to close the editor.
    ///
    /// # Errors
    ///
    /// Returns why the document cannot be replaced now.
    fn refuse_replace(&self) -> Result<()> {
        Ok(())
    }
    /// Refuses to edit, save or play the document.
    ///
    /// # Errors
    ///
    /// Returns why the document must not change now.
    fn refuse_changes(&self) -> Result<()> {
        Ok(())
    }
}

/// The features that were added on first use.
#[derive(Default)]
pub(super) struct Features(Vec<Box<dyn EditorFeature>>);

impl EditorController {
    /// The state of the feature `F`, created with its default on first use. From then on the
    /// controller calls its hooks.
    // For the modules of later features; only the tests use it so far.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn feature_mut<F: EditorFeature + Default>(&mut self) -> &mut F {
        let found = self.features.0.iter().position(|feature| {
            let feature: &dyn Any = feature.as_ref();
            feature.is::<F>()
        });
        let index = found.unwrap_or_else(|| {
            self.features.0.push(Box::new(F::default()));
            self.features.0.len() - 1
        });
        let feature: &mut dyn Any = self.features.0[index].as_mut();
        match feature.downcast_mut::<F>() {
            Some(feature) => feature,
            None => unreachable!("the slot was chosen by this type"),
        }
    }

    fn all_features(&self) -> impl Iterator<Item = &dyn EditorFeature> {
        std::iter::once(&self.lightmaps as &dyn EditorFeature).chain(
            self.features
                .0
                .iter()
                .map(|f| f.as_ref() as &dyn EditorFeature),
        )
    }

    fn all_features_mut(&mut self) -> impl Iterator<Item = &mut dyn EditorFeature> {
        std::iter::once(&mut self.lightmaps as &mut dyn EditorFeature).chain(
            self.features
                .0
                .iter_mut()
                .map(|f| f.as_mut() as &mut dyn EditorFeature),
        )
    }

    pub(super) fn features_project_opened(&mut self) {
        self.all_features_mut()
            .for_each(|feature| feature.project_opened());
    }

    pub(super) fn features_scene_saved(&mut self) {
        self.all_features_mut()
            .for_each(|feature| feature.scene_saved());
    }

    pub(super) fn refuse_replace(&self) -> Result<()> {
        self.all_features()
            .try_for_each(EditorFeature::refuse_replace)
    }

    pub(super) fn refuse_changes(&self) -> Result<()> {
        self.all_features()
            .try_for_each(EditorFeature::refuse_changes)
    }
}
