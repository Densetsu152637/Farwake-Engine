//! The play channel with a real game process. The test runs itself once more as the launcher, so
//! that it can read what the launcher's standard output gets from the game.
use engine_editor::{PlayHost, PlayStatus};
use engine_project::Project;
use engine_tooling::play_host::{NativePlayHost, PlayMode};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

const TEST: &str = "a_headless_play_session_exchanges_messages_while_the_game_prints";
const LAUNCHER: &str = "PLAY_CHANNEL_TEST_LAUNCHER";

const GAME: &str = r#"
    use engine_core::bevy_ecs::prelude::*;
    use engine_project::NativeScript;
    use engine_tooling::runtime_entry::play_channel;
    #[derive(Default)]
    struct Player { ticks: u32 }
    impl NativeScript for Player {
        fn on_update(&mut self,_:&mut World,_:Entity,_:f32)->engine_project::Result<()> {
            if self.ticks < 2000 { println!("game line {}", self.ticks); }
            self.ticks += 1;
            if self.ticks % 100 == 0 { let _ = play_channel::emit("game.beat", self.ticks.into()); }
            std::thread::sleep(std::time::Duration::from_millis(2));
            Ok(())
        }
    }
    pub fn configure(app:&mut engine_core::EngineApp)->engine_core::Result<()> {
        play_channel::register("game.add", Box::new(|_: &mut engine_project::Runtime, body: serde_json::Value| {
            body.as_u64().map(|n| serde_json::Value::from(n + 1)).ok_or_else(|| "a number".to_owned())
        })).map_err(|e| engine_core::Error::msg(e.to_string()))?;
        engine_project::register_script(app,"asset:player",|_,_|Ok(Box::new(Player::default())))?;
        Ok(())
    }
"#;

/// The games of these tests share a target directory and a package name: one test at a time.
static PLAY: Mutex<()> = Mutex::new(());

fn one_game_at_a_time() -> MutexGuard<'static, ()> {
    PLAY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// After the editor has gone idle, starts a program that inherits the game's standard input.
#[cfg(windows)]
const CHILD_GAME: &str = r#"
    use engine_core::bevy_ecs::prelude::*;
    use engine_project::NativeScript;
    use engine_tooling::runtime_entry::play_channel;
    use std::process::{Command, Stdio};
    use std::time::Duration;
    fn child_ends() -> bool {
        let Ok(mut child) = Command::new("cmd").args(["/c","ver"]).stdout(Stdio::null()).spawn() else { return false };
        for _ in 0..1000 {
            if let Ok(Some(status)) = child.try_wait() { return status.success(); }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = child.kill();
        false
    }
    #[derive(Default)]
    struct Player { ticks: u32 }
    impl NativeScript for Player {
        fn on_update(&mut self,_:&mut World,_:Entity,_:f32)->engine_project::Result<()> {
            self.ticks += 1;
            if self.ticks == 100 { let _ = play_channel::emit("game.done", child_ends().into()); }
            std::thread::sleep(Duration::from_millis(2));
            Ok(())
        }
    }
    pub fn configure(app:&mut engine_core::EngineApp)->engine_core::Result<()> {
        engine_project::register_script(app,"asset:player",|_,_|Ok(Box::new(Player::default())))?;
        Ok(())
    }
"#;

/// Sends one event and exits.
const EXIT_GAME: &str = r#"
    use engine_core::bevy_ecs::prelude::*;
    use engine_project::NativeScript;
    use engine_tooling::runtime_entry::play_channel;
    #[derive(Default)]
    struct Player { ticks: u32 }
    impl NativeScript for Player {
        fn on_update(&mut self,_:&mut World,_:Entity,_:f32)->engine_project::Result<()> {
            self.ticks += 1;
            if self.ticks == 10 {
                let _ = play_channel::emit("game.level_complete", 7.into());
                // Gives the writer of the channel time to send it.
                std::thread::sleep(std::time::Duration::from_millis(500));
                std::process::exit(0);
            }
            Ok(())
        }
    }
    pub fn configure(app:&mut engine_core::EngineApp)->engine_core::Result<()> {
        engine_project::register_script(app,"asset:player",|_,_|Ok(Box::new(Player::default())))?;
        Ok(())
    }
"#;

fn engine_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn engine_path(name: &str) -> String {
    engine_root()
        .join("crates")
        .join(name)
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/")
}

fn game(source: &str) -> (tempfile::TempDir, PathBuf) {
    let target = engine_root().join("target");
    fs::create_dir_all(&target).unwrap();
    let temp = tempfile::Builder::new()
        .prefix("play-channel-")
        .tempdir_in(target)
        .unwrap();
    let game = temp.path().join("game");
    fs::create_dir_all(game.join("src")).unwrap();
    fs::write(
        game.join("Cargo.toml"),
        format!(
            "[package]\nname='channel-game'\nversion='0.1.0'\nedition='2024'\n[workspace]\n[dependencies]\nengine-core={{path={:?}}}\nengine-project={{path={:?}}}\nengine-tooling={{path={:?},default-features=false}}\nserde_json='1'\n",
            engine_path("engine-core"),
            engine_path("engine-project"),
            engine_path("engine-tooling")
        ),
    )
    .unwrap();
    fs::write(game.join("src/lib.rs"), source).unwrap();
    let manifest = game.join("project.json");
    fs::write(&manifest, r#"{"schema":1,"name":"play channel","startup_scene":"main.scene.json","rust":{"manifest":"Cargo.toml"},"assets":[{"id":"asset:player","kind":"script","path":"src/lib.rs"}]}"#).unwrap();
    fs::write(game.join("main.scene.json"), r#"{"schema":1,"scene_id":"scene:main","entities":[{"id":"entity:player","name":"Player","components":{"Script":{"asset":"asset:player"}}}]}"#).unwrap();
    (temp, manifest)
}

fn shared_target() -> PathBuf {
    std::env::var_os("ENGINE_NATIVE_TARGET_DIR").map_or_else(
        || engine_root().join("target/native-generation-shared"),
        PathBuf::from,
    )
}

/// Plays the game, listens to `kind` and waits until it runs.
fn play(manifest: &Path, kind: &str) -> NativePlayHost {
    let mut host = NativePlayHost::with_mode(PlayMode::Headless).with_target_dir(shared_target());
    host.listen_play_messages(kind).unwrap();
    host.start(Project::load(manifest).unwrap()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(600);
    loop {
        match host.poll().unwrap() {
            PlayStatus::Compiling => thread::sleep(Duration::from_millis(25)),
            PlayStatus::Running => break,
            other => panic!("{other:?}"),
        }
        assert!(Instant::now() < deadline, "play compile timed out");
    }
    host
}

/// The body of the next message of `kind` from the game.
fn expect_message(host: &mut NativePlayHost, kind: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        assert!(Instant::now() < deadline, "no {kind}");
        match host.receive_play_message().unwrap() {
            Some((found, _, body)) if found == kind => return body,
            Some(_) => {}
            None => thread::sleep(Duration::from_millis(5)),
        }
    }
}

/// The launcher: plays the game and talks to it.
fn launch(manifest: &Path) {
    let mut host = play(manifest, "game.beat");
    let request = host.send_play_message("game.add", json!(41)).unwrap();
    let (mut ready, mut reply, mut beats) = (false, None::<Value>, 0);
    let deadline = Instant::now() + Duration::from_secs(60);
    while !ready || reply.is_none() || beats < 3 {
        assert!(Instant::now() < deadline, "{ready} {reply:?} {beats}");
        match host.receive_play_message().unwrap() {
            Some((kind, 0, _)) if kind == "engine.ready" => ready = true,
            Some((kind, 0, _)) if kind == "game.beat" => beats += 1,
            Some((kind, id, body)) if kind == "game.add" && id == request => reply = Some(body),
            Some(other) => panic!("{other:?}"),
            None => thread::sleep(Duration::from_millis(5)),
        }
    }
    assert_eq!(reply, Some(json!(42)));
    assert_eq!(host.poll().unwrap(), PlayStatus::Running);
    // Several beats wait in the queue when the game is stopped; they stay receivable.
    thread::sleep(Duration::from_secs(4));
    host.stop().unwrap();
    assert!(host.receive_play_message().unwrap().is_some());
    assert!(matches!(
        host.poll().unwrap(),
        PlayStatus::Stopped { success: true, .. }
    ));
}

#[test]
fn a_headless_play_session_exchanges_messages_while_the_game_prints() {
    if let Some(manifest) = std::env::var_os(LAUNCHER) {
        launch(Path::new(&manifest));
        return;
    }
    let _play = one_game_at_a_time();
    let (_temp, manifest) = game(GAME);
    let output = Command::new(std::env::current_exe().unwrap())
        .args([TEST, "--exact", "--nocapture"])
        .env(LAUNCHER, &manifest)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // The third beat leaves after 300 lines.
    for line in 0..300 {
        assert!(
            stdout.contains(&format!("game line {line}\n")),
            "line {line} is missing or changed:\n{stdout}"
        );
    }
    assert!(!stdout.contains("FWPC1"), "a frame reached the launcher");
}

#[cfg(windows)]
#[test]
fn a_program_with_inherited_stdin_starts_while_the_editor_is_idle() {
    let _play = one_game_at_a_time();
    let (_temp, manifest) = game(CHILD_GAME);
    let mut host = play(&manifest, "game.done");
    assert_eq!(expect_message(&mut host, "game.done"), json!(true));
    host.stop().unwrap();
}

#[test]
fn an_event_of_a_game_that_exited_is_received_after_the_stop_was_polled() {
    let _play = one_game_at_a_time();
    let (_temp, manifest) = game(EXIT_GAME);
    let mut host = play(&manifest, "game.level_complete");
    let deadline = Instant::now() + Duration::from_secs(60);
    while !matches!(host.poll().unwrap(), PlayStatus::Stopped { .. }) {
        assert!(Instant::now() < deadline, "the game did not exit");
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(expect_message(&mut host, "game.level_complete"), json!(7));
}

#[test]
fn only_a_successful_project_change_discards_unread_events_of_the_ended_game() {
    let _play = one_game_at_a_time();
    let (_first, manifest) = game(EXIT_GAME);
    let (_other, other) = game(GAME);
    let host = NativePlayHost::with_mode(PlayMode::Headless).with_target_dir(shared_target());
    let mut editor = engine_editor::EditorController::new(Box::new(host));
    editor.open(&manifest, false).unwrap();
    editor.listen_play_messages("game.level_complete").unwrap();
    editor.play().unwrap();
    let deadline = Instant::now() + Duration::from_secs(600);
    while editor.is_playing() {
        assert!(Instant::now() < deadline, "the first game did not exit");
        editor.poll().unwrap();
        thread::sleep(Duration::from_millis(10));
    }
    assert!(
        editor
            .open(manifest.with_extension("missing"), false)
            .is_err()
    );
    assert_eq!(
        editor.receive_play_message().unwrap().unwrap().0,
        "engine.ready"
    );
    editor.open(&other, false).unwrap();
    assert_eq!(editor.receive_play_message().unwrap(), None);
}
