//! Translation of cargo output into build failures.

use super::BuildFailure;
use super::process::CompilerOutput;
use std::path::Path;

/// Windows `MAX_PATH`, which counts the terminating null.
const MAX_PATH: usize = 260;
/// The longest path Cargo creates below a target directory while linking the
/// engine's build scripts: `unicode-general-category`'s object file.
const LONGEST_LINK_INPUT: usize = 140;

/// Whether a link input below `target_dir` can exceed `MAX_PATH`.
fn target_dir_too_long(target_dir: &Path) -> bool {
    target_dir.to_string_lossy().encode_utf16().count() + LONGEST_LINK_INPUT >= MAX_PATH
}

/// Names the cause of `link.exe` error LNK1181 when `target_dir` leaves too little
/// room under the Windows path limit. Any other failure is returned unchanged.
pub(super) fn explain_path_limit(mut failure: BuildFailure, target_dir: &Path) -> BuildFailure {
    let link_input_missing = failure.stderr.contains("LNK1181")
        || failure.diagnostics.iter().any(|diagnostic| {
            ["message", "rendered"].iter().any(|field| {
                diagnostic[field]
                    .as_str()
                    .is_some_and(|text| text.contains("LNK1181"))
            }) || diagnostic["children"].to_string().contains("LNK1181")
        });
    if !link_input_missing || !target_dir_too_long(target_dir) {
        return failure;
    }
    let hint = "LNK1181: the Cargo target directory is too long for the Windows path limit \
                of 260 characters. Set ENGINE_NATIVE_TARGET_DIR to a shorter folder.";
    failure.message = format!("{}. {hint}", failure.message);
    failure.diagnostics.push(serde_json::json!({
        "level": "warning",
        "message": hint,
        "code": { "code": "compiler.path_too_long" },
        "rendered": format!("warning: {hint}\n"),
    }));
    failure
}

pub(super) fn build_outcome(
    output: &CompilerOutput,
    diagnostics: &[serde_json::Value],
    code: &str,
) -> Result<(), BuildFailure> {
    if output.status.success() && !output.cancelled {
        return Ok(());
    }
    Err(BuildFailure {
        code: if output.cancelled {
            "compiler.cancelled"
        } else {
            code
        }
        .into(),
        message: if output.cancelled {
            "Compilation cancelled"
        } else {
            "Native Rust compilation failed"
        }
        .into(),
        diagnostics: diagnostics.to_vec(),
        stderr: output.stderr.clone(),
        exit_code: output.status.code(),
        cancelled: output.cancelled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link_failure() -> BuildFailure {
        BuildFailure {
            code: "compiler.build".into(),
            message: "Native Rust compilation failed".into(),
            diagnostics: vec![serde_json::json!({
                "level": "error",
                "message": "linking with `link.exe` failed: exit code: 1181",
                "children": [{ "message": "LINK : fatal error LNK1181: cannot open input file '.obj'" }],
            })],
            stderr: String::new(),
            exit_code: Some(101),
            cancelled: false,
        }
    }

    #[test]
    fn a_link_failure_below_a_long_target_directory_names_the_path_limit() {
        let fits = "t".repeat(MAX_PATH - LONGEST_LINK_INPUT - 1);
        let too_long = "t".repeat(MAX_PATH - LONGEST_LINK_INPUT);
        assert!(!target_dir_too_long(Path::new(&fits)));
        assert!(target_dir_too_long(Path::new(&too_long)));

        let explained = explain_path_limit(link_failure(), Path::new(&too_long));
        assert!(explained.message.contains("ENGINE_NATIVE_TARGET_DIR"));
        assert_eq!(
            explained.diagnostics[1]["code"]["code"],
            "compiler.path_too_long"
        );

        let unchanged = explain_path_limit(link_failure(), Path::new(&fits));
        assert_eq!(unchanged.diagnostics.len(), 1);
        let mut other = link_failure();
        other.diagnostics.clear();
        let other = explain_path_limit(other, Path::new(&too_long));
        assert_eq!(other.message, "Native Rust compilation failed");
    }
}
