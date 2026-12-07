use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShotType {
    Single,
    Beam,
    Radial,
    Charge,
    Animated,
}

#[derive(Clone, Debug)]
pub struct TowerConfig {
    pub cost: i32,
    pub image: String,
    pub base_size: u32,
    pub sprite_count: u32,
    pub start_frame: u32,
    pub animation_ms: u32,
    pub shot_image: String,
    pub shot_sound: String,
    pub shot_type: ShotType,
    pub damage: i32,
    pub radius: f64,
    pub shot_duration_ms: u32,
    pub shot_recovery_ms: u32,
    pub shot_lifetime_ms: u32,
    pub shot_count: u32,
    pub shot_center: (f64, f64),
    pub shot_start_distance: f64,
    pub slowdown: i32,
    pub locked: bool,
    pub unlock_points: i32,
    pub destroy_reward: i32,
}

#[derive(Clone, Debug)]
pub struct TowerTemplate {
    pub id: u32,
    pub name: String,
    pub configs: Vec<TowerConfig>,
}

#[derive(Clone, Debug)]
pub struct EnemyTemplate {
    pub name: String,
    pub image: String,
    pub base_size: u32,
    pub sprite_count: u32,
    pub animation_ms: u32,
    pub speed: i32,
    pub energy: i32,
    pub reward: i32,
}

#[derive(Clone, Debug)]
pub struct Wave {
    pub interval_ms: u32,
    pub enemies: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct Level {
    pub columns: usize,
    pub rows: usize,
    pub path: Vec<usize>,
    pub forbidden: Vec<usize>,
    pub start_money: i32,
    pub reward_points: i32,
    pub sound: String,
    pub waves: Vec<Wave>,
}

#[derive(Clone, Debug)]
pub struct Pack {
    pub name: String,
    pub copyright: String,
    pub title_sound: String,
    pub levels: Vec<Level>,
    pub towers: Vec<TowerTemplate>,
    pub enemies: BTreeMap<u32, EnemyTemplate>,
}

fn int(v: &Value, key: &str, default: i64) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(default)
}

fn float(v: &Value, key: &str, default: f64) -> f64 {
    v.get(key).and_then(Value::as_f64).unwrap_or(default)
}

fn string(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn read(path: &Path) -> Result<Value, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn tower_config(c: &Value) -> TowerConfig {
    let image = string(c, "image");
    let shot_image = c
        .get("shotImage")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| format!("shot-{image}"));
    let shot_type = match c.get("shotType").and_then(Value::as_str) {
        Some("beam") => ShotType::Beam,
        Some("radial") => ShotType::Radial,
        Some("charge") => ShotType::Charge,
        Some("animated") => ShotType::Animated,
        _ => ShotType::Single,
    };
    let shot_duration_ms = int(c, "shotDuration", 200) as u32;
    let center = c.get("shotCenter");
    TowerConfig {
        cost: int(c, "cost", 0) as i32,
        image,
        base_size: int(c, "imageBaseSize", 256) as u32,
        sprite_count: int(c, "spriteCount", 1).max(1) as u32,
        start_frame: int(c, "startFrame", 0) as u32,
        animation_ms: int(c, "animationDuration", 1000) as u32,
        shot_image,
        shot_sound: string(c, "shotSound"),
        shot_type,
        damage: int(c, "damage", 0) as i32,
        radius: float(c, "radius", 1.0),
        shot_duration_ms,
        shot_recovery_ms: int(c, "shotRecovery", 600) as u32,
        shot_lifetime_ms: int(c, "shotLifetime", shot_duration_ms as i64) as u32,
        shot_count: int(c, "shotCount", 1) as u32,
        shot_center: center
            .map(|c| (float(c, "x", 128.0), float(c, "y", 32.0)))
            .unwrap_or((128.0, 32.0)),
        shot_start_distance: float(c, "shotStartDistance", 0.0),
        slowdown: int(c, "slowdown", 0) as i32,
        locked: c.get("locked").and_then(Value::as_bool).unwrap_or(false),
        unlock_points: int(c, "unlockPoints", 0) as i32,
        destroy_reward: int(c, "destroyReward", 0) as i32,
    }
}

fn ints(v: &Value, key: &str) -> Vec<i64> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_i64).collect())
        .unwrap_or_default()
}

impl Pack {
    pub fn load(dir: &Path) -> Result<Pack, String> {
        let meta = read(&dir.join("levelpack.json"))?;
        let towers = read(&dir.join("towers.json"))?
            .as_array()
            .ok_or("towers.json: not a list")?
            .iter()
            .map(|t| TowerTemplate {
                id: int(t, "id", 0) as u32,
                name: string(t, "name"),
                configs: t
                    .get("configs")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().map(tower_config).collect())
                    .unwrap_or_default(),
            })
            .filter(|t| !t.configs.is_empty())
            .collect();
        let enemies = read(&dir.join("enemies.json"))?
            .as_array()
            .ok_or("enemies.json: not a list")?
            .iter()
            .map(|e| {
                (
                    int(e, "id", 0) as u32,
                    EnemyTemplate {
                        name: string(e, "description"),
                        image: string(e, "image"),
                        base_size: int(e, "imageBaseSize", 256) as u32,
                        sprite_count: int(e, "spriteCount", 1).max(1) as u32,
                        animation_ms: int(e, "animationDuration", 1000) as u32,
                        speed: int(e, "speed", 1) as i32,
                        energy: int(e, "energy", 1) as i32,
                        reward: int(e, "reward", 0) as i32,
                    },
                )
            })
            .collect();
        let mut levels = Vec::new();
        let mut n = 1;
        loop {
            let path = dir.join(format!("levels/level{n}.json"));
            if !path.exists() {
                break;
            }
            let l = read(&path)?;
            let board = l.get("board").ok_or(format!("level {n}: no board"))?;
            levels.push(Level {
                columns: int(board, "columns", 10) as usize,
                rows: int(board, "rows", 5) as usize,
                path: ints(board, "fieldsOnPath")
                    .into_iter()
                    .map(|i| i as usize)
                    .collect(),
                forbidden: ints(board, "forbiddenFields")
                    .into_iter()
                    .map(|i| i as usize)
                    .collect(),
                start_money: int(&l, "startMoney", 0) as i32,
                reward_points: int(&l, "rewardPoints", 3) as i32,
                sound: string(&l, "soundFile"),
                waves: l
                    .get("waves")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .map(|w| Wave {
                                interval_ms: int(w, "interval", 1000) as u32,
                                enemies: ints(w, "enemies").into_iter().map(|i| i as u32).collect(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            });
            n += 1;
        }
        Ok(Pack {
            name: string(&meta, "name"),
            copyright: string(&meta, "copyright"),
            title_sound: string(&meta, "titleSound"),
            levels,
            towers,
            enemies,
        })
    }

    pub fn total_points(&self) -> i32 {
        self.levels.iter().map(|l| l.reward_points).sum()
    }
}
