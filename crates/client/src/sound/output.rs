//! The output device is optional. One producer (the game) and one consumer (the device callback).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use rtrb::{Producer, RingBuffer};

use super::bank::Bank;
use super::mixer::Mixer;
use super::{Levels, Mix, Play, Sounds};

// One queue keeps positions, cuts and plays in order. It costs about 40 KiB at startup.
#[expect(clippy::large_enum_variant, reason = "Boxing a mix would deallocate on the audio thread")]
enum Message {
    Mix(Mix),
    Play(Play),
}

struct Device {
    _stream: cpal::Stream,
    failed: Arc<AtomicBool>,
    send: Producer<Message>,
}

impl Device {
    fn open(bank: Arc<Bank>) -> Result<Self, cpal::Error> {
        let device = cpal::default_host().default_output_device().ok_or(cpal::ErrorKind::DeviceNotAvailable)?;
        let config = device.default_output_config()?;
        match config.sample_format() {
            SampleFormat::F32 => Self::start::<f32>(device, config.into(), bank),
            SampleFormat::F64 => Self::start::<f64>(device, config.into(), bank),
            SampleFormat::I16 => Self::start::<i16>(device, config.into(), bank),
            SampleFormat::U16 => Self::start::<u16>(device, config.into(), bank),
            SampleFormat::I24 => Self::start::<cpal::I24>(device, config.into(), bank),
            SampleFormat::I32 => Self::start::<i32>(device, config.into(), bank),
            SampleFormat::U32 => Self::start::<u32>(device, config.into(), bank),
            SampleFormat::I8 => Self::start::<i8>(device, config.into(), bank),
            SampleFormat::U8 => Self::start::<u8>(device, config.into(), bank),
            SampleFormat::I64 => Self::start::<i64>(device, config.into(), bank),
            SampleFormat::U64 => Self::start::<u64>(device, config.into(), bank),
            format => Err(cpal::Error::with_message(cpal::ErrorKind::Other, format!("unsupported sound format {format:?}"))),
        }
    }

    fn start<T: SizedSample + FromSample<f32>>(device: cpal::Device, config: StreamConfig, bank: Arc<Bank>) -> Result<Self, cpal::Error> {
        let channels = usize::from(config.channels);
        let (send, mut receive) = RingBuffer::new(128);
        let failed = Arc::new(AtomicBool::new(false));
        let error = failed.clone();
        let mut mixer = Mixer::new(bank, config.sample_rate);
        let stream = device.build_output_stream(
            config,
            move |samples: &mut [T], _| {
                while let Ok(message) = receive.pop() {
                    match message {
                        Message::Mix(mix) => mixer.set(mix),
                        Message::Play(play) => mixer.play(play),
                    }
                }
                for frame in samples.chunks_exact_mut(channels) {
                    let pair = mixer.next();
                    if channels == 1 {
                        frame[0] = T::from_sample(pair.element_sum() * 0.5);
                    } else {
                        frame[0] = T::from_sample(pair.x);
                        frame[1] = T::from_sample(pair.y);
                        frame[2..].fill(T::from_sample(0.0));
                    }
                }
            },
            move |why| {
                use cpal::ErrorKind::{DeviceChanged, RealtimeDenied, Xrun};
                if !matches!(why.kind(), DeviceChanged | RealtimeDenied | Xrun) {
                    error.store(true, Ordering::Relaxed);
                }
            },
            None,
        )?;
        stream.play()?;
        Ok(Self { _stream: stream, send, failed })
    }
}

pub struct Audio {
    bank: Arc<Bank>,
    device: Option<Device>,
    retry: Instant,
    settings: Option<PathBuf>,
    levels: Levels,
    volume: u8,
    muted: bool,
    focused: bool,
    latest: Mix,
}

impl Audio {
    pub fn new(assets: &Path, folder: Option<PathBuf>) -> Self {
        let mut audio = Self::prepare(assets, folder);
        audio.connect(true);
        audio
    }

    fn prepare(assets: &Path, folder: Option<PathBuf>) -> Self {
        let settings = folder.map(|path| path.join("volume.txt"));
        let saved = settings.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        let mut fields = saved.split_whitespace();
        let volume = fields.next().and_then(|s| s.parse::<u8>().ok()).unwrap_or(100).min(100);
        let muted = fields.next() == Some("muted");
        let levels = Levels::read(assets).unwrap_or_else(|error| {
            eprintln!("Using default sound levels: {error}");
            Levels::default()
        });
        let bank = Arc::new(Bank::load(assets));
        Self { bank, device: None, retry: Instant::now(), settings, levels, volume, muted, focused: true, latest: Mix::default() }
    }

    fn connect(&mut self, first: bool) {
        self.device = None;
        match Device::open(self.bank.clone()) {
            Ok(device) => {
                self.device = Some(device);
                println!("{}", self.status());
            }
            Err(error) => {
                self.retry = Instant::now() + Duration::from_secs(5);
                if first {
                    eprintln!("Running without sound: {error}");
                }
            }
        }
    }

    pub fn reload(&mut self, assets: &Path) -> std::io::Result<()> {
        self.levels = Levels::read(assets)?;
        Ok(())
    }

    pub fn focus(&mut self, focused: bool) {
        self.focused = focused;
        // Redraws may stop as soon as this window loses focus.
        self.send_levels();
    }

    /// A preference belongs to the listener, independent of the world save.
    pub fn adjust(&mut self, change: i8) -> String {
        if change == 0 {
            self.muted = !self.muted;
        } else {
            self.volume = self.volume.saturating_add_signed(change).min(100);
            self.muted = false;
        }
        self.send_levels();
        if let Some(path) = &self.settings
            && let Some(folder) = path.parent()
        {
            let text = format!("{} {}\n", self.volume, if self.muted { "muted" } else { "on" });
            if let Err(error) = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(path, text)) {
                eprintln!("Could not save volume: {error}");
            }
        }
        self.status()
    }

    pub fn status(&self) -> String {
        let note = if self.device.is_none() {
            " (no output device)"
        } else if self.bank.missing > 0 {
            " (missing recordings)"
        } else if self.muted {
            " (muted)"
        } else {
            ""
        };
        format!("Sound {}%{note}", self.volume)
    }

    fn levels(&self) -> Levels {
        let mut levels = self.levels;
        let silent = self.muted || (!self.focused && levels.mute_unfocused);
        levels.master *= if silent { 0.0 } else { (f32::from(self.volume) * 0.01).powi(2) };
        levels
    }

    fn send_levels(&mut self) {
        let levels = self.levels();
        if let Some(device) = self.device.as_mut() {
            let _ = device.send.push(Message::Mix(Mix { levels, ..self.latest }));
        }
    }

    pub(super) fn update(&mut self, mix: Mix, sounds: &mut Sounds) {
        self.latest = mix;
        if self.device.as_ref().map_or_else(|| Instant::now() >= self.retry, |d| d.failed.load(Ordering::Relaxed)) {
            self.connect(false);
        }
        self.send_levels();
        if let Some(device) = self.device.as_mut() {
            for play in sounds.events.list.drain(..) {
                let _ = device.send.push(Message::Play(play));
            }
        } else {
            sounds.events.list.clear();
        }
    }
}

#[cfg(test)]
#[test]
fn volume_mute_focus_and_reload_are_independent() {
    let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"));
    let mut audio = Audio::prepare(assets, None);
    audio.levels = Levels::default();
    let full = audio.levels().master;
    audio.adjust(-50);
    assert_eq!(audio.levels().master, full * 0.25);
    audio.focus(false);
    assert_eq!(audio.levels().master, 0.0);
    audio.levels.mute_unfocused = false;
    assert_eq!(audio.levels().master, full * 0.25);
    audio.adjust(0);
    audio.focus(true);
    audio.reload(assets).unwrap();
    assert_eq!(audio.levels().master, 0.0);
    assert!(audio.reload(&assets.join("sounds")).is_err());
    audio.adjust(5);
    assert_eq!(audio.volume, 55);
    assert!(!audio.muted);
    assert!((audio.levels().master - Levels::read(assets).unwrap().master * 0.55f32.powi(2)).abs() < 1e-5);
}

#[cfg(test)]
#[test]
#[ignore = "requires a real default audio device"]
fn output_device_consumes_silent_frames() {
    let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"));
    let mut audio = Audio::new(assets, None);
    audio.focus(false);
    audio.muted = true;
    audio.send_levels();
    let device = audio.device.expect("no output stream");
    let timeout = Instant::now() + Duration::from_secs(3);
    while device.send.slots() < device.send.buffer().capacity() && Instant::now() < timeout {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(device.send.slots(), device.send.buffer().capacity());
    assert!(!device.failed.load(Ordering::Relaxed));
}
