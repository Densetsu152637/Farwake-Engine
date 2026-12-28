//! Authored simulation: the runtime half from `engine-project-sim` and the authored half from
//! `engine-project-core`, by name, plus the scene runs of [`physics`] that need a `Runtime`.
pub mod physics;

pub use engine_project_sim::simulation::region_lod;
pub use engine_project_sim::simulation::skin_compute;
pub use engine_project_sim::simulation::{
    AnimationGraphPlayer, AnimationPlayer, AreaCost, AreaDefinition, AreaVolume, BakeInput,
    BakeSettings, BodyMaterial, ClipDocument, ClipTrack, CombineRule, CompoundPart2D,
    CompoundPart3D, CrowdAgent, EvaluatedMorphWeights, Event, Formation, GeneratedLink,
    LinkGeneration, LinkKind, MorphPlayer, MorphWeights, Motion, NamedMaterial, NavFilter,
    NavLocation, NavMesh, NavMeshDocument, NavOverlay, NavPath, NavigationAgent, NavigationMap,
    NavigationObstacle, NavigationService, Obstacle, ObstacleShape, OffMeshLink, PhysicsBody2D,
    PhysicsBody3D, PhysicsSettings, QuerySettings, RotationChannel, Sampling, Shape,
    SimulationConfig, SkinBinding, VectorChannel, component_descriptors,
    dropped_animation_state_updates, imported_clip, imported_skeleton, install, load_clip,
    load_navmesh, load_navmesh_file, navigation_from_meshes, navigation_from_scene, navigation_map,
    prepare, refresh_deformation, register_components, remap_animation_bindings, reset,
    skin_palette, step,
};
