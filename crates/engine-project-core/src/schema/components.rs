use super::docs::ComponentDoc;
use super::{Scene, SceneEntity};
use crate::Result;
use bevy_ecs::prelude::{Component, EntityWorldMut};
use bevy_ecs::world::EntityRef;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::LazyLock};

mod camera_2d;
mod camera_3d;
mod collider_2d;
mod events;
mod fog_volume;
mod hiz_occluder;
mod lightmap;
mod lights;
mod material;
mod mesh;
mod mesh_lods;
mod particles;
mod post;
mod raytracing;
mod script;
mod sprite;
mod transform;

pub use camera_2d::Camera2D;
pub use collider_2d::Collider2D;
pub use mesh::MeshRenderer;
pub use script::Script;
pub use sprite::SpriteRenderer;
pub use transform::Transform;

/// What a built-in component supplies besides its line in `register_components!`: its
/// documentation, its validation and how spawning treats it.
pub(crate) trait Authored: Component + Clone {
    /// Position in [`COMPONENT_NAMES`] and [`component_docs`](super::component_docs);
    /// components with equal ranks keep their registration order.
    const RANK: u16 = u16::MAX;
    /// Position among the checks of one entity, which decides the error that is reported
    /// for an entity with several; equal values keep their registration order.
    const ORDER: u16 = u16::MAX;
    /// Whether spawning an entity without the component removes it.
    const REMOVED_WHEN_ABSENT: bool = true;
    /// The component's documentation; its name is the registered one.
    fn doc() -> ComponentDoc;
    /// Checks one authored value and what the entity needs beside it.
    fn check(&self, scene: &Scene, entity: &SceneEntity) -> Result<()>;
}

type Check = fn(&Scene, &SceneEntity) -> Result<()>;

fn insert<T: Authored>(e: &mut EntityWorldMut<'_>, value: Option<&T>) {
    if let Some(value) = value {
        e.insert(value.clone());
    } else if T::REMOVED_WHEN_ABSENT {
        e.remove::<T>();
    }
}

fn check<T: Authored>(value: Option<&T>, scene: &Scene, entity: &SceneEntity) -> Result<()> {
    value.map_or(Ok(()), |value| value.check(scene, entity))
}

/// The names sorted by rank; an insertion sort, which is stable and runs at compile time.
const fn by_rank<const N: usize>(mut ranked: [(u16, &str); N]) -> [&str; N] {
    let mut i = 1;
    while i < N {
        let mut j = i;
        while j > 0 && ranked[j - 1].0 > ranked[j].0 {
            ranked.swap(j - 1, j);
            j -= 1;
        }
        i += 1;
    }
    let mut names = [""; N];
    let mut i = 0;
    while i < N {
        names[i] = ranked[i].1;
        i += 1;
    }
    names
}

/// Builds [`Components`] and every per-component list from one line per component:
/// `field "Name": Type = "field documentation";`. The type implements [`Authored`] in its own
/// module. The lines are in serialization order, around the `custom` map.
macro_rules! register_components {
    (
        before_custom {
            $($(#[$a:meta])* $f:ident $n:literal: $t:ty = $d:literal;)*
        }
        after_custom {
            $($(#[$b:meta])* $g:ident $m:literal: $u:ty = $e:literal;)*
        }
    ) => {
        /// The authored components of one scene entity. Every field is optional, and `custom`
        /// holds project-declared and feature components by namespaced name.
        #[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
        #[serde(deny_unknown_fields)]
        pub struct Components {
            $(
                $(#[$a])*
                #[doc = $d]
                #[serde(rename = $n, default, skip_serializing_if = "Option::is_none")]
                pub $f: Option<$t>,
            )*
            /// Components declared in the catalog, keyed by namespaced name.
            #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
            pub custom: BTreeMap<String, crate::catalog::CustomValue>,
            $(
                $(#[$b])*
                #[doc = $e]
                #[serde(rename = $m, default, skip_serializing_if = "Option::is_none")]
                pub $g: Option<$u>,
            )*
        }

        const COUNT: usize = [$($(#[$a])* $n,)* $($(#[$b])* $m,)*].len();

        /// The component keys of an entity's `components` object, in schema order.
        pub const COMPONENT_NAMES: [&str; COUNT] = by_rank([
            $($(#[$a])* (<$t as Authored>::RANK, $n),)*
            $($(#[$b])* (<$u as Authored>::RANK, $m),)*
        ]);

        /// The documentation of every registered component, in the order of
        /// [`COMPONENT_NAMES`].
        pub(super) fn docs() -> Vec<ComponentDoc> {
            let mut docs = vec![
                $($(#[$a])* (<$t as Authored>::RANK, <$t as Authored>::doc()),)*
                $($(#[$b])* (<$u as Authored>::RANK, <$u as Authored>::doc()),)*
            ];
            docs.sort_by_key(|(rank, _)| *rank);
            docs.into_iter().map(|(_, doc)| doc).collect()
        }

        static CHECKS: LazyLock<[(u16, Check); COUNT + 1]> = LazyLock::new(|| {
            let mut checks: [(u16, Check); COUNT + 1] = [
                // The stable sort keeps the shared prerequisite ahead of all three 2D checks.
                (SpriteRenderer::ORDER, transform::check_2d_requirement),
                $($(#[$a])* (<$t as Authored>::ORDER, |scene, entity| {
                    check(entity.components.$f.as_ref(), scene, entity)
                }),)*
                $($(#[$b])* (<$u as Authored>::ORDER, |scene, entity| {
                    check(entity.components.$g.as_ref(), scene, entity)
                }),)*
            ];
            checks.sort_by_key(|(order, _)| *order);
            checks
        });

        impl Components {
            /// Inserts every registered component on a spawned entity.
            pub(crate) fn insert_into(&self, e: &mut EntityWorldMut<'_>) {
                $($(#[$a])* insert(e, self.$f.as_ref());)*
                $($(#[$b])* insert(e, self.$g.as_ref());)*
            }

            /// The registered components of a live entity, beside its `custom` values.
            pub(crate) fn from_entity(
                e: &EntityRef<'_>,
                custom: BTreeMap<String, crate::catalog::CustomValue>,
            ) -> Self {
                Self {
                    $($(#[$a])* $f: e.get::<$t>().cloned(),)*
                    custom,
                    $($(#[$b])* $g: e.get::<$u>().cloned(),)*
                }
            }
        }
    };
}

register_components! {
    before_custom {
        camera3d "Camera3D": crate::rendering3d::Camera3D = "`Camera3D`: a 3D view; needs a `Transform`.";
        material "MeshMaterial": crate::rendering3d::MeshMaterial = "`MeshMaterial`: the surface parameters of the entity's mesh.";
    }
    after_custom {
        event_bindings "EventBindings": crate::events::EventBindings = "`EventBindings`: the events the entity reacts to.";
        transform "Transform": Transform = "`Transform`.";
        script "Script": Script = "`Script`.";
        mesh_renderer "MeshRenderer": MeshRenderer = "`MeshRenderer`.";
        mesh_lods "MeshLods": crate::rendering3d::MeshLods = "`MeshLods`: level-of-detail meshes; needs a `MeshRenderer`.";
        hiz_occluder "HiZOccluder": crate::rendering3d::HiZOccluder = "`HiZOccluder`: marks the mesh as an occluder; needs a `MeshRenderer`.";
        mesh_lightmap "MeshLightmap": crate::rendering3d::MeshLightmap = "`MeshLightmap`: baked lighting; needs a `MeshRenderer`.";
        lightmap_static "LightmapStatic": crate::rendering3d::LightmapStatic = "`LightmapStatic`: marks the mesh or light as static for lightmap baking; needs a `MeshRenderer` or a light.";
        sprite_renderer "SpriteRenderer": SpriteRenderer = "`SpriteRenderer`; needs a `Transform`.";
        camera_2d "Camera2D": Camera2D = "`Camera2D`.";
        collider_2d "Collider2D": Collider2D = "`Collider2D`; needs a `Transform`.";
        area_light "AreaLight": crate::lights::AreaLight = "`AreaLight`; needs a `Transform`.";
        directional_light "DirectionalLight": crate::lights::DirectionalLight = "`DirectionalLight`.";
        point_light "PointLight": crate::lights::PointLight = "`PointLight`; needs a `Transform`.";
        spot_light "SpotLight": crate::lights::SpotLight = "`SpotLight`; needs a `Transform`.";
        post_process "PostProcess": crate::post::PostProcess = "`PostProcess`: post-processing settings.";
        post_process_volume "PostProcessVolume": crate::post::PostProcessVolume = "`PostProcessVolume`: post settings for a region; a non-global one needs a `Transform`.";
        ray_tracing "RayTracing": crate::raytracing::RayTracing = "`RayTracing` settings.";
        particle_emitter "ParticleEmitter": crate::particles::ParticleEmitter = "`ParticleEmitter`; needs a `Transform`.";
        fog_volume "FogVolume": crate::rendering3d::FogVolume = "`FogVolume`; needs a `Transform`.";
        #[cfg(test)] registration_probe "RegistrationProbe": crate::services::registration_probe::Probe = "A component that only the tests of this crate register.";
    }
}

/// Runs the checks of every component `entity` carries.
pub(super) fn check_components(scene: &Scene, entity: &SceneEntity) -> Result<()> {
    CHECKS
        .iter()
        .try_for_each(|(_, check)| check(scene, entity))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn built_in_components_keep_their_name_order_and_document_order() {
        let built_in = [
            "Camera3D",
            "MeshMaterial",
            "EventBindings",
            "Transform",
            "Script",
            "MeshRenderer",
            "MeshLods",
            "HiZOccluder",
            "MeshLightmap",
            "SpriteRenderer",
            "Camera2D",
            "Collider2D",
            "DirectionalLight",
            "PointLight",
            "SpotLight",
            "AreaLight",
            "PostProcess",
            "PostProcessVolume",
            "RayTracing",
            "ParticleEmitter",
            "FogVolume",
            "LightmapStatic",
        ];
        assert_eq!(COMPONENT_NAMES[..built_in.len()], built_in);
        assert!(docs().iter().map(|d| d.name).eq(COMPONENT_NAMES));
    }

    #[test]
    fn flat_components_report_the_transform_then_sprite_camera_and_collider_errors() {
        let missing_transform = "SpriteRenderer and Collider2D require Transform";
        for (components, expected) in [
            (
                json!({"Collider2D": {"size": [1, 1]}, "Camera2D": {"version": 2}}),
                missing_transform,
            ),
            (json!({"Collider2D": {"size": [1, 1]}}), missing_transform),
            (
                json!({"SpriteRenderer": {"texture": ""}}),
                missing_transform,
            ),
            (
                json!({"Transform": Transform::default(), "SpriteRenderer": {"texture": ""},
                    "Camera2D": {"version": 2}, "Collider2D": {"size": [0, 1]}}),
                "Invalid SpriteRenderer",
            ),
            (
                json!({"Transform": Transform::default(), "Camera2D": {"version": 2},
                    "Collider2D": {"size": [0, 1]}}),
                "Invalid Camera2D",
            ),
            (
                json!({"Transform": Transform::default(), "Camera2D": {},
                    "Collider2D": {"size": [0, 1]}}),
                "Invalid Collider2D",
            ),
        ] {
            let scene: Scene = serde_json::from_value(json!({"schema": 1, "scene_id": "s",
                "entities": [{"id": "e", "name": "E", "components": components}]}))
            .unwrap();
            let error = scene.validate().unwrap_err();
            let diagnostic = &error.diagnostics[0];
            assert_eq!(diagnostic.code, "scene.component.invalid");
            assert_eq!(diagnostic.path, "e");
            assert_eq!(diagnostic.message, expected, "{components}");
        }
    }

    #[test]
    fn an_entity_with_several_errors_reports_the_light_before_the_sprite() {
        let scene: Scene = serde_json::from_value(json!({"schema": 1, "scene_id": "s",
            "entities": [{"id": "e", "name": "E", "components": {
                "SpriteRenderer": {"texture": "t"}, "PointLight": {}}}]}))
        .unwrap();
        let error = scene.validate().unwrap_err();
        assert!(error.to_string().contains("require Transform"), "{error}");
        assert!(error.to_string().contains("PointLight"), "{error}");
    }
}
