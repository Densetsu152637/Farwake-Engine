use super::components::check_components;
use super::*;

pub(super) fn identifier(s: &str) -> bool {
    !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control)
}
pub(super) fn finite<const N: usize>(values: [f32; N]) -> bool {
    values.iter().all(|v| v.is_finite())
}
pub(super) fn rectangle(r: [u32; 4]) -> bool {
    r[2] > 0
        && r[3] > 0
        && r[0].checked_add(r[2]).is_some_and(|n| n <= 8192)
        && r[1].checked_add(r[3]).is_some_and(|n| n <= 8192)
}
impl Scene {
    /// Checks the scene's own rules; asset references are checked by [`Project::validate_scene`].
    ///
    /// # Errors
    ///
    /// `project.schema.unsupported`, `scene.invalid`, `scene.entity.id.duplicate`,
    /// `scene.component.invalid`, `scene.camera.multiple`, `scene.camera.follow` or
    /// `scene.parent.invalid`, or the diagnostic of a component's own validator.
    pub fn validate(&self) -> Result<()> {
        if self.schema != 1 {
            return Err(Error::new(
                "project.schema.unsupported",
                "Only scene schema 1 is supported",
            ));
        }
        if !identifier(&self.id) || self.entities.len() > 65536 {
            return Err(Error::new(
                "scene.invalid",
                "Invalid scene ID or entity capacity exceeded",
            ));
        }
        let mut ids = BTreeSet::new();
        let mut cameras = 0;
        for entity in &self.entities {
            if !identifier(&entity.id) || !identifier(&entity.name) || !ids.insert(&entity.id) {
                return Err(Error::new(
                    "scene.entity.id.duplicate",
                    "Invalid or duplicate persistent entity ID/name",
                )
                .at(&self.source, &entity.id));
            }
            check_components(self, entity)?;
            cameras += i32::from(entity.components.camera_2d.is_some());
        }
        if cameras > 1 {
            return Err(Error::new(
                "scene.camera.multiple",
                "At most one Camera2D is supported",
            ));
        }
        self.validate_parents()?;
        Ok(())
    }
    /// The `scene.component.invalid` diagnostic of `entity`.
    pub(crate) fn component_error(&self, entity: &SceneEntity, message: &str) -> Error {
        Error::new("scene.component.invalid", message).at(&self.source, &entity.id)
    }

    /// Parent chains and camera follow targets.
    fn validate_parents(&self) -> Result<()> {
        for e in &self.entities {
            let mut current = e;
            let mut visited = BTreeSet::new();
            while let Some(parent) = &current.parent {
                if current.components.transform.is_none()
                    || !visited.insert(&current.id)
                    || visited.len() > 256
                {
                    return Err(Error::new(
                        "scene.parent.invalid",
                        "Parent cycle, missing transform or hierarchy too deep",
                    ));
                }
                current = self
                    .entities
                    .iter()
                    .find(|e| &e.id == parent && e.components.transform.is_some())
                    .ok_or_else(|| {
                        Error::new("scene.parent.invalid", "Parent requires transformed entity")
                    })?;
            }
            if let Some(follow) = e
                .components
                .camera_2d
                .as_ref()
                .and_then(|c| c.follow.as_ref())
                && !self
                    .entities
                    .iter()
                    .any(|t| &t.id == follow && t.components.transform.is_some())
            {
                return Err(Error::new(
                    "scene.camera.follow",
                    "Camera follow requires a transformed entity",
                ));
            }
        }
        Ok(())
    }
    /// A BLAKE3 hex digest of the scene's serialized form.
    ///
    /// # Panics
    ///
    /// When the scene does not serialize to JSON.
    #[allow(clippy::expect_used)] // Invariant: a `Scene` always serializes to JSON.
    pub fn revision(&self) -> String {
        blake3::hash(&serde_json::to_vec(self).expect("validated scene serialization"))
            .to_hex()
            .to_string()
    }
}
