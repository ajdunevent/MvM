use crate::assets::Assets;
use crate::canvas::{self, rect, rgba};
use gtk::graphene::{Point, Rect};
use gtk::prelude::*;
use machines_vs_machines::core::game::{Game, Status};
use std::collections::HashMap;

const MARGINS: (f32, f32) = (1.0 / 3.0, 0.5);
/// In fields.
const BAND: f32 = 0.25;

/// `fit_w(m)` and `fit_h(m)` are the sizes each axis allows with margins of `m`.
pub fn fit(fit_w: impl Fn(f32) -> f32, fit_h: impl Fn(f32) -> f32) -> f32 {
    let (small, large) = MARGINS;
    fit_h(large)
        .min(fit_w(small))
        .max(fit_h(small).min(fit_w(large)))
}

fn split_column(cols: usize) -> usize {
    cols.div_ceil(2)
}

pub fn board_field(w: f32, h: f32, cols: usize, rows: usize, split: bool) -> f32 {
    let rows = rows as f32;
    if split {
        let half = split_column(cols).max(cols - split_column(cols)) as f32;
        fit(|m| w / (half + m), |m| h / (2.0 * (rows + 2.0 * m) + BAND))
    } else {
        let cols = cols as f32;
        fit(|m| w / (cols + 2.0 * m), |m| h / (rows + 2.0 * m))
    }
}
const PARTICLE_LIFE: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupAction {
    Info,
    Upgrade,
    Sell,
}

pub struct Particle {
    image: String,
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    size: f64,
    angle: f64,
    spin: f64,
    born: f64,
}

#[derive(Default)]
pub struct View {
    pub selected: Option<usize>,
    pub particles: Vec<Particle>,
    pub opacity: HashMap<u64, f64>,
    pub started: f64,
    pub now: f64,
    pub countdown: (i32, f64),
    pub split: bool,
    seed: u64,
}

impl View {
    pub fn reset(&mut self, now: f64) {
        self.selected = None;
        self.particles.clear();
        self.opacity.clear();
        self.started = now;
        self.now = now;
        self.countdown = (0, now);
    }

    fn random(&mut self) -> f64 {
        self.seed = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.seed >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn explode(&mut self, x: f64, y: f64) {
        let now = self.now;
        for (count, size, speed, spin, images) in [
            (
                10,
                0.25,
                2.0,
                -4.0 * 360.0,
                &["enemies/scrap0.png", "enemies/scrap1.png"][..],
            ),
            (
                12,
                1.0 / 6.0,
                2.0,
                180.0,
                &[
                    "enemies/scrap2.png",
                    "enemies/scrap3.png",
                    "enemies/scrap4.png",
                ][..],
            ),
        ] {
            for _ in 0..count {
                let a = self.random() * std::f64::consts::TAU;
                let v = speed * (0.6 + 0.8 * self.random());
                let pick = (self.random() * images.len() as f64) as usize % images.len();
                let image = images[pick].to_string();
                let angle = self.random() * 360.0;
                let born = now - self.random() * 0.15;
                self.particles.push(Particle {
                    image,
                    x,
                    y,
                    vx: a.cos() * v,
                    vy: a.sin() * v,
                    size,
                    angle,
                    spin,
                    born,
                });
            }
        }
    }

    pub fn advance(&mut self, now: f64, game: &Game) {
        let dt = (now - self.now).clamp(0.0, 0.25);
        self.now = now;
        self.particles.retain(|p| now - p.born < PARTICLE_LIFE);
        let mut seen = Vec::new();
        for e in &game.enemies {
            seen.push(e.id);
            if !e.released {
                continue;
            }
            let tpl = &game.pack.enemies[&e.template];
            let rate = dt / (tpl.animation_ms as f64 / 2000.0).max(0.05);
            let o = self.opacity.entry(e.id).or_insert(0.0);
            if e.running {
                *o = (*o + rate).min(1.0);
            } else {
                *o = (*o - rate).max(0.0);
            }
        }
        self.opacity.retain(|id, _| seen.contains(id));
        let secs = game.secs_to_next_wave();
        if secs != self.countdown.0 {
            self.countdown = (secs, now);
        }
    }
}

#[derive(Clone)]
pub struct Frame {
    pub ox: f32,
    pub oy: f32,
    /// Where fields can be hit.
    pub clip: Rect,
    /// Includes any faded overlap beyond `clip`.
    pub draw: Rect,
    /// The faded overlap, and whether it fades toward the right.
    pub fade: Option<(Rect, bool)>,
    pub columns: std::ops::Range<usize>,
}

#[derive(Clone)]
pub struct Geometry {
    pub field: f32,
    pub frames: Vec<Frame>,
    pub band: Option<Rect>,
}

impl Geometry {
    pub fn new(game: &Game, w: f32, h: f32, view: &View) -> Geometry {
        let (cols, rows) = (game.columns(), game.rows());
        let split = view.split;
        let field = board_field(w, h, cols, rows, split).max(1.0);
        let f = field;
        if !split {
            return Geometry {
                field,
                frames: vec![Frame {
                    ox: (w - cols as f32 * f) / 2.0,
                    oy: (h - rows as f32 * f) / 2.0,
                    clip: rect(0.0, 0.0, w, h),
                    draw: rect(0.0, 0.0, w, h),
                    fade: None,
                    columns: 0..cols,
                }],
                band: None,
            };
        }
        let sc = split_column(cols);
        let half = sc.max(cols - sc) as f32;
        let mh = (w / f - half).clamp(0.0, 0.5);
        let total_v = (h / f - BAND) / 2.0;
        let mv = ((total_v - rows as f32) / 2.0).max(0.0);
        let hh = (rows as f32 + 2.0 * mv) * f;
        let bw = ((half + mh) * f).min(w);
        let y0 = (h - 2.0 * hh - BAND * f) / 2.0;
        let y1 = y0 + hh + BAND * f;
        let left = w - bw;
        Geometry {
            field,
            frames: vec![
                Frame {
                    ox: mh * f,
                    oy: y0 + mv * f,
                    clip: rect(0.0, 0.0, bw, y0 + hh),
                    draw: rect(0.0, 0.0, w, y0 + hh),
                    fade: (left > 0.5).then(|| (rect(bw, 0.0, left, y0 + hh), true)),
                    columns: 0..sc,
                },
                Frame {
                    ox: left - sc as f32 * f,
                    oy: y1 + mv * f,
                    clip: rect(left, y1, bw, h - y1),
                    draw: rect(0.0, y1, w, h - y1),
                    fade: (left > 0.5).then(|| (rect(0.0, y1, left, h - y1), false)),
                    columns: sc..cols,
                },
            ],
            band: Some(rect(0.0, y0 + hh, w, BAND * f)),
        }
    }

    fn frame(&self, x: f64) -> &Frame {
        let c = x.max(0.0) as usize;
        self.frames
            .iter()
            .find(|fr| fr.columns.contains(&c))
            .unwrap_or(self.frames.last().unwrap())
    }

    pub fn only(&self, i: usize) -> Geometry {
        let mut fr = self.frames[i].clone();
        fr.columns = 0..usize::MAX;
        Geometry {
            field: self.field,
            frames: vec![fr],
            band: None,
        }
    }

    pub fn cell(&self, x: f64, y: f64) -> Rect {
        let fr = self.frame(x);
        rect(
            fr.ox + x as f32 * self.field,
            fr.oy + y as f32 * self.field,
            self.field,
            self.field,
        )
    }

    pub fn point(&self, x: f64, y: f64) -> Point {
        let fr = self.frame(x);
        Point::new(fr.ox + x as f32 * self.field, fr.oy + y as f32 * self.field)
    }

    pub fn field_at(&self, game: &Game, x: f64, y: f64) -> Option<usize> {
        let p = Point::new(x as f32, y as f32);
        let fr = self.frames.iter().find(|fr| fr.clip.contains_point(&p))?;
        let fx = ((x as f32 - fr.ox) / self.field).floor();
        let fy = ((y as f32 - fr.oy) / self.field).floor();
        if fx < 0.0 || fy < 0.0 || fy >= game.rows() as f32 || !fr.columns.contains(&(fx as usize))
        {
            return None;
        }
        Some(fy as usize * game.columns() + fx as usize)
    }
}

fn ease_out_quad(t: f64) -> f64 {
    1.0 - (1.0 - t) * (1.0 - t)
}

pub fn popup_cells(game: &Game, field: usize) -> Vec<PopupAction> {
    let Some(t) = game.towers[field].as_ref() else {
        return Vec::new();
    };
    let mut cells = vec![PopupAction::Info];
    if t.level + 1 < game.pack.towers[t.template].configs.len() {
        cells.push(PopupAction::Upgrade);
    }
    cells.push(PopupAction::Sell);
    cells
}

pub fn popup_rect(game: &Game, g: &Geometry, field: usize, w: f32, h: f32) -> Option<(Rect, f32)> {
    let n = popup_cells(game, field).len();
    if n == 0 {
        return None;
    }
    let f = g.field;
    let pad = f * 0.12;
    let gap = f * 0.15;
    let (pw, ph) = (n as f32 * f + 2.0 * pad, f + 2.0 * pad);
    let (fx, fy) = game.field_xy(field);
    let cell = g.cell(fx, fy);
    let y = if cell.y() - ph - gap >= 0.0 {
        cell.y() - ph - gap
    } else {
        (cell.y() + f + gap).min(h - ph)
    };
    let x = (cell.x() + f / 2.0 - pw / 2.0).clamp(0.0, (w - pw).max(0.0));
    Some((rect(x, y, pw, ph), pad))
}

pub fn popup_hit(
    game: &Game,
    g: &Geometry,
    field: usize,
    w: f32,
    h: f32,
    x: f64,
    y: f64,
) -> Option<Option<PopupAction>> {
    let (r, pad) = popup_rect(game, g, field, w, h)?;
    if !r.contains_point(&Point::new(x as f32, y as f32)) {
        return None;
    }
    let i = ((x as f32 - r.x() - pad) / g.field).floor();
    let cells = popup_cells(game, field);
    if i < 0.0 || i as usize >= cells.len() {
        return Some(None);
    }
    Some(Some(cells[i as usize]))
}

pub fn draw(
    widget: &impl IsA<gtk::Widget>,
    s: &gtk::Snapshot,
    w: f32,
    h: f32,
    game: &Game,
    view: &View,
    assets: &Assets,
) {
    let g = Geometry::new(game, w, h, view);
    if view.split {
        s.append_color(&rgba(0xededed, 1.0), &rect(0.0, 0.0, w, h));
    }
    for i in 0..g.frames.len() {
        let fr = &g.frames[i];
        s.push_clip(&fr.draw);
        draw_world(s, &g.only(i), game, view, assets);
        s.pop();
        if let Some((r, right)) = fr.fade {
            let (from, to) = if right {
                (r.top_left(), r.top_right())
            } else {
                (r.top_right(), r.top_left())
            };
            s.append_linear_gradient(
                &r,
                &from,
                &to,
                &[
                    gtk::gsk::ColorStop::new(0.0, rgba(0xededed, 0.4)),
                    gtk::gsk::ColorStop::new(1.0, rgba(0xededed, 1.0)),
                ],
            );
        }
    }
    if let Some(band) = g.band {
        s.append_color(&rgba(0x333333, 1.0), &band);
    }
    draw_overlays(widget, s, w, h, &g, game, view, assets);
}

fn draw_world(s: &gtk::Snapshot, g: &Geometry, game: &Game, view: &View, assets: &Assets) {
    let f = g.field;
    let fr = &g.frames[0];
    let (cols, rows) = (game.columns() as f32, game.rows() as f32);

    let board = assets.texture(&format!("boards/level{}.jpg", game.level_index + 1));
    let t = ((view.now - view.started - 0.3) / 4.0).clamp(0.0, 1.0);
    let scale = 0.75 + 0.25 * ease_out_quad(t) as f32;
    let (bw, bh) = ((cols + 8.0) * f * scale, (rows + 4.0) * f * scale);
    let (cx, cy) = (fr.ox + cols * f / 2.0, fr.oy + rows * f / 2.0);
    s.append_color(&rgba(0xededed, 1.0), &fr.draw);
    canvas::texture(s, &board, &rect(cx - bw / 2.0, cy - bh / 2.0, bw, bh));

    if let Some(sel) = view.selected {
        let (x, y) = game.field_xy(sel);
        match game.towers[sel].as_ref() {
            None => canvas::texture(
                s,
                &assets.texture("ui/selection-rectangle.png"),
                &g.cell(x, y),
            ),
            Some(tw) => {
                let c = &game.pack.towers[tw.template].configs[tw.level];
                let r = (c.radius as f32 + 0.5) * f;
                let center = (fr.ox + (x as f32 + 0.5) * f, fr.oy + (y as f32 + 0.5) * f);
                let circle = rect(center.0 - r, center.1 - r, 2.0 * r, 2.0 * r);
                let rr = gtk::gsk::RoundedRect::from_rect(circle, r);
                s.push_opacity(0.2);
                s.push_rounded_clip(&rr);
                s.append_color(&rgba(0xededed, 1.0), &circle);
                s.pop();
                s.append_border(&rr, &[1.0; 4], &[rgba(0x888888, 1.0); 4]);
                s.pop();
            }
        }
    }

    for (field, tw) in game.towers.iter().enumerate() {
        let Some(tw) = tw else { continue };
        let c = &game.pack.towers[tw.template].configs[tw.level];
        let (x, y) = game.field_xy(field);
        canvas::frame(
            s,
            &assets.texture(&format!("towers/{}", c.image)),
            c.base_size,
            tw.anim.frame,
            0,
            &g.cell(x, y),
        );
    }

    let mut order: Vec<(f64, usize)> = game
        .enemies
        .iter()
        .enumerate()
        .filter(|(_, e)| e.released)
        .map(|(i, e)| {
            let (x, y) = game.enemy_position(e);
            (y + x * 0.0001, i)
        })
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, i) in order {
        let e = &game.enemies[i];
        let alpha = view.opacity.get(&e.id).copied().unwrap_or(0.0);
        if alpha <= 0.0 {
            continue;
        }
        let tpl = &game.pack.enemies[&e.template];
        let (x, y) = game.enemy_position(e);
        let cell = g.cell(x, y);
        s.push_opacity(alpha);
        let tex = assets.texture(&format!("enemies/{}", tpl.image));
        let rows_in_sheet = tex.height() as u32 / tpl.base_size.max(1);
        let row = if rows_in_sheet > 1 { e.facing.row() } else { 0 };
        canvas::frame(s, &tex, tpl.base_size, e.anim.frame, row, &cell);
        let bar = rect(cell.x() + f / 4.0, cell.y(), f / 2.0, f / 15.0);
        s.append_color(&rgba(0xd3d3d3, 1.0), &bar);
        let k = e.energy.max(0) as f32 / e.max_energy.max(1) as f32;
        s.append_color(
            &rgba(0xe95420, 1.0),
            &rect(bar.x(), bar.y(), bar.width() * k, bar.height()),
        );
        s.pop();
    }

    for shot in &game.shots {
        let Some((pos, target)) = game.shot_position(shot) else {
            continue;
        };
        let tex = assets.texture(&format!("towers/{}", shot.image));
        let size = f / 2.0;
        let (dx, dy) = (target.0 - pos.0, target.1 - pos.1);
        let dist = (dx * dx + dy * dy).sqrt();
        let (ux, uy) = if dist > 1e-6 {
            (dx / dist, dy / dist)
        } else {
            (1.0, 0.0)
        };
        let angle = if shot.animated {
            (shot.elapsed_ms / 40.0 + shot.spin) % 360.0
        } else {
            uy.atan2(ux).to_degrees()
        };
        if shot.moving {
            let cx = pos.0 + ux * shot.start_distance;
            let cy = pos.1 + uy * shot.start_distance;
            let p = g.point(cx, cy);
            s.save();
            s.translate(&p);
            s.rotate(angle as f32);
            canvas::texture(s, &tex, &rect(-size / 2.0, -size / 2.0, size, size));
            s.restore();
        } else {
            let p = g.point(pos.0, pos.1);
            let len = ((dist - shot.start_distance) as f32 * f).max(0.0);
            s.save();
            s.translate(&p);
            s.rotate(angle as f32);
            let x0 = shot.start_distance as f32 * f;
            s.push_clip(&rect(x0, -size / 2.0, len, size));
            let mut x = x0;
            while x < x0 + len {
                canvas::texture(s, &tex, &rect(x, -size / 2.0, size, size));
                x += size;
            }
            s.pop();
            s.restore();
        }
    }

    for p in &view.particles {
        let age = view.now - p.born;
        if age < 0.0 {
            continue;
        }
        let k = age / PARTICLE_LIFE;
        let size = (p.size * (1.0 + k)) as f32 * f;
        let pt = g.point(p.x + p.vx * age, p.y + p.vy * age);
        s.save();
        s.translate(&pt);
        s.rotate((p.angle + p.spin * age) as f32);
        s.push_opacity(1.0 - k);
        canvas::texture(
            s,
            &assets.texture(&p.image),
            &rect(-size / 2.0, -size / 2.0, size, size),
        );
        s.pop();
        s.restore();
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_overlays(
    widget: &impl IsA<gtk::Widget>,
    s: &gtk::Snapshot,
    w: f32,
    h: f32,
    g: &Geometry,
    game: &Game,
    view: &View,
    assets: &Assets,
) {
    let f = g.field;
    if let Some(sel) = view.selected
        && game.towers[sel].is_some()
        && let Some((r, pad)) = popup_rect(game, g, sel, w, h)
    {
        s.push_opacity(0.7);
        s.append_color(&rgba(0xededed, 1.0), &r);
        s.pop();
        let tw = game.towers[sel].as_ref().unwrap();
        let tpl = &game.pack.towers[tw.template];
        for (i, cell) in popup_cells(game, sel).into_iter().enumerate() {
            let cr = rect(r.x() + pad + i as f32 * f, r.y() + pad, f, f);
            match cell {
                PopupAction::Info => canvas::texture(s, &assets.texture("ui/tower-info.png"), &cr),
                PopupAction::Upgrade => {
                    let next = &tpl.configs[tw.level + 1];
                    let locked = game.locked[tw.template][tw.level + 1];
                    let enabled = !locked && game.money >= next.cost;
                    s.push_opacity(if enabled { 1.0 } else { 0.3 });
                    canvas::frame(
                        s,
                        &assets.texture(&format!("towers/{}", next.image)),
                        next.base_size,
                        0,
                        0,
                        &cr,
                    );
                    s.pop();
                    if locked {
                        canvas::texture(
                            s,
                            &assets.texture("ui/lock.png"),
                            &rect(cr.x() + f / 2.0, cr.y() + f / 2.0, f / 2.0, f / 2.0),
                        );
                    } else {
                        canvas::price_tag(
                            widget,
                            s,
                            cr.x() + f,
                            cr.y() + f,
                            f * 0.32,
                            f * 1.5,
                            &format!("{}$", next.cost),
                        );
                    }
                }
                PopupAction::Sell => {
                    canvas::texture(s, &assets.texture("ui/trashcan.png"), &cr);
                    let reward = tpl.configs[tw.level].destroy_reward;
                    canvas::price_tag(
                        widget,
                        s,
                        cr.x() + f,
                        cr.y() + f,
                        f * 0.32,
                        f * 1.5,
                        &format!("+{reward}$"),
                    );
                }
            }
        }
    }

    let (secs, since) = view.countdown;
    if secs > 0 && game.status == Status::Running || (secs > 0 && game.status == Status::Paused) {
        let t = ((view.now - since) / 0.25).clamp(0.0, 1.0) as f32;
        let k = 0.5 + t;
        let l = canvas::layout(
            widget,
            &secs.to_string(),
            game.rows() as f32 * f / 2.0,
            false,
        );
        let (tw, th) = canvas::text_size(&l);
        s.save();
        s.translate(&Point::new(w / 2.0, h / 2.0));
        s.scale(k, k);
        s.translate(&Point::new(-tw / 2.0, -th / 2.0));
        s.append_layout(&l, &rgba(0x2eacd2, 1.0));
        s.restore();
    }
}
