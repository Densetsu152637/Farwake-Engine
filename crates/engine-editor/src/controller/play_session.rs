//! The isolated play session: start, reload, stop and progress.
use super::{EditorController, PlayStatus};
use crate::EditorError;
use engine_core::Result;

/// What the controller knows about the play session.
#[derive(Default)]
pub(super) struct Session {
    pub(super) playing: bool,
    pub(super) runtime_running: bool,
    pub(super) reloading: bool,
}

impl EditorController {
    /// Whether a play session is active, including while it compiles.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.session.playing
    }

    /// Whether the game is running with no reload pending.
    #[must_use]
    pub fn can_reload_play(&self) -> bool {
        self.session.runtime_running && !self.session.reloading
    }

    /// Whether a replacement game is being prepared.
    #[must_use]
    pub fn is_reloading_play(&self) -> bool {
        self.session.reloading
    }

    /// Starts an isolated play session from the authored scene, including
    /// unsaved edits.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::PlayState`] when a session is already active,
    /// [`EditorError::NoProject`] when nothing is open, [`EditorError::Lightmap`]
    /// while a lightmap task writes the project and until it has been read again,
    /// the document's failure to begin play, or the host's failure to start.
    pub fn play(&mut self) -> Result<()> {
        let result = (|| -> Result<()> {
            if self.session.playing {
                return Err(
                    EditorError::PlayState("an isolated play session is already active").into(),
                );
            }
            let document = self.document_mut()?;
            let revision = document.revision().to_owned();
            let project = document.begin_play(&revision)?;
            if let Err(error) = self.host.start(project) {
                self.document_mut()?.end_play();
                return Err(error);
            }
            self.session.playing = true;
            Ok(())
        })();
        self.finish(
            "Preparing isolated native play; authored scene is unchanged",
            result,
        )
    }

    /// Rebuild gameplay using the current authored snapshot, including unsaved
    /// edits. Runtime state remains in the old process until replacement.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::PlayState`] unless a game is running with no reload
    /// pending, the failure to validate the scene, or the host's failure to
    /// accept the replacement.
    pub fn reload_play(&mut self) -> Result<()> {
        let result = (|| -> Result<()> {
            if !self.can_reload_play() {
                return Err(EditorError::PlayState(
                    "a running game with no pending reload is required",
                )
                .into());
            }
            let document = self.document.as_ref().ok_or(EditorError::NoProject)?;
            let mut project = document.project().clone();
            project.scene = document.snapshot().clone();
            project.validate_scene(&project.scene)?;
            self.host.reload(project)?;
            self.session.reloading = true;
            Ok(())
        })();
        self.finish("Preparing replacement; previous game continues", result)
    }

    /// Discards the pending replacement game and keeps the running one.
    ///
    /// # Errors
    ///
    /// Returns [`EditorError::PlayState`] when no reload is pending, or the
    /// host's failure to discard the candidate.
    pub fn cancel_play_reload(&mut self) -> Result<()> {
        let result = (|| -> Result<()> {
            if !self.session.reloading {
                return Err(EditorError::PlayState("no game reload is pending").into());
            }
            self.host.cancel_reload()?;
            self.session.reloading = false;
            Ok(())
        })();
        self.finish(
            "Reload cancelled; previous game retained if still running",
            result,
        )
    }

    /// Ends the play session; does nothing when none is active.
    ///
    /// # Errors
    ///
    /// Returns the host's failure to stop the game; the session stays active.
    pub fn stop(&mut self) -> Result<()> {
        if !self.session.playing {
            return Ok(());
        }
        let result = (|| {
            self.host.stop()?;
            self.session.playing = false;
            self.session.runtime_running = false;
            self.session.reloading = false;
            if let Some(document) = &mut self.document {
                document.end_play();
            }
            Ok(())
        })();
        self.finish("Play stopped; runtime state discarded", result)
    }

    /// Polls compiler/runtime progress without modifying authored state.
    ///
    /// # Errors
    ///
    /// Returns the host's polling failure, or [`EditorError::Play`] with its
    /// message when it rejected a replacement or the game stopped unsuccessfully.
    pub fn poll(&mut self) -> Result<()> {
        if !self.session.playing {
            return Ok(());
        }
        match self.host.poll() {
            Ok(PlayStatus::Compiling) => {
                self.session.runtime_running = false;
                self.status = "Compiling native runtime; authored scene is unchanged".into();
                Ok(())
            }
            Ok(PlayStatus::Reloading) => {
                self.session.runtime_running = true;
                self.session.reloading = true;
                self.status = "Preparing replacement; previous game continues".into();
                Ok(())
            }
            Ok(PlayStatus::ReloadFailed { message }) => {
                self.session.runtime_running = true;
                self.session.reloading = false;
                self.finish("Reload failed", Err(EditorError::Play(message).into()))
            }
            Ok(PlayStatus::Running) => {
                self.session.runtime_running = true;
                if self.session.reloading {
                    self.session.reloading = false;
                    return self.finish(
                        "Game reloaded from authored snapshot; runtime state restarted",
                        Ok(()),
                    );
                }
                self.status = "Native play running; authored scene is unchanged".into();
                Ok(())
            }
            Ok(PlayStatus::Stopped { success, message }) => {
                self.session.playing = false;
                self.session.runtime_running = false;
                self.session.reloading = false;
                if let Some(document) = &mut self.document {
                    document.end_play();
                }
                if success {
                    self.finish(&format!("Play finished: {message}"), Ok(()))
                } else {
                    self.finish("Play failed", Err(EditorError::Play(message).into()))
                }
            }
            Err(error) => self.finish("Play status failed", Err(error)),
        }
    }
}
