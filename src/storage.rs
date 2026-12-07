use gtk::glib;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub difficulty: usize,
    pub sound: bool,
    pub music_volume: u32,
    pub effects_volume: u32,
    pub tutorial_shown: bool,
    pub controls_left: bool,
    pub level_page: u32,
    pub window_width: i32,
    pub window_height: i32,
    pub maximized: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            difficulty: 1,
            sound: true,
            music_volume: 40,
            effects_volume: 30,
            tutorial_shown: false,
            controls_left: false,
            level_page: 0,
            window_width: 900,
            window_height: 500,
            maximized: false,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DifficultyProgress {
    pub points: i32,
    pub total_points: i32,
    pub highest_unlocked: usize,
    pub highscores: BTreeMap<usize, i32>,
    pub unlocked_towers: BTreeSet<String>,
}

impl DifficultyProgress {
    pub fn highscore(&self, level: usize) -> i32 {
        self.highscores.get(&level).copied().unwrap_or(0)
    }

    pub fn tower_unlocked(&self, id: u32, level: usize) -> bool {
        self.unlocked_towers.contains(&format!("{id}:{level}"))
    }

    pub fn unlock_tower(&mut self, id: u32, level: usize) {
        self.unlocked_towers.insert(format!("{id}:{level}"));
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub difficulties: [DifficultyProgress; 3],
}

fn data_dir() -> PathBuf {
    glib::user_data_dir().join("machines-vs-machines")
}

fn load<T: for<'de> Deserialize<'de>>(name: &str) -> Option<T> {
    std::fs::read(data_dir().join(name))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
}

fn save<T: Serialize>(name: &str, value: &T) {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(json) = serde_json::to_vec_pretty(value) {
        let tmp = dir.join(format!("{name}.tmp"));
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(tmp, dir.join(name));
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        load("settings.json").unwrap_or_default()
    }

    pub fn save(&self) {
        save("settings.json", self);
    }
}

impl Progress {
    pub fn load() -> Self {
        load("progress.json").unwrap_or_default()
    }

    pub fn save(&self) {
        save("progress.json", self);
    }
}
