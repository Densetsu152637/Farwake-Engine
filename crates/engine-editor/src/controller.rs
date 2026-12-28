use std::{
    any::{Any, TypeId},
    collections::VecDeque,
    path::PathBuf,
};

use engine_core::Result;
use engine_project::{Project, SceneDocument};

use crate::EditorError;

mod document;
mod features;
mod lightmap;
mod play_channel;
mod play_session;
mod scene_safety;
mod selection;
#[cfg(test)]
mod tests;
mod undo_history;
pub use features::EditorFeature;
pub use lightmap::{
    LightmapAction, LightmapActivity, LightmapFailure, LightmapPhase, LightmapProgress,
    LightmapQuality, LightmapReport, LightmapRequest, LightmapState, LightmapStatus,
};
pub use play_channel::{PlayMessage, PlayRequestId};

/// Native runtime state reported by the compiler/launcher owned by tooling.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PlayStatus {
    /// The first build of this play session is in progress.
    Compiling,
    /// The game is running.
    Running,
    /// The previous game runs while a candidate compiles/reaches readiness.
    Reloading,
    /// Candidate rejected before teardown; the previous game is still active.
    ReloadFailed {
        /// Why the candidate was rejected.
        message: String,
    },
    /// The game is no longer running.
    Stopped {
        /// Whether it ended without failure.
        success: bool,
        /// How or why it ended.
        message: String,
    },
}

/// Tooling supplies native compilation and process ownership. `start` receives an
/// isolated clone containing unsaved authored edits. It must not alter the source
/// project files. `stop` must release the generation before reporting success.
/// Hosts queue compilation in a worker. Polling activation may wait for the
/// previous generation's bounded graceful teardown before starting a candidate.
pub trait PlayHost {
    /// Starts building and running `project`.
    ///
    /// # Errors
    ///
    /// Returns the host's failure to accept the generation; the controller then
    /// ends the document's play state.
    fn start(&mut self, project: Project) -> Result<()>;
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
    /// The optional capability of the type `kind`, or `None` when this host does not offer it. A new
    /// capability is a type of its own that a host returns here, so hosts that do not offer it stay as
    /// they are. The editor reaches it with [`EditorController::host_capability`].
    fn capability(&mut self, kind: TypeId) -> Option<&mut dyn Any> {
        let _ = kind;
        None
    }
    /// Whether this host has a message channel to the running game. A host that says no keeps the
    /// defaults of the three methods below.
    fn offers_play_channel(&self) -> bool {
        false
    }
    /// Queues a request of `kind` to the running game and returns its number without waiting.
    ///
    /// # Errors
    ///
    /// Returns the host's refusal; the default refuses every message.
    fn send_play_message(&mut self, kind: &str, body: serde_json::Value) -> Result<PlayRequestId> {
        let _ = (kind, body);
        Err(EditorError::PlayState("this host has no play channel").into())
    }
    /// Accepts the events of `kind` from the game.
    ///
    /// # Errors
    ///
    /// Returns the host's refusal; the default has no channel.
    fn listen_play_messages(&mut self, kind: &str) -> Result<()> {
        let _ = kind;
        Err(EditorError::PlayState("this host has no play channel").into())
    }
    /// The next message of the game as kind, request number (0 for an event) and body, without
    /// waiting.
    ///
    /// # Errors
    ///
    /// Returns the host's report of dropped messages or game output.
    fn receive_play_message(&mut self) -> Result<Option<PlayMessage>> {
        Ok(None)
    }
    /// Discards messages and subscriptions tied to a replaced document.
    /// Hosts that retain events after Stop should release them here.
    fn discard_play_messages(&mut self) {}
    /// Whether this host can bake lightmaps. A host that says no gets none of the calls below, and
    /// the editor does not show the action.
    fn offers_lightmaps(&self) -> bool {
        false
    }
    /// Starts a lightmap task on another thread and returns at once. The editor starts one task at a
    /// time.
    ///
    /// # Errors
    ///
    /// Returns the host's failure to start the task; the default refuses every request.
    fn start_lightmaps(&mut self, request: LightmapRequest) -> Result<()> {
        let _ = request;
        Err(EditorError::Lightmap("this host has no lightmap baker").into())
    }
    /// Reports the lightmap task without waiting for it.
    ///
    /// # Errors
    ///
    /// Returns the host's failure to determine the status; the controller then treats the task as
    /// failed.
    fn poll_lightmaps(&mut self) -> Result<LightmapStatus> {
        Ok(LightmapStatus::Idle)
    }
    /// Tells the running bake to stop and returns at once. [`poll_lightmaps`](Self::poll_lightmaps)
    /// reports when it has stopped.
    ///
    /// # Errors
    ///
    /// Returns the host's failure to cancel; the default has nothing to cancel.
    fn cancel_lightmaps(&mut self) -> Result<()> {
        Err(EditorError::Lightmap("no lightmap bake is running").into())
    }
}

/// Safe editor state independent of native controls. Failed open/reload retains
/// the current document; all edits use optimistic revision checks from the model.
///
/// Actions that change the document or play state record their outcome in
/// [`status`](Self::status), [`diagnostics`](Self::diagnostics) and
/// [`log`](Self::log).
///
/// ```
/// use engine_editor::{EditorController, EditorError, PlayHost, PlayStatus};
/// use engine_project::Project;
///
/// struct IdleHost;
/// impl PlayHost for IdleHost {
///     fn start(&mut self, _: Project) -> engine_core::Result<()> {
///         Ok(())
///     }
///     fn reload(&mut self, _: Project) -> engine_core::Result<()> {
///         Ok(())
///     }
///     fn cancel_reload(&mut self) -> engine_core::Result<()> {
///         Ok(())
///     }
///     fn stop(&mut self) -> engine_core::Result<()> {
///         Ok(())
///     }
///     fn poll(&mut self) -> engine_core::Result<PlayStatus> {
///         Ok(PlayStatus::Running)
///     }
/// }
///
/// let mut editor = EditorController::new(Box::new(IdleHost));
/// assert_eq!(editor.status(), "No project open");
/// let error = editor.save().expect_err("nothing to save");
/// assert!(matches!(
///     error.downcast_ref::<EditorError>(),
///     Some(EditorError::NoProject)
/// ));
/// assert_eq!(editor.status(), "no project is open");
/// ```
#[must_use]
pub struct EditorController {
    document: Option<SceneDocument>,
    manifest: Option<PathBuf>,
    selection: selection::Selection,
    host: Box<dyn PlayHost>,
    session: play_session::Session,
    status: String,
    diagnostics: Vec<String>,
    log: VecDeque<String>,
    lightmaps: lightmap::Lightmaps,
    features: features::Features,
}

impl EditorController {
    /// An editor with no open project that plays games through `host`.
    pub fn new(host: Box<dyn PlayHost>) -> Self {
        Self {
            document: None,
            manifest: None,
            selection: selection::Selection::default(),
            host,
            session: play_session::Session::default(),
            status: "No project open".into(),
            diagnostics: Vec::new(),
            log: VecDeque::new(),
            lightmaps: lightmap::Lightmaps::default(),
            features: features::Features::default(),
        }
    }

    /// The outcome of the latest recorded action or poll; a failure message may
    /// span several lines.
    #[must_use]
    pub fn status(&self) -> &str {
        &self.status
    }

    /// Messages of the latest recorded failure; empty after a recorded success.
    #[must_use]
    pub fn diagnostics(&self) -> &[String] {
        &self.diagnostics
    }

    /// Recorded outcomes, oldest first, at most 200.
    #[must_use]
    pub fn log(&self) -> &VecDeque<String> {
        &self.log
    }

    pub(crate) fn record_error(&mut self, error: impl std::fmt::Display) {
        let message = error.to_string();
        self.status = message.clone();
        self.diagnostics = vec![message.clone()];
        self.append_log(message);
    }

    fn finish(&mut self, success: &str, result: Result<()>) -> Result<()> {
        match &result {
            Ok(()) => self.succeed(success),
            Err(error) => self.record_error(format!("{error:#}")),
        }
        result
    }

    fn succeed(&mut self, message: &str) {
        self.prune_selection();
        self.status = message.into();
        self.diagnostics.clear();
        self.append_log(message.into());
    }

    fn append_log(&mut self, message: String) {
        if self.log.len() == 200 {
            self.log.pop_front();
        }
        self.log.push_back(message);
    }

    /// The capability `C` of the play host, or `None` when the host does not offer it.
    pub fn host_capability<C: Any>(&mut self) -> Option<&mut C> {
        self.host.capability(TypeId::of::<C>())?.downcast_mut::<C>()
    }
}

impl Drop for EditorController {
    fn drop(&mut self) {
        // Best effort process cleanup if the host closes unexpectedly. Explicit
        // stop/close is required to report errors to the user.
        if self.session.playing {
            let _ = self.host.stop();
        }
    }
}
