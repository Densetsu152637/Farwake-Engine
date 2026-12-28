//! Bounded pose graphs compiled from the shared engine-graph document.
mod blend;
mod compile;
mod custom;
mod machine;
mod rig;
mod runtime;
mod transition;
pub use custom::{MAX_POSE_NODES, PoseContext, PoseNode, register_pose_node};
pub use machine::{StateEvent, StatePhase};
pub use rig::{GraphAssetKind, GraphDependency, GraphRigs, RetargetClip};
pub use transition::{LIMIT_CODE, MAX_CONDITION_DEPTH, MAX_CONDITION_TERMS};
mod schema;
pub use blend::{BlendSpace1D, BlendSpace2D};
pub use compile::Graph;
pub use runtime::{GraphEvent, GraphPlayer};
pub use schema::kind;
