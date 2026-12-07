use super::pack::{Level, Pack, ShotType};
use std::collections::VecDeque;
use std::rc::Rc;

pub const TPS: i32 = 25;
const STEP: f64 = 1.0 / 37.0;
const START_LIVES: i32 = 10;
const REMOVAL_TICKS: i32 = TPS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Difficulty {
        Self::ALL[i.min(2)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Running,
    Paused,
    Won,
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    Right,
    Left,
    Down,
    Up,
}

impl Facing {
    pub fn row(self) -> u32 {
        self as u32
    }
}

#[derive(Clone, Debug)]
pub struct Anim {
    pub frame: u32,
    count: u32,
    start: u32,
    ticks_per_frame: i32,
    ticks_left: i32,
    frames_left: u32,
}

impl Anim {
    fn new(count: u32, duration_ms: u32, start: u32) -> Anim {
        let tpf = (duration_ms / count.max(1)) as i32 * TPS / 1000;
        Anim {
            frame: start % count.max(1),
            count: count.max(1),
            start: start % count.max(1),
            ticks_per_frame: tpf,
            ticks_left: tpf,
            frames_left: 0,
        }
    }

    fn advance(&mut self) {
        self.frame = (self.frame + 1) % self.count;
    }

    fn tick_loop(&mut self) {
        self.ticks_left -= 1;
        if self.ticks_left <= 0 && self.count > 1 {
            self.advance();
            self.ticks_left = self.ticks_per_frame;
        }
    }

    fn tick_on_demand(&mut self) {
        if self.frames_left == 0 {
            return;
        }
        self.ticks_left -= 1;
        if self.ticks_left <= 0 && self.count > 1 {
            if self.frames_left > 1 {
                self.advance();
            }
            self.ticks_left = self.ticks_per_frame;
            self.frames_left -= 1;
        }
    }

    fn play(&mut self) {
        self.frames_left = self.count;
        self.ticks_left = self.ticks_per_frame;
    }

    fn reset(&mut self) {
        self.frame = self.start;
    }
}

#[derive(Clone, Debug)]
pub struct Tower {
    pub template: usize,
    pub level: usize,
    recovery: i32,
    charging: i32,
    pub anim: Anim,
}

#[derive(Clone, Debug)]
struct Hit {
    ticks: i32,
    damage: i32,
    slowdown: i32,
}

#[derive(Clone, Debug)]
pub struct Enemy {
    pub id: u64,
    pub template: u32,
    step: usize,
    pub progress: f64,
    pub travelled: f64,
    speed: i32,
    pub energy: i32,
    pub max_energy: i32,
    reward: i32,
    pub running: bool,
    pub released: bool,
    pub exited: bool,
    pub facing: Facing,
    removal: Option<i32>,
    hits: Vec<Hit>,
    slows: Vec<(i32, i32)>,
    pub anim: Anim,
}

#[derive(Clone, Copy, Debug)]
pub enum Target {
    Enemy(u64),
    Offset(f64, f64),
}

#[derive(Clone, Debug)]
pub struct Shot {
    pub image: String,
    pub base_size: u32,
    pub start: (f64, f64),
    pub start_distance: f64,
    pub target: Target,
    pub moving: bool,
    pub animated: bool,
    pub duration_ms: f64,
    pub lifetime_ms: f64,
    pub elapsed_ms: f64,
    pub spin: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    ShotSound(String),
    Explosion(f64, f64),
    LifeLost,
    Won,
    Lost,
}

pub struct Game {
    pub pack: Rc<Pack>,
    pub level_index: usize,
    pub level: Level,
    pub difficulty: Difficulty,
    pub status: Status,
    pub money: i32,
    pub lives: i32,
    pub current_wave: i32,
    pub speed: i32,
    pub towers: Vec<Option<Tower>>,
    pub enemies: Vec<Enemy>,
    pub shots: Vec<Shot>,
    pub events: Vec<Event>,
    pub locked: Vec<Vec<bool>>,
    waiting: VecDeque<u64>,
    next_id: u64,
    ticks_to_next_wave: i32,
    ticks_to_next_enemy: i32,
    rng: u64,
}

impl Game {
    pub fn new(
        pack: Rc<Pack>,
        level_index: usize,
        difficulty: Difficulty,
        locked: Vec<Vec<bool>>,
    ) -> Game {
        let level = pack.levels[level_index].clone();
        let fields = level.columns * level.rows;
        Game {
            money: level.start_money,
            level,
            pack,
            level_index,
            difficulty,
            status: Status::Running,
            lives: START_LIVES,
            current_wave: -1,
            speed: 1,
            towers: vec![None; fields],
            enemies: Vec::new(),
            shots: Vec::new(),
            events: Vec::new(),
            locked,
            waiting: VecDeque::new(),
            next_id: 1,
            ticks_to_next_wave: 6 * TPS,
            ticks_to_next_enemy: -1,
            rng: 0x9e37_79b9_7f4a_7c15 ^ level_index as u64,
        }
    }

    pub fn columns(&self) -> usize {
        self.level.columns
    }

    pub fn rows(&self) -> usize {
        self.level.rows
    }

    pub fn field_xy(&self, field: usize) -> (f64, f64) {
        (
            (field % self.level.columns) as f64,
            (field / self.level.columns) as f64,
        )
    }

    pub fn on_path(&self, field: usize) -> bool {
        self.level.path.contains(&field)
    }

    pub fn tower_allowed(&self, field: usize) -> bool {
        field < self.towers.len() && !self.on_path(field) && !self.level.forbidden.contains(&field)
    }

    pub fn waves(&self) -> usize {
        self.level.waves.len()
    }

    pub fn secs_to_next_wave(&self) -> i32 {
        if self.ticks_to_next_wave > 0 {
            self.ticks_to_next_wave / TPS
        } else {
            0
        }
    }

    pub fn earned_points(&self) -> i32 {
        self.lives * self.level.reward_points / START_LIVES
    }

    fn random(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn tower_cost(&self, template: usize) -> i32 {
        self.pack.towers[template].configs[0].cost
    }

    pub fn can_build(&self, field: usize, template: usize) -> bool {
        self.tower_allowed(field)
            && self.towers[field].is_none()
            && !self.locked[template][0]
            && self.money >= self.tower_cost(template)
    }

    pub fn build(&mut self, field: usize, template: usize) -> bool {
        if !self.can_build(field, template) {
            return false;
        }
        self.money -= self.tower_cost(template);
        let c = &self.pack.towers[template].configs[0];
        self.towers[field] = Some(Tower {
            template,
            level: 0,
            recovery: 0,
            charging: -1,
            anim: Anim::new(c.sprite_count, c.animation_ms, c.start_frame),
        });
        true
    }

    pub fn upgrade_cost(&self, field: usize) -> Option<i32> {
        let t = self.towers.get(field)?.as_ref()?;
        let c = self.pack.towers[t.template].configs.get(t.level + 1)?;
        Some(c.cost)
    }

    pub fn can_upgrade(&self, field: usize) -> bool {
        let Some(Some(t)) = self.towers.get(field) else {
            return false;
        };
        let configs = &self.pack.towers[t.template].configs;
        t.level + 1 < configs.len()
            && !self.locked[t.template][t.level + 1]
            && self.money >= configs[t.level + 1].cost
    }

    pub fn upgrade(&mut self, field: usize) -> bool {
        if !self.can_upgrade(field) {
            return false;
        }
        let t = self.towers[field].as_mut().unwrap();
        let c = &self.pack.towers[t.template].configs[t.level + 1];
        self.money -= c.cost;
        t.level += 1;
        let start = t.anim.frame;
        t.anim = Anim::new(c.sprite_count, c.animation_ms, c.start_frame);
        if c.shot_type != ShotType::Charge && c.shot_type != ShotType::Radial {
            t.anim.frame = start % c.sprite_count;
        }
        true
    }

    pub fn sell_reward(&self, field: usize) -> Option<i32> {
        let t = self.towers.get(field)?.as_ref()?;
        Some(self.pack.towers[t.template].configs[t.level].destroy_reward)
    }

    pub fn sell(&mut self, field: usize) {
        if let Some(r) = self.sell_reward(field) {
            self.money += r;
            self.towers[field] = None;
        }
    }

    pub fn pause(&mut self) {
        if self.status == Status::Running {
            self.status = Status::Paused;
        }
    }

    pub fn resume(&mut self) {
        if self.status == Status::Paused {
            self.status = Status::Running;
        }
    }

    pub fn enemy_position(&self, e: &Enemy) -> (f64, f64) {
        let path = &self.level.path;
        let cur = self.field_xy(path[e.step]);
        let next = path
            .get(e.step + 1)
            .map(|&f| self.field_xy(f))
            .unwrap_or(cur);
        (
            cur.0 + (next.0 - cur.0) * e.progress,
            cur.1 + (next.1 - cur.1) * e.progress,
        )
    }

    pub fn enemy(&self, id: u64) -> Option<&Enemy> {
        self.enemies.iter().find(|e| e.id == id)
    }

    fn facing(&self, step: usize) -> Facing {
        let path = &self.level.path;
        let (Some(&a), Some(&b)) = (path.get(step), path.get(step + 1)) else {
            return Facing::Right;
        };
        let cols = self.level.columns;
        if b == a + 1 {
            Facing::Right
        } else if b == a + cols {
            Facing::Down
        } else if a >= cols && b == a - cols {
            Facing::Up
        } else {
            Facing::Left
        }
    }

    pub fn shot_position(&self, s: &Shot) -> Option<((f64, f64), (f64, f64))> {
        let target = match s.target {
            Target::Enemy(id) => {
                let e = self.enemy(id)?;
                let (x, y) = self.enemy_position(e);
                (x + 0.5, y + 0.5)
            }
            Target::Offset(dx, dy) => (s.start.0 + dx, s.start.1 + dy),
        };
        let pos = if s.moving {
            let p = (s.elapsed_ms / s.duration_ms.max(1.0)).min(1.0);
            (
                s.start.0 + (target.0 - s.start.0) * p,
                s.start.1 + (target.1 - s.start.1) * p,
            )
        } else {
            s.start
        };
        Some((pos, target))
    }

    pub fn tick(&mut self) {
        if self.status != Status::Running {
            return;
        }
        let gs = self.speed;
        if self.ticks_to_next_wave > 0 {
            self.ticks_to_next_wave = (self.ticks_to_next_wave - gs).max(0);
        }
        if self.ticks_to_next_enemy > 0 {
            self.ticks_to_next_enemy = (self.ticks_to_next_enemy - gs).max(0);
        }
        if self.ticks_to_next_wave == 0 {
            self.ticks_to_next_wave = -1;
            self.next_wave();
        }
        if self.ticks_to_next_enemy == 0 {
            self.ticks_to_next_enemy = -1;
            self.next_enemy();
        }
        self.tick_enemies();
        if self.status != Status::Running {
            return;
        }
        for t in self.towers.iter_mut().flatten() {
            if t.recovery > 0 {
                t.recovery -= gs;
            }
            if t.charging > 0 {
                t.charging -= gs;
                if t.charging <= 0 {
                    t.charging = 0;
                }
            }
        }
        self.target();
        self.tick_shots();
        self.tick_animations();
        self.remove_finished();
    }

    fn next_wave(&mut self) {
        self.current_wave += 1;
        let Some(wave) = self.level.waves.get(self.current_wave as usize).cloned() else {
            return;
        };
        for t in wave.enemies {
            let Some(tpl) = self.pack.enemies.get(&t) else {
                continue;
            };
            let id = self.next_id;
            self.next_id += 1;
            self.enemies.push(Enemy {
                id,
                template: t,
                step: 0,
                progress: 0.0,
                travelled: 0.0,
                speed: tpl.speed,
                energy: tpl.energy,
                max_energy: tpl.energy,
                reward: tpl.reward,
                running: false,
                released: false,
                exited: false,
                facing: self.facing(0),
                removal: None,
                hits: Vec::new(),
                slows: Vec::new(),
                anim: Anim::new(tpl.sprite_count, tpl.animation_ms, 0),
            });
            self.waiting.push_back(id);
        }
        self.ticks_to_next_enemy = 1;
    }

    fn next_enemy(&mut self) {
        let Some(id) = self.waiting.pop_front() else {
            return;
        };
        if let Some(e) = self.enemies.iter_mut().find(|e| e.id == id) {
            e.running = true;
            e.released = true;
        }
        if !self.waiting.is_empty() {
            let interval = self.level.waves[self.current_wave as usize].interval_ms as f64;
            let mut ticks = (interval / 1000.0 * TPS as f64) as i32;
            let extra = 300.0 / 1000.0 * TPS as f64;
            let times = match self.difficulty {
                Difficulty::Easy => 2,
                Difficulty::Medium => 1,
                Difficulty::Hard => 0,
            };
            for _ in 0..times {
                ticks = (ticks as f64 + extra) as i32;
            }
            self.ticks_to_next_enemy = ticks;
        }
    }

    fn tick_enemies(&mut self) {
        let gs = self.speed;
        let last = self.level.path.len().saturating_sub(1);
        let mut died = Vec::new();
        let mut exited = 0;
        for i in 0..self.enemies.len() {
            if self.enemies[i].energy <= 0 {
                continue;
            }
            let mut slowed = 0;
            let mut damage_done = false;
            {
                let e = &mut self.enemies[i];
                let mut k = 0;
                while k < e.hits.len() {
                    e.hits[k].ticks -= gs;
                    if e.hits[k].ticks <= 0 {
                        let h = e.hits.remove(k);
                        if h.damage > 0 && e.energy > 0 {
                            e.energy = (e.energy - h.damage).max(0);
                            if e.energy == 0 {
                                e.hits.clear();
                                e.running = false;
                                e.removal = Some(REMOVAL_TICKS);
                                damage_done = true;
                            }
                        }
                        if h.slowdown > 0 {
                            e.speed -= h.slowdown;
                            e.slows.push((4 * TPS, h.slowdown));
                            slowed += 1;
                        }
                        if damage_done {
                            break;
                        }
                    } else {
                        k += 1;
                    }
                }
                let _ = slowed;
                let mut k = 0;
                while k < e.slows.len() {
                    e.slows[k].0 -= gs;
                    if e.slows[k].0 <= 0 {
                        e.speed += e.slows[k].1;
                        e.slows.remove(k);
                    } else {
                        k += 1;
                    }
                }
            }
            if damage_done {
                self.money += self.enemies[i].reward;
                let (x, y) = self.enemy_position(&self.enemies[i]);
                died.push((x + 0.5, y + 0.5));
                continue;
            }
            let e = &mut self.enemies[i];
            if !e.running {
                continue;
            }
            let diff = (STEP + 0.001 * e.speed as f64) * gs as f64;
            e.progress += diff;
            e.travelled += diff;
            if e.progress >= 1.0 {
                e.progress = 0.0;
                e.step += 1;
                if e.step >= last {
                    e.step = last;
                    e.running = false;
                    e.exited = true;
                    e.removal = Some(REMOVAL_TICKS);
                    exited += 1;
                } else {
                    let f = self.facing(self.enemies[i].step);
                    self.enemies[i].facing = f;
                }
            }
        }
        for (x, y) in died {
            self.events.push(Event::Explosion(x, y));
        }
        for _ in 0..exited {
            self.lives -= 1;
            self.events.push(Event::LifeLost);
            if self.lives <= 0 {
                self.lives = 0;
                self.waiting.clear();
                self.status = Status::Lost;
                self.events.push(Event::Lost);
                return;
            }
        }
    }

    fn target(&mut self) {
        let cols = self.level.columns;
        for field in 0..self.towers.len() {
            let Some(t) = self.towers[field].as_ref() else {
                continue;
            };
            if t.recovery > 0 || t.charging > 0 {
                continue;
            }
            let c = self.pack.towers[t.template].configs[t.level].clone();
            let (tx, ty) = ((field % cols) as f64, (field / cols) as f64);
            let mut in_range: Vec<usize> = Vec::new();
            for (j, e) in self.enemies.iter().enumerate() {
                if e.energy <= 0 || !e.running || e.exited {
                    continue;
                }
                let (ex, ey) = self.enemy_position(e);
                let d = ((ex - tx).powi(2) + (ey - ty).powi(2)).sqrt();
                if d < c.radius + 0.5 {
                    let pos = in_range
                        .iter()
                        .position(|&k| self.enemies[k].travelled < e.travelled)
                        .unwrap_or(in_range.len());
                    in_range.insert(pos, j);
                }
            }
            let start = (
                tx + c.shot_center.0 / c.base_size as f64,
                ty + c.shot_center.1 / c.base_size as f64,
            );
            let radial = c.shot_type == ShotType::Radial;
            let charged = t.charging == 0;
            if radial && charged {
                self.events.push(Event::ShotSound(c.shot_sound.clone()));
                let r = c.radius;
                for (dx, dy) in [
                    (-r, 0.0),
                    (-0.75 * r, -0.75 * r),
                    (0.0, -r),
                    (0.75 * r, -0.75 * r),
                    (r, 0.0),
                    (0.75 * r, 0.75 * r),
                    (0.0, r),
                    (-0.75 * r, 0.75 * r),
                ] {
                    let spin = self.random() * 30.0;
                    self.shots.push(Shot {
                        image: c.shot_image.clone(),
                        base_size: c.base_size,
                        start,
                        start_distance: c.shot_start_distance / c.base_size as f64,
                        target: Target::Offset(dx, dy),
                        moving: true,
                        animated: false,
                        duration_ms: c.shot_duration_ms as f64,
                        lifetime_ms: c.shot_lifetime_ms as f64,
                        elapsed_ms: 0.0,
                        spin,
                    });
                }
                self.towers[field].as_mut().unwrap().anim.reset();
            }
            if in_range.is_empty() {
                if radial && charged {
                    self.shoot(field, None);
                }
                continue;
            }
            let needs_charge = c.shot_type == ShotType::Charge || radial;
            if needs_charge && !charged {
                let t = self.towers[field].as_mut().unwrap();
                t.charging = c.animation_ms as i32 * TPS / 1000;
                t.anim.play();
                continue;
            }
            if c.shot_type == ShotType::Charge {
                self.towers[field].as_mut().unwrap().anim.reset();
            }
            if !radial {
                self.events.push(Event::ShotSound(c.shot_sound.clone()));
            }
            for (n, &j) in in_range.iter().enumerate() {
                if !(n < c.shot_count as usize || c.shot_count == 0) {
                    break;
                }
                if self.towers[field].as_ref().unwrap().charging > 0 {
                    break;
                }
                let id = self.enemies[j].id;
                self.shoot(field, Some(j));
                if !radial {
                    let spin = self.random() * 30.0;
                    self.shots.push(Shot {
                        image: c.shot_image.clone(),
                        base_size: c.base_size,
                        start,
                        start_distance: c.shot_start_distance / c.base_size as f64,
                        target: Target::Enemy(id),
                        moving: c.shot_type != ShotType::Beam,
                        animated: c.shot_type == ShotType::Animated,
                        duration_ms: c.shot_duration_ms as f64,
                        lifetime_ms: c.shot_lifetime_ms as f64,
                        elapsed_ms: 0.0,
                        spin,
                    });
                }
            }
        }
    }

    fn shoot(&mut self, field: usize, enemy: Option<usize>) {
        let t = self.towers[field].as_mut().unwrap();
        let c = &self.pack.towers[t.template].configs[t.level];
        if let Some(j) = enemy {
            let ticks = c.shot_duration_ms as i32 * TPS / 1000;
            self.enemies[j].hits.push(Hit {
                ticks,
                damage: c.damage,
                slowdown: c.slowdown,
            });
        }
        if t.recovery <= 0 {
            t.recovery = c.shot_recovery_ms as i32 * TPS / 1000;
        }
        t.charging = -1;
    }

    fn tick_shots(&mut self) {
        let step = 1000.0 / TPS as f64 * self.speed as f64;
        let alive: Vec<bool> = self
            .shots
            .iter()
            .map(|s| match s.target {
                Target::Enemy(id) => self.enemies.iter().any(|e| e.id == id),
                Target::Offset(..) => true,
            })
            .collect();
        let mut k = 0;
        self.shots.retain_mut(|s| {
            let keep = alive[k];
            k += 1;
            s.elapsed_ms += step;
            keep && s.elapsed_ms < s.lifetime_ms
        });
    }

    fn tick_animations(&mut self) {
        for t in self.towers.iter_mut().flatten() {
            let c = &self.pack.towers[t.template].configs[t.level];
            if c.shot_type == ShotType::Charge || c.shot_type == ShotType::Radial {
                t.anim.tick_on_demand();
            } else {
                t.anim.tick_loop();
            }
        }
        for e in &mut self.enemies {
            if e.running {
                e.anim.tick_loop();
            }
        }
    }

    fn remove_finished(&mut self) {
        let gs = self.speed;
        let before = self.enemies.len();
        for e in &mut self.enemies {
            if let Some(r) = e.removal.as_mut() {
                *r -= gs;
            }
        }
        self.enemies.retain(|e| e.removal.is_none_or(|r| r > 0));
        if self.enemies.len() != before && self.enemies.is_empty() {
            if self.current_wave + 1 >= self.level.waves.len() as i32 {
                self.status = Status::Won;
                self.events.push(Event::Won);
            } else {
                self.ticks_to_next_wave = 3 * TPS;
            }
        }
    }
}
