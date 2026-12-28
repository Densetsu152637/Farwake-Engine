---
section: Added
---
- Feature modules can declare `engine.*` script built-ins (`BuiltinDecl`) and implement them with `register_builtin_fn`; a gated one runs only when the script's `capabilities.grants` names its grant. Explicit Rust `Capabilities` and `ScriptCapabilities` literals gain `grants`.
