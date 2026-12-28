use crate::{DecodeLimits, MAX_WAV_BYTES, load_resident, load_resident_timed};
use std::{cell::RefCell, fs::File, io, path::PathBuf, time::Duration};

// Only a test opting in on this thread can count or fail a source read.
thread_local! {
    static PROBE: RefCell<Option<Probe>> = const { RefCell::new(None) };
}

struct Probe {
    requests: Vec<usize>,
    fail: bool,
}

pub(super) fn before_read(bytes: usize) -> io::Result<()> {
    PROBE.with_borrow_mut(|probe| {
        if let Some(probe) = probe {
            probe.requests.push(bytes);
            if probe.fail {
                return Err(io::Error::other("test source read failed"));
            }
        }
        Ok(())
    })
}

fn count_reads<T>(fail: bool, f: impl FnOnce() -> T) -> (T, Vec<usize>) {
    PROBE.set(Some(Probe {
        requests: Vec::new(),
        fail,
    }));
    let result = f();
    (result, PROBE.take().unwrap().requests)
}

struct Wav(PathBuf);

impl Wav {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "engine-audio-timing-{}-{}.wav",
            std::process::id(),
            crate::allocate_handle().unwrap()
        ));
        let file = File::create_new(&path).unwrap();
        let fixture = Self(path);
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut wav = hound::WavWriter::new(file, spec).unwrap();
        for sample in 0..24_000_i16 {
            wav.write_sample(sample).unwrap();
        }
        wav.finalize().unwrap();
        fixture
    }
}

impl Drop for Wav {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).unwrap();
    }
}

#[test]
fn timing_preserves_the_bounded_wav_reads_and_decoded_samples() {
    let wav = Wav::new();
    let limits = DecodeLimits::default();
    let (plain, requests) = count_reads(false, || load_resident(&wav.0, limits, MAX_WAV_BYTES));
    let ((timed, read, decode), measured) =
        count_reads(false, || load_resident_timed(&wav.0, limits, MAX_WAV_BYTES));
    assert_eq!(requests, measured);
    assert!(requests.len() >= 2 && requests.iter().all(|n| *n <= 32 * 1024));
    let clip = timed.unwrap();
    assert_eq!(clip.samples().len(), 24_000);
    assert_eq!(plain.unwrap().samples(), clip.samples());
    assert!(read > Duration::ZERO && decode > Duration::ZERO);
}

#[test]
fn size_rejection_and_initial_read_failure_keep_their_errors_without_decode_work() {
    let wav = Wav::new();
    for fail in [false, true] {
        let limits = if fail {
            DecodeLimits::default()
        } else {
            DecodeLimits {
                max_file_bytes: 512,
                ..Default::default()
            }
        };
        let (plain, requests) = count_reads(fail, || load_resident(&wav.0, limits, MAX_WAV_BYTES));
        let ((timed, _, decode), measured) =
            count_reads(fail, || load_resident_timed(&wav.0, limits, MAX_WAV_BYTES));
        let error = timed.unwrap_err();
        assert_eq!(error, plain.unwrap_err());
        assert_eq!(requests, measured);
        assert_eq!(decode, Duration::ZERO);
        if fail {
            assert!(!requests.is_empty());
        } else {
            assert!(requests.is_empty());
            assert_eq!(error.code(), "audio.decode.file_limit");
        }
    }
}
