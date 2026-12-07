use rodio::buffer::SamplesBuffer;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const VOICES: usize = 3;

struct Effect {
    samples: SamplesBuffer,
    length: Duration,
    started: Vec<Instant>,
}

#[derive(Default)]
pub struct Audio {
    enabled: Cell<bool>,
    music_volume: Cell<f32>,
    effects_volume: Cell<f32>,
    suspended: Cell<bool>,
    device: OnceCell<Option<MixerDeviceSink>>,
    music: RefCell<Option<(PathBuf, Player)>>,
    wanted: RefCell<Option<PathBuf>>,
    effects: RefCell<HashMap<PathBuf, Option<Effect>>>,
}

impl Audio {
    fn device(&self) -> Option<&MixerDeviceSink> {
        self.device
            .get_or_init(|| match DeviceSinkBuilder::open_default_sink() {
                Ok(mut d) => {
                    d.log_on_drop(false);
                    Some(d)
                }
                Err(e) => {
                    eprintln!("no audio output: {e}");
                    None
                }
            })
            .as_ref()
    }

    pub fn configure(&self, enabled: bool, music: u32, effects: u32) {
        self.enabled.set(enabled);
        self.music_volume.set(music as f32 / 100.0);
        self.effects_volume.set(effects as f32 / 100.0);
        if let Some((_, p)) = self.music.borrow().as_ref() {
            p.set_volume(self.music_volume.get());
        }
        self.refresh();
    }

    pub fn set_music(&self, path: Option<PathBuf>) {
        self.wanted.replace(path);
        self.refresh();
    }

    pub fn suspend(&self, suspended: bool) {
        self.suspended.set(suspended);
        self.refresh();
    }

    fn refresh(&self) {
        let wanted = self.wanted.borrow().clone();
        let play = self.enabled.get() && !self.suspended.get();
        let mut cur = self.music.borrow_mut();
        if cur.as_ref().map(|c| &c.0) != wanted.as_ref() {
            *cur = None;
            if let Some(p) = wanted.filter(|p| p.exists())
                && let Some(device) = self.device()
                && let Ok(file) = File::open(&p)
                && let Ok(source) = Decoder::new_looped(BufReader::new(file))
            {
                let player = Player::connect_new(device.mixer());
                player.pause();
                player.set_volume(self.music_volume.get());
                player.append(source);
                *cur = Some((p, player));
            }
        }
        if let Some((_, p)) = cur.as_ref() {
            if play {
                p.play();
            } else {
                p.pause();
            }
        }
    }

    fn load(path: &Path) -> Option<Effect> {
        let decoder = Decoder::try_from(File::open(path).ok()?).ok()?;
        let (channels, rate) = (decoder.channels(), decoder.sample_rate());
        let data: Vec<f32> = decoder.collect();
        let samples = SamplesBuffer::new(channels, rate, data);
        let length = samples.total_duration().unwrap_or(Duration::from_secs(1));
        Some(Effect {
            samples,
            length,
            started: Vec::new(),
        })
    }

    pub fn effect(&self, path: PathBuf) {
        if !self.enabled.get() || self.suspended.get() {
            return;
        }
        let Some(device) = self.device() else { return };
        let mut cache = self.effects.borrow_mut();
        let Some(effect) = cache
            .entry(path.clone())
            .or_insert_with(|| Self::load(&path))
        else {
            return;
        };
        let now = Instant::now();
        effect.started.retain(|t| now - *t < effect.length);
        if effect.started.len() >= VOICES {
            return;
        }
        effect.started.push(now);
        device
            .mixer()
            .add(effect.samples.clone().amplify(self.effects_volume.get()));
    }
}
