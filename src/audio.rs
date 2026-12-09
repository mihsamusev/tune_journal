//! Plays bounces through the default output device (design 5.2), on rodio's own audio thread. Behind
//! a trait so the controller is tested with a fake (S3).
#![expect(
    clippy::disallowed_types,
    reason = "S3: audio adapter; reads the bounce file it plays"
)]

use std::fs::File;
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::source::SeekError;
use rodio::{Decoder, DeviceSinkBuilder, DeviceSinkError, MixerDeviceSink, Player, Source};

/// Plays one audio file at a time.
///
/// Every start, including a seek, opens the file again at the wanted position. That keeps the
/// adapter free of state the controller would have to mirror, and it costs a few milliseconds.
pub trait AudioPlayer {
    /// Stops whatever plays and plays `path` from `from`. Returns its length, if the file tells.
    fn play(&mut self, path: &Path, from: Duration) -> Result<Option<Duration>, PlayError>;
    /// Stops playback. Nothing is kept: the next [`play`](Self::play) names the file and position.
    fn stop(&mut self);
    /// How far into the file playback is.
    fn position(&self) -> Duration;
    /// The file has played to its end, or nothing plays.
    fn finished(&self) -> bool;
    /// Why the output device failed since the last call (e.g. headphones unplugged). Playback has
    /// then stopped, and the next play opens the default device again.
    fn take_error(&mut self) -> Option<PlayError>;
}

/// The real player. The output device opens on the first play, so starting the app (and every test
/// and CI run) needs no sound hardware.
#[derive(Default)]
pub struct RodioPlayer {
    device: Option<MixerDeviceSink>,
    playing: Option<Playing>,
    /// Set from the audio thread when the device reports an error.
    device_error: Arc<Mutex<Option<String>>>,
}

struct Playing {
    player: Player,
    /// Where the file was started; rodio counts from there.
    from: Duration,
}

impl std::fmt::Debug for RodioPlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RodioPlayer")
            .field("device_open", &self.device.is_some())
            .field("playing", &self.playing.is_some())
            .finish_non_exhaustive()
    }
}

impl RodioPlayer {
    fn device(&mut self) -> Result<&MixerDeviceSink, PlayError> {
        let device = if let Some(device) = self.device.take() {
            device
        } else {
            let slot = Arc::clone(&self.device_error);
            let mut device = DeviceSinkBuilder::from_default_device()
                .map_err(PlayError::Device)?
                // rodio's own callback only prints; this one is read on the next frame.
                .with_error_callback(move |error| {
                    if let Ok(mut slot) = slot.lock() {
                        slot.get_or_insert_with(|| error.to_string());
                    }
                })
                .open_sink_or_fallback()
                .map_err(PlayError::Device)?;
            // rodio prints a line to stderr when the device closes; the app quitting is not news.
            device.log_on_drop(false);
            device
        };
        Ok(self.device.insert(device))
    }
}

impl AudioPlayer for RodioPlayer {
    fn play(&mut self, path: &Path, from: Duration) -> Result<Option<Duration>, PlayError> {
        self.stop();
        let decoder = open(path, from)?;
        let duration = decoder.total_duration();
        let player = Player::connect_new(self.device()?.mixer());
        player.append(decoder);
        self.playing = Some(Playing { player, from });
        Ok(duration)
    }

    fn stop(&mut self) {
        // Dropping rodio's player stops it.
        self.playing = None;
    }

    fn position(&self) -> Duration {
        self.playing.as_ref().map_or(Duration::ZERO, |playing| {
            playing.from + playing.player.get_pos()
        })
    }

    fn finished(&self) -> bool {
        self.playing
            .as_ref()
            .is_none_or(|playing| playing.player.empty())
    }

    fn take_error(&mut self) -> Option<PlayError> {
        let reason = self.device_error.lock().ok()?.take()?;
        self.playing = None;
        self.device = None;
        Some(PlayError::DeviceLost { reason })
    }
}

/// The length of the audio file at `path`, as the decoder tells it: from the file's header, or
/// estimated from its size when it has none. `None` when the decoder cannot tell.
///
/// [`PlayError::File`] means the file could not be opened (it may open later); any other error
/// that it is not audio the decoder can read.
pub fn length(path: &Path) -> Result<Option<Duration>, PlayError> {
    Ok(open(path, Duration::ZERO)?.total_duration())
}

/// Decodes `path`, positioned at `from`. Seeking here, before rodio takes the decoder, does not wait
/// on the audio thread.
fn open(path: &Path, from: Duration) -> Result<Decoder<BufReader<File>>, PlayError> {
    let file = File::open(path).map_err(|source| PlayError::File {
        path: path.to_owned(),
        source,
    })?;
    // The byte length lets the decoder work out the duration of files without a length header.
    let byte_len = file
        .metadata()
        .map_err(|source| PlayError::File {
            path: path.to_owned(),
            source,
        })?
        .len();
    let mut builder = Decoder::builder()
        .with_data(BufReader::new(file))
        .with_byte_len(byte_len);
    if let Some(extension) = path.extension().and_then(|extension| extension.to_str()) {
        builder = builder.with_hint(extension);
    }
    let mut decoder = builder.build().map_err(|source| PlayError::Decode {
        path: path.to_owned(),
        source,
    })?;
    if !from.is_zero() {
        decoder.try_seek(from).map_err(|source| PlayError::Seek {
            path: path.to_owned(),
            source,
        })?;
    }
    Ok(decoder)
}

/// A bounce cannot be played.
#[derive(Debug, thiserror::Error)]
pub enum PlayError {
    /// The file cannot be opened (e.g. it was renamed meanwhile).
    #[error("cannot play {}", path.display())]
    File {
        /// The file.
        path: PathBuf,
        /// The I/O error.
        source: io::Error,
    },
    /// The file is not audio the player can decode.
    #[error("cannot play {}", path.display())]
    Decode {
        /// The file.
        path: PathBuf,
        /// What the decoder said.
        source: rodio::decoder::DecoderError,
    },
    /// The position cannot be reached in the file.
    #[error("cannot play {} from that position", path.display())]
    Seek {
        /// The file.
        path: PathBuf,
        /// What the decoder said.
        source: SeekError,
    },
    /// The default output device cannot be opened.
    #[error("cannot open the audio output")]
    Device(#[source] DeviceSinkError),
    /// The output device failed while playing (e.g. headphones unplugged).
    #[error("the audio output stopped: {reason}")]
    DeviceLost {
        /// What the device reported.
        reason: String,
    },
}

#[cfg(test)]
#[expect(clippy::disallowed_types, reason = "X3: fixtures in tempdir")]
mod tests {
    use std::io::Write;

    use super::*;

    /// A mono 16-bit WAV of `seconds` of silence at 8 kHz.
    fn wav(dir: &Path, seconds: u32) -> PathBuf {
        let rate: u32 = 8_000;
        let data_len = rate * 2 * seconds;
        let mut bytes = Vec::new();
        bytes.extend(b"RIFF");
        bytes.extend((36 + data_len).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes()); // PCM
        bytes.extend(1u16.to_le_bytes()); // mono
        bytes.extend(rate.to_le_bytes());
        bytes.extend((rate * 2).to_le_bytes());
        bytes.extend(2u16.to_le_bytes());
        bytes.extend(16u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(data_len.to_le_bytes());
        bytes.resize(bytes.len() + data_len as usize, 0);
        let path = dir.join("a v1.wav");
        File::create(&path).unwrap().write_all(&bytes).unwrap();
        path
    }

    /// Silent mp3s made with ffmpeg (`anullsrc`, 22.05 kHz mono, 1 s): one with the usual length
    /// header, one without (`-write_xing 0`), whose length the decoder estimates from its size.
    fn mp3(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    #[test]
    fn a_bounce_opens_with_its_length() {
        let dir = tempfile::tempdir().unwrap();
        for (path, length) in [
            (wav(dir.path(), 3), Duration::from_secs(3)),
            (mp3("silence v1.mp3"), Duration::from_secs(1)),
            (
                mp3("silence no header v1.mp3"),
                Duration::from_millis(1_071),
            ),
        ] {
            let decoder = open(&path, Duration::ZERO).unwrap();
            let opened = decoder.total_duration().unwrap();
            let off = opened.abs_diff(length);
            assert!(off < Duration::from_millis(1), "{path:?}: {opened:?}");
        }
    }

    #[test]
    fn the_length_of_a_bounce_is_read_from_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let lengths = [
            wav(dir.path(), 3),
            mp3("silence v1.mp3"),
            mp3("silence no header v1.mp3"),
        ]
        .map(|path| length(&path).unwrap().map(|length| length.as_millis()));
        assert_eq!(lengths, [Some(3_000), Some(1_000), Some(1_071)]);
    }

    #[test]
    fn a_file_that_is_not_audio_has_no_length() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes v1.mp3");
        File::create(&path)
            .unwrap()
            .write_all(b"not audio")
            .unwrap();
        assert!(matches!(length(&path), Err(PlayError::Decode { .. })));
    }

    #[test]
    fn a_bounce_opens_part_way_in_and_at_its_very_end() {
        let dir = tempfile::tempdir().unwrap();
        // One second of 8 kHz mono is left.
        let decoder = open(&wav(dir.path(), 3), Duration::from_secs(2)).unwrap();
        assert_eq!(decoder.count(), 8_000);
        // Its very end, where holding → stops: nothing left, but not an error.
        let decoder = open(&wav(dir.path(), 3), Duration::from_secs(3)).unwrap();
        assert_eq!(decoder.count(), 0);
        for name in ["silence v1.mp3", "silence no header v1.mp3"] {
            let path = mp3(name);
            let length = open(&path, Duration::ZERO)
                .unwrap()
                .total_duration()
                .unwrap();
            // Half of 22.05 kHz mono, give or take a frame.
            let half = open(&path, length / 2).unwrap().count();
            assert!(half.abs_diff(11_800) < 1_200, "{name}: {half} samples left");
            // The slider's far right end: nothing left, but not an error.
            let end = open(&path, length).unwrap().count();
            assert!(end < 100, "{name}: {end} samples left");
        }
    }

    #[test]
    fn a_missing_or_non_audio_file_says_which_file() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone v1.mp3");
        let Err(error) = open(&gone, Duration::ZERO) else {
            panic!("opened a missing file");
        };
        assert!(matches!(error, PlayError::File { .. }), "{error:?}");
        assert!(error.to_string().contains("gone v1.mp3"), "{error}");
        let text = dir.path().join("notes v1.mp3");
        File::create(&text)
            .unwrap()
            .write_all(b"not audio")
            .unwrap();
        let Err(error) = open(&text, Duration::ZERO) else {
            panic!("decoded text as audio");
        };
        assert!(matches!(error, PlayError::Decode { .. }), "{error:?}");
        assert!(error.to_string().contains("notes v1.mp3"), "{error}");
    }

    /// Plays through the real output device. Opt-in (`cargo test -- --ignored`): CI has no sound
    /// card, and a test should not make noise unasked. The file is silence.
    #[test]
    #[ignore = "needs an audio output device"]
    fn plays_through_the_default_device_and_reports_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = wav(dir.path(), 1);
        let mut player = RodioPlayer::default();
        assert!(player.finished());
        let length = player.play(&path, Duration::from_millis(500)).unwrap();
        assert_eq!(length, Some(Duration::from_secs(1)));
        assert!(!player.finished());
        // rodio's own wait, so the test needs no sleep of its own (X4).
        if let Some(playing) = &player.playing {
            playing.player.sleep_until_end();
        }
        // Started half a second in, it ends at the file's end: the start is counted once.
        let end = player.position();
        let file_end = Duration::from_millis(900)..=Duration::from_millis(1_050);
        assert!(file_end.contains(&end), "{end:?}");
        assert!(player.finished());
    }
}
