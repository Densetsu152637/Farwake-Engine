//! Remembered outcomes of the frame's material shader checks: each distinct
//! source is composed and validated once, and a rejected one reports the same
//! error on every frame that uses it.

use crate::error::{Error, Result};
use engine_render_pipeline::SourceCache;
use std::sync::Arc;

/// The outcome of one source's check and the draw id it was made for.
type Outcome = Option<(String, Option<Error>)>;

/// Check outcomes of one material target.
pub(super) struct TargetChecks {
    sources: SourceCache<Outcome>,
    builtin: &'static str,
    /// Checks actually run (not answered from memory).
    runs: u64,
}

impl TargetChecks {
    fn new(builtin: &'static str) -> Self {
        Self {
            sources: SourceCache::new(builtin),
            builtin,
            runs: 0,
        }
    }

    /// The outcome of `run` on `source` (`None`: the built-in one), run only when
    /// no outcome is remembered. A failure that may name a draw is rechecked for
    /// another `id`, so its message stays that draw's own.
    pub(super) fn check(
        &mut self,
        id: &str,
        source: Option<&Arc<str>>,
        run: impl FnOnce(&str) -> Result<()>,
    ) -> Result<()> {
        let key = self.sources.shared_id(source);
        let Some((text, outcome)) = self.sources.get_mut(key) else {
            return run(source.map_or(self.builtin, |s| s));
        };
        match outcome {
            Some((_, None)) => Ok(()),
            Some((checked, Some(error))) if checked == id => Err(error.replay()),
            _ => {
                self.runs += 1;
                let result = run(text);
                *outcome = Some((id.to_owned(), result.as_ref().err().map(Error::replay)));
                result
            }
        }
    }
}

/// The check outcomes of a renderer, per material target.
pub(super) struct ShaderChecks {
    pub(super) mesh: TargetChecks,
    pub(super) sprite: TargetChecks,
    pub(super) sprite_lit: TargetChecks,
}

impl Default for ShaderChecks {
    fn default() -> Self {
        Self {
            mesh: TargetChecks::new(super::scene3d::LIT_WGSL),
            sprite: TargetChecks::new(super::scene3d::LIT_WGSL),
            sprite_lit: TargetChecks::new(engine_render_pipeline::sprite_lighting::SPRITE_LIT_WGSL),
        }
    }
}

impl ShaderChecks {
    /// Start a frame: outcomes of sources no longer used are eventually dropped.
    pub(super) fn begin_frame(&mut self) {
        for target in [&mut self.mesh, &mut self.sprite, &mut self.sprite_lit] {
            target.sources.begin_pass(|_| false);
        }
    }

    /// Checks actually run so far, over all targets.
    #[cfg(test)]
    pub(super) fn runs(&self) -> u64 {
        self.mesh.runs + self.sprite.runs + self.sprite_lit.runs
    }
}
