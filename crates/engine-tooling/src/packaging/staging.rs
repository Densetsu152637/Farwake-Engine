//! What a package holds and where each format puts it.

use super::{Libraries, PackageFormat, dxc};
use crate::artifacts::copy_tree;
use crate::compiler::BuildArtifact;
use engine_project::{Error, Project, Result};
use std::fs;
use std::path::{Path, PathBuf};

/// Everything [`stage`] copies into a package.
pub(super) struct Inputs<'a> {
    pub(super) project: &'a Project,
    pub(super) artifact: &'a BuildArtifact,
    pub(super) package_host: &'a engine_platform::PackageHost,
    pub(super) engine_license: &'a Path,
    pub(super) format: PackageFormat,
    pub(super) libraries: Libraries<'a>,
}

/// Where [`stage`] puts each part of the package, chosen by format.
struct Layout {
    runtime: PathBuf,
    /// Where the prebuilt libraries go: where the runtime finds them for this layout.
    library: PathBuf,
    game: PathBuf,
    licenses: PathBuf,
    /// `generation.json`, `package-host.json` and `PACKAGE.txt`.
    metadata: PathBuf,
    /// `run.cmd` and `run.sh` beside the runtime. A bundle starts from Finder or
    /// from its executable and has none.
    launchers: bool,
}

impl Layout {
    fn new(format: PackageFormat, root: &Path, runtime_filename: &str) -> Self {
        match format {
            PackageFormat::App => {
                let resources = root.join("Contents/Resources");
                Self {
                    runtime: root.join("Contents/MacOS").join(runtime_filename),
                    library: root.join("Contents/Frameworks"),
                    game: resources.join("game"),
                    licenses: resources.join("licenses"),
                    metadata: resources,
                    launchers: false,
                }
            }
            _ => Self {
                runtime: root.join(runtime_filename),
                library: root.to_path_buf(),
                game: root.join("game"),
                licenses: root.join("licenses"),
                metadata: root.to_path_buf(),
                launchers: true,
            },
        }
    }
}

/// Write the package into the empty directory `staging`. This one function
/// decides what is copied; [`Layout`] decides where it goes for `inputs.format`.
pub(super) fn stage(inputs: &Inputs<'_>, staging: &Path) -> Result<()> {
    let Inputs {
        project,
        artifact,
        package_host,
        engine_license,
        format,
        libraries,
    } = inputs;
    let Layout {
        runtime,
        library,
        game,
        licenses,
        metadata,
        launchers,
    } = Layout::new(*format, staging, &package_host.runtime_filename);
    for directory in [&game, &licenses, &metadata] {
        fs::create_dir_all(directory)?;
    }
    if let Some(parent) = runtime.parent() {
        fs::create_dir_all(parent)?;
    }
    copy_tree(&project.root, &game)?;
    let manifest_name = project
        .manifest
        .file_name()
        .ok_or_else(|| Error::new("package.manifest", "Manifest has no file name"))?;
    // Classify the same documents as the source project, before making the
    // launch alias. An existing project.json may itself contain texture uses.
    let staged = Project::load(game.join(manifest_name))?;
    engine_project::content::graphics::cook_all(&staged)?;
    if manifest_name != "project.json" {
        stage_launch_alias(&staged)?;
    }
    fs::copy(&artifact.executable, &runtime)?;
    if let Some(steam) = libraries.steam {
        fs::create_dir_all(&library)?;
        steam.copy_into(&library)?;
    }
    if let Some(dxc) = libraries.dxc {
        dxc.write_into(&library, &licenses)?;
    }
    fs::copy(engine_license, licenses.join("engine-LICENSE"))?;
    fs::copy(
        artifact.directory.join("Cargo.lock"),
        licenses.join("runtime-Cargo.lock"),
    )?;
    crate::artifacts::write_dependency_notices(artifact, &licenses)?;
    fs::write(
        metadata.join("generation.json"),
        serde_json::to_vec_pretty(artifact)?,
    )?;
    fs::write(
        metadata.join("package-host.json"),
        serde_json::to_vec_pretty(package_host)?,
    )?;
    let mut executables = vec![runtime];
    if launchers {
        fs::write(
            staging.join("run.cmd"),
            "@echo off\r\n\"%~dp0runtime.exe\" \"%~dp0game\\project.json\" %*\r\nexit /b %errorlevel%\r\n",
        )?;
        fs::write(
            staging.join("run.sh"),
            "#!/bin/sh\nHERE=$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd) || exit 3\nexec \"$HERE/runtime\" \"$HERE/game/project.json\" \"$@\"\n",
        )?;
        executables.push(staging.join("run.sh"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for executable in &executables {
            fs::set_permissions(executable, fs::Permissions::from_mode(0o755))?;
        }
    }
    fs::write(metadata.join("PACKAGE.txt"), package_notes(inputs))?;
    Ok(())
}

/// Return true for a second spelling of the manifest itself. The source tree
/// has already been copied without following links into private staging.
fn check_launch_alias(project: &Project, launch: &Path) -> Result<bool> {
    use same_file::Handle;

    match launch.symlink_metadata() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error.into()),
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => {
            return Err(Error::new(
                "package.manifest.conflict",
                "The launch path project.json is not a regular file",
            ));
        }
    }
    let target = Handle::from_path(launch)?;
    if target == Handle::from_path(&project.manifest)? {
        return Ok(true);
    }
    let rust = project.root.join(&project.rust_manifest);
    let references = std::iter::once(&project.startup_scene)
        .chain(project.assets.values().map(|asset| &asset.path))
        .chain(rust.try_exists()?.then_some(&project.rust_manifest));
    for relative in references {
        if target == Handle::from_path(project.root.join(relative))? {
            return Err(Error::new(
                "package.manifest.conflict",
                format!(
                    "The launch manifest project.json would replace referenced content at {}",
                    relative.display()
                ),
            ));
        }
    }
    Ok(false)
}

fn stage_launch_alias(project: &Project) -> Result<()> {
    let launch = project.root.join("project.json");
    if check_launch_alias(project, &launch)? {
        // Normalize case through a fresh name so archives contain a literal
        // lowercase entry even when staged on a case-insensitive volume.
        let private = tempfile::tempdir_in(&project.root)?;
        let intermediate = private.path().join("manifest");
        fs::rename(&project.manifest, &intermediate)?;
        fs::rename(&intermediate, &launch)?;
        private.close()?;
    } else {
        fs::copy(&project.manifest, &launch)?;
    }
    // Nested documents such as partition cells can also reference the alias.
    // Recheck the actual launch tree before any exporter can publish it.
    Project::load(&launch).map_err(|error| {
        Error::new(
            "package.manifest.conflict",
            format!("The staged launch manifest project.json makes the project invalid. {error}"),
        )
    })?;
    Ok(())
}

fn package_notes(inputs: &Inputs<'_>) -> String {
    let mut notes = base_notes(inputs);
    if inputs.libraries.dxc.is_some() {
        notes.push_str(&format!(
            "{} is Microsoft's unmodified DirectX Shader Compiler {}; the runtime uses it for DX12 shaders. Its licences are in licenses/{}/.\n",
            dxc::LIBRARY_FILE,
            dxc::VERSION,
            dxc::NOTICE_FOLDER
        ));
    }
    if let Some(library) = inputs.libraries.steam {
        notes.push_str(&format!(
            "Steam variant: {} is Valve's unmodified redistributable library, placed where the runtime loads it. It is distributed only as part of a game published through Steam under your Steamworks agreement (see docs/steam.md). No steam_appid.txt is included; Steam supplies the app id.
",
            library.file
        ));
    }
    notes
}

fn base_notes(inputs: &Inputs<'_>) -> String {
    let Inputs {
        artifact,
        package_host,
        format,
        ..
    } = inputs;
    let kind = match format {
        PackageFormat::Dir => "directory package".to_owned(),
        PackageFormat::SteamDepot => {
            "directory package staged as a SteamPipe depot; upload it with SteamCMD (see README.txt at the depot root)".to_owned()
        }
        PackageFormat::AppImage => {
            "directory package packed as an AppImage; run the .AppImage file (AppRun starts the runtime)".to_owned()
        }
        PackageFormat::App => {
            return format!(
                "Native runtime generation {} (the arm64 slice; the x86_64 slice is built from the same sources)\nFingerprint {}\nmacOS application bundle with a universal (arm64 + x86_64) runtime. Open the .app, or start Contents/MacOS/runtime; with no project argument the runtime loads Resources/game/project.json.\nThe bundle is code signed after assembly (ad-hoc unless a signing identity was configured) and is not notarised; Gatekeeper may ask the user to approve an ad-hoc bundle that was downloaded.\nPlayer saves/settings remain outside this bundle.\nDependency notices are inventoried in Resources/licenses/dependencies.json.\n",
                artifact.generation, artifact.fingerprint
            );
        }
        archive => format!(
            "directory package distributed as a {} archive; extract it before launching",
            archive.name()
        ),
    };
    format!(
        "Native runtime generation {}\nFingerprint {}\nPackaged on {} ({}). Launch {} on this host platform; the runtime also starts with no arguments and then loads game/project.json beside it.\nThis is a host-native {kind}, not a cross-platform binary, installer, signed application or store bundle.\nPlayer saves/settings remain outside this directory.\nDependency notices are inventoried in licenses/dependencies.json.\n",
        artifact.generation,
        artifact.fingerprint,
        package_host.platform.name(),
        package_host.architecture,
        package_host.launcher_filename
    )
}
