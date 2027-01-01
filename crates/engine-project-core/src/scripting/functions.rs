//! Host function declarations: the `scriptFunctions` project file and the built-in
//! `engine.*` signatures.
use super::probe;
use crate::{Error, Project, Result};
use engine_script::{Effects, FnParam, FnSig, SigTable, ValueType, codes, valid_function_name};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Largest accepted `scriptFunctions` file.
pub const MAX_FUNCTIONS_BYTES: u64 = 1024 * 1024;
/// Most functions a project may declare.
pub const MAX_FUNCTIONS: usize = 256;

fn one() -> u32 {
    1
}

/// One declared host function (an entry of the `scriptFunctions` array).
///
/// Signatures are data so tools validate graphs without running game code.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptFunctionDecl {
    /// Dotted lower-case name such as `game.damage`; `engine.*` is reserved.
    pub name: String,
    /// Parameter types.
    #[serde(default)]
    pub params: Vec<FnParam>,
    /// Return type.
    #[serde(default)]
    pub returns: Option<ValueType>,
    /// Whether the function is pure.
    #[serde(default)]
    pub pure: bool,
    /// Fuel one call costs (at least 1).
    #[serde(default = "one")]
    pub cost: u32,
    /// Effects the function has.
    #[serde(default)]
    pub effects: Effects,
}

impl ScriptFunctionDecl {
    /// The signature this declaration describes.
    pub fn sig(&self) -> FnSig {
        FnSig {
            params: self.params.clone(),
            returns: self.returns,
            pure: self.pure,
            cost: self.cost,
            effects: self.effects,
        }
    }
}

/// Parses and validates the bytes of a `scriptFunctions` file.
///
/// # Errors
/// `script.function.invalid` or `script.function.duplicate`.
pub fn parse_declarations(bytes: &[u8]) -> Result<Vec<ScriptFunctionDecl>> {
    let invalid = |message: String| Error::new(codes::FUNCTION_INVALID, message);
    let declarations: Vec<ScriptFunctionDecl> = serde_json::from_slice(bytes)
        .map_err(|e| invalid(format!("scriptFunctions is not a valid array: {e}")))?;
    if declarations.len() > MAX_FUNCTIONS {
        return Err(invalid(format!(
            "more than {MAX_FUNCTIONS} script functions"
        )));
    }
    let mut seen = BTreeSet::new();
    for declaration in &declarations {
        if declaration
            .name
            .starts_with(engine_script::host::RESERVED_PREFIX)
        {
            return Err(invalid(format!(
                "{}: the `engine.` namespace is reserved",
                declaration.name
            )));
        }
        if !valid_function_name(&declaration.name) {
            return Err(invalid(format!(
                "{:?} is not a dotted lower-case function name",
                declaration.name
            )));
        }
        declaration
            .sig()
            .validate()
            .map_err(|reason| invalid(format!("{}: {reason}", declaration.name)))?;
        if !seen.insert(declaration.name.as_str()) {
            return Err(Error::new(
                codes::FUNCTION_DUPLICATE,
                format!("{} is declared twice", declaration.name),
            ));
        }
    }
    Ok(declarations)
}

/// What a script needs before a built-in runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BuiltinCapability {
    /// No grant is needed. Only for functions that write, emit and spawn nothing.
    None,
    /// The script component's `capabilities.grants` must name this grant; the dispatcher
    /// refuses the call before the implementation runs otherwise.
    Grant(&'static str),
    /// The implementation checks the capabilities itself. Only for the engine's own
    /// built-ins of this module: a feature module's declaration may not use it.
    InBody,
}

/// The signature of one `engine.*` built-in, as data: tools validate graphs against it
/// without running game code. The implementation is registered by name at run time.
#[derive(Clone, Debug)]
pub struct BuiltinDecl {
    /// Dotted lower-case name in the `engine.` namespace.
    pub name: &'static str,
    /// The signature.
    pub sig: FnSig,
    /// What a script needs to call it. A declaration without it is rejected.
    pub capability: Option<BuiltinCapability>,
}

impl BuiltinDecl {
    /// A declaration that still needs its capability: [`Self::requires`] or
    /// [`Self::ungated`].
    pub const fn new(name: &'static str, sig: FnSig) -> Self {
        Self {
            name,
            sig,
            capability: None,
        }
    }

    /// Requires the named grant.
    #[must_use]
    pub fn requires(mut self, grant: &'static str) -> Self {
        self.capability = Some(BuiltinCapability::Grant(grant));
        self
    }

    /// Declares explicitly that no grant is needed (a pure read).
    #[must_use]
    pub fn ungated(mut self) -> Self {
        self.capability = Some(BuiltinCapability::None);
        self
    }

    fn in_body(mut self) -> Self {
        self.capability = Some(BuiltinCapability::InBody);
        self
    }
}

/// The built-ins one feature module declares.
pub type BuiltinModule = fn() -> Vec<BuiltinDecl>;

/// Feature modules with built-ins of their own: one line per module. Each declaration needs
/// an implementation before the runtime starts (`register_builtin_fn`).
const MODULES: &[BuiltinModule] = &[];

/// The declarations of the engine's original built-ins.
fn engine_builtins() -> Vec<BuiltinDecl> {
    use ValueType::{Entity, Float, Int, Json, Str, Vec3};
    let decl = BuiltinDecl::new;
    vec![
        decl("engine.self", FnSig::new(&[], Some(Entity)).pure()).ungated(),
        decl(
            "engine.find_entity",
            FnSig::new(&[("id", Str)], Some(Entity)).effects(Effects::READ_WORLD),
        )
        .ungated(),
        decl(
            "engine.position",
            FnSig::new(&[("entity", Entity)], Some(Vec3)).effects(Effects::READ_WORLD),
        )
        .ungated(),
        decl(
            "engine.set_position",
            FnSig::new(&[("entity", Entity), ("position", Vec3)], None)
                .effects(Effects::WRITE_SELF),
        )
        .in_body(),
        decl(
            "engine.component_get",
            FnSig::new(&[("name", Str), ("field", Str)], Some(Json)).effects(Effects::READ_WORLD),
        )
        .in_body(),
        decl(
            "engine.component_set",
            FnSig::new(&[("name", Str), ("field", Str), ("value", Json)], None)
                .effects(Effects::WRITE_SELF),
        )
        .in_body(),
        decl(
            "engine.emit",
            FnSig::new(
                &[("name", Str), ("payload", Json), ("target", Entity)],
                None,
            )
            .effects(Effects::EMIT),
        )
        .in_body(),
        decl("engine.log", FnSig::new(&[("message", Str)], None)).ungated(),
        decl(
            "engine.random_int",
            FnSig::new(&[("min", Int), ("max", Int)], Some(Int)),
        )
        .ungated(),
        decl("engine.random_float", FnSig::new(&[], Some(Float))).ungated(),
        decl("engine.time", FnSig::new(&[], Some(Float))).ungated(),
    ]
}

fn module_builtins() -> impl Iterator<Item = BuiltinDecl> {
    MODULES
        .iter()
        .copied()
        .chain(probe::scoped())
        .flat_map(|module| module())
}

/// Every built-in declaration, checked: the engine's and those of the feature modules.
///
/// # Errors
/// `script.function.invalid` for a bad name or signature, the reserved `engine.after`
/// timer, or an invalid capability. `script.function.duplicate` for a name declared twice.
pub fn builtin_declarations() -> Result<Vec<BuiltinDecl>> {
    checked_builtins().map(|(declarations, _)| declarations)
}

fn checked_builtins() -> Result<(Vec<BuiltinDecl>, SigTable)> {
    let mut declarations = engine_builtins();
    let engine = declarations.len();
    declarations.extend(module_builtins());
    let mut seen = SigTable::new();
    for (index, declaration) in declarations.iter().enumerate() {
        let BuiltinDecl {
            name,
            sig,
            capability,
        } = declaration;
        let invalid = |reason: &str| {
            Error::new(
                codes::FUNCTION_INVALID,
                format!("built-in {name:?}: {reason}"),
            )
        };
        if !name.starts_with(engine_script::host::RESERVED_PREFIX) {
            return Err(invalid("built-ins live in the `engine.` namespace"));
        }
        if *name == "engine.after" {
            return Err(invalid(
                "engine.after is reserved for the text script timer",
            ));
        }
        match capability {
            None => return Err(invalid("declares no capability")),
            Some(BuiltinCapability::None) => {
                if !Effects::READ_WORLD.contains(sig.effects) {
                    return Err(invalid("only a function that reads may be ungated"));
                }
            }
            Some(BuiltinCapability::Grant(grant)) => {
                if grant.is_empty() || grant.len() > 128 || grant.chars().any(char::is_control) {
                    return Err(invalid("the grant needs a name"));
                }
            }
            Some(BuiltinCapability::InBody) => {
                if index >= engine {
                    return Err(invalid("a module built-in declares a grant or none"));
                }
            }
        }
        seen.insert(name, sig.clone())
            .map_err(|e| Error::new(e.code, e.message))?;
    }
    Ok((declarations, seen))
}

/// Built-in host function signatures, or an empty list if any declaration is invalid.
/// Use [`builtin_declarations`] for the diagnostic.
pub fn builtin_signatures() -> Vec<(&'static str, FnSig)> {
    builtin_declarations()
        .unwrap_or_default()
        .into_iter()
        .map(|d| (d.name, d.sig))
        .collect()
}

/// Every signature a graph of `project` may call, or an empty table for invalid
/// declarations. Project validation reports the underlying diagnostic.
pub fn signature_table(project: &Project) -> SigTable {
    checked_signature_table(project).unwrap_or_default()
}

pub(super) fn checked_signature_table(project: &Project) -> Result<SigTable> {
    let (_, mut table) = checked_builtins()?;
    for declaration in &project.script_functions {
        table
            .insert(&declaration.name, declaration.sig())
            .map_err(|e| Error::new(e.code, e.message))?;
    }
    Ok(table)
}
