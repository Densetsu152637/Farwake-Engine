//! A feature module with one built-in that the engine does not ship, for tests of module
//! declarations. It exists only on a thread that holds the guard of [`declare`], so it never
//! reaches a game or a tool.
use super::functions::{BuiltinDecl, BuiltinModule};
use engine_script::{Effects, FnSig, ValueType};
use std::{cell::RefCell, marker::PhantomData};

/// The grant the built-in requires.
pub const GRANT: &str = "probe";

/// The declarations of this module.
pub fn builtins() -> Vec<BuiltinDecl> {
    vec![
        BuiltinDecl::new(
            "engine.probe_mark",
            FnSig::new(&[("n", ValueType::Int)], None).effects(Effects::WRITE_SELF),
        )
        .requires(GRANT),
    ]
}

thread_local! {
    static SCOPED: RefCell<Vec<BuiltinModule>> = const { RefCell::new(Vec::new()) };
}

/// Keeps a module declared on this thread until dropped. Drop guards in reverse order.
pub struct Declared {
    depth: usize,
    thread_bound: PhantomData<*const ()>,
}

impl Drop for Declared {
    fn drop(&mut self) {
        SCOPED.with_borrow_mut(|modules| modules.truncate(self.depth));
    }
}

/// Declares `module` as if its line were in the engine's module list, on this thread.
#[must_use]
pub fn declare(module: BuiltinModule) -> Declared {
    let depth = SCOPED.with_borrow_mut(|modules| {
        modules.push(module);
        modules.len() - 1
    });
    Declared {
        depth,
        thread_bound: PhantomData,
    }
}

pub(super) fn scoped() -> Vec<BuiltinModule> {
    SCOPED.with_borrow(Clone::clone)
}
