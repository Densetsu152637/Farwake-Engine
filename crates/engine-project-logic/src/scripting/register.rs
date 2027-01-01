//! Registration of native implementations of declared host functions and built-ins.
use super::{functions::BuiltinCapability, runtime::ScriptState};
use crate::{Error, Result};
use bevy_ecs::prelude::*;
use engine_core::EngineApp;
use engine_script::{FnSig, NativeFn, ScriptError, codes};

/// Registers the native implementation of a declared game function. Call from the
/// game's `configure` before the runtime starts.
///
/// `Runtime::start` fails with `script.function.unregistered` for a declared
/// function without an implementation and with `script.function.signature` when
/// the registered signature differs from the declaration.
///
/// # Errors
/// `script.unavailable` for an `app` that is not a project runtime,
/// `script.function.invalid` (bad name, signature or reserved namespace) and
/// `script.function.duplicate`.
pub fn register_script_fn(
    app: &mut EngineApp,
    name: &str,
    sig: FnSig,
    function: NativeFn<World>,
) -> Result<()> {
    let mut state = app
        .world_mut()
        .get_resource_mut::<ScriptState>()
        .ok_or_else(|| {
            Error::new(
                "script.unavailable",
                "register_script_fn needs a project runtime",
            )
        })?;
    state
        .registry
        .register(name, sig, function)
        .map(|_| ())
        .map_err(|e: ScriptError| Error::new(e.code, e.message))
}

/// Registers the native implementation of a built-in that a feature module declares. The
/// signature and the grant come from the declaration. Call before the runtime starts;
/// `Runtime::start` fails with `script.function.unregistered` for a declaration without an
/// implementation.
///
/// The callback is trusted native code. Changes it makes directly to the world
/// take effect immediately and survive later traps in the same run. Validate
/// inputs before mutating state and document irreversible effects.
///
/// # Errors
/// `script.unavailable` for an `app` that is not a project runtime,
/// `script.function.invalid` for a name no module declares and
/// `script.function.duplicate` for a name that already has an implementation.
pub fn register_builtin_fn(
    app: &mut EngineApp,
    name: &str,
    function: NativeFn<World>,
) -> Result<()> {
    let mut state = app
        .world_mut()
        .get_resource_mut::<ScriptState>()
        .ok_or_else(|| {
            Error::new(
                "script.unavailable",
                "register_builtin_fn needs a project runtime",
            )
        })?;
    let declaration = state
        .builtins
        .iter()
        .find(|d| d.name == name)
        .cloned()
        .ok_or_else(|| {
            Error::new(
                codes::FUNCTION_INVALID,
                format!("{name:?}: no built-in of this name is declared"),
            )
        })?;
    let grant = match declaration.capability {
        Some(BuiltinCapability::Grant(grant)) => Some(grant),
        _ => None,
    };
    state
        .registry
        .register_builtin_granted(name, declaration.sig, grant, function)
        .map(|_| ())
        .map_err(|e: ScriptError| Error::new(e.code, e.message))
}
