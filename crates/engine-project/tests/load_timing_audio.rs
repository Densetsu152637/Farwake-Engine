//! Load timing of audio clips (`EngineApp::load_timings`).
use engine_core::EngineApp;
use engine_project::{Project, Runtime, audio};
use serde_json::json;
use std::fs;

/// A mono 16-bit WAV file of `frames` frames at 48 kHz.
fn wav(frames: u32) -> Vec<u8> {
    let data_len = frames * 2;
    let mut out = Vec::new();
    out.extend(b"RIFF");
    out.extend((36 + data_len).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(48_000u32.to_le_bytes());
    out.extend(96_000u32.to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data_len.to_le_bytes());
    out.resize(out.len() + data_len as usize, 0);
    out
}

#[test]
fn an_audio_clip_load_records_read_and_decode_time() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::write(root.join("beep.wav"), wav(4_800)).unwrap();
    fs::write(
        root.join("scene.json"),
        json!({"schema": 1, "scene_id": "main", "entities": []}).to_string(),
    )
    .unwrap();
    fs::write(
        root.join("project.json"),
        json!({"schema": 1, "name": "timing", "startup_scene": "scene.json",
            "assets": [{"id": "beep", "kind": "audio", "path": "beep.wav"}]})
        .to_string(),
    )
    .unwrap();
    let mut runtime = Runtime::new(Project::load(root.join("project.json")).unwrap()).unwrap();
    let engine = engine_audio::AudioEngine::offline(Default::default()).unwrap();
    runtime.set_audio(engine.control()).unwrap();

    let path = fs::canonicalize(root.join("beep.wav")).unwrap();
    let count = || {
        EngineApp::load_timings()
            .iter()
            .filter(|r| r.path == path)
            .count()
    };
    let before = count();
    EngineApp::set_load_timing(true);
    audio::load_clip(runtime.app().world(), "beep").unwrap();

    assert_eq!(count(), before + 1);
    let record = EngineApp::load_timings()
        .into_iter()
        .rfind(|r| r.path == path)
        .unwrap();
    assert_eq!((record.kind, record.succeeded), ("audio", true));
    assert!(record.read_ns > 0 && record.decode_ns > 0, "{record:?}");

    // Empty files are rejected by the source size check before the codec runs.
    fs::write(&path, []).unwrap();
    let rejected = || {
        audio::load_clip(runtime.app().world(), "beep")
            .err()
            .unwrap()
            .diagnostics[0]
            .code
            .clone()
    };
    EngineApp::set_load_timing(false);
    assert_eq!(rejected(), "audio.decode.file_limit");
    assert_eq!(count(), before + 1);
    EngineApp::set_load_timing(true);
    assert_eq!(rejected(), "audio.decode.file_limit");
    EngineApp::set_load_timing(false);
    assert_eq!(count(), before + 2);
    let record = EngineApp::load_timings()
        .into_iter()
        .rfind(|r| r.path == path)
        .unwrap();
    assert!(!record.succeeded);
    assert_eq!(record.decode_ns, 0, "{record:?}");
}
