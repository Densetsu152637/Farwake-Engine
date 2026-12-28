//! Native pose nodes registered by games and plugins, used in graphs as `custom_pose`.
use crate::error::{Result, ensure};
use crate::{LocalPose, Skeleton};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fmt,
    sync::{Arc, PoisonError, RwLock},
};

/// Most pose node types one process may register.
pub const MAX_POSE_NODES: usize = 256;

/// What a registered pose node reads in one evaluation.
#[derive(Debug)]
#[non_exhaustive]
pub struct PoseContext<'a> {
    /// The connected input poses, in the order of the document's edges.
    pub inputs: &'a [&'a [LocalPose]],
    /// The rest pose of the bound rig.
    pub rest: &'a [LocalPose],
    /// The bound hierarchy, when the player has one.
    pub skeleton: Option<&'a Skeleton>,
    /// Current graph parameter values.
    pub parameters: &'a BTreeMap<String, Value>,
    /// Seconds advanced by this update.
    pub dt: f32,
}
/// A native pose source or filter. It holds only its authored configuration, so one
/// compiled graph can serve many players.
pub trait PoseNode: fmt::Debug + Send + Sync {
    /// Returns one local pose per rest joint.
    ///
    /// # Errors
    ///
    /// Any [`Error`](crate::Error); the player then keeps its previous pose and clocks.
    fn evaluate(&self, context: &PoseContext<'_>) -> Result<Vec<LocalPose>>;
}
type Builder = Arc<dyn Fn(&Value) -> Result<Arc<dyn PoseNode>> + Send + Sync>;
static REGISTRY: RwLock<BTreeMap<String, Builder>> = RwLock::new(BTreeMap::new());

/// Registers the pose node type `name` for every graph compiled afterwards. `build` turns
/// the node's authored `config` into an instance and rejects bad configuration. Register
/// before loading a project that uses the node.
///
/// # Errors
///
/// [`Error::Invalid`](crate::Error::Invalid) when the name is not a graph name or is taken,
/// and [`Error::Capacity`](crate::Error::Capacity) past [`MAX_POSE_NODES`] types.
pub fn register_pose_node(
    name: &str,
    build: impl Fn(&Value) -> Result<Arc<dyn PoseNode>> + Send + Sync + 'static,
) -> Result<()> {
    ensure!(engine_graph::valid_name(name), "invalid pose node name");
    let mut registry = REGISTRY.write().unwrap_or_else(PoisonError::into_inner);
    ensure!(
        !registry.contains_key(name),
        "pose node {name} is already registered"
    );
    ensure!(
        registry.len() < MAX_POSE_NODES,
        Capacity,
        "too many registered pose nodes"
    );
    registry.insert(name.to_owned(), Arc::new(build));
    Ok(())
}
pub(super) fn build(name: &str, config: &Value) -> Result<Arc<dyn PoseNode>> {
    let builder = REGISTRY
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(name)
        .cloned();
    let builder = builder
        .ok_or_else(|| crate::Error::Missing(format!("pose node {name} is not registered")))?;
    builder(config)
}
