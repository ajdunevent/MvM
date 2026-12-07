use crate::assets::Assets;
use crate::canvas::{self, Canvas};
use gtk::prelude::*;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Metrics {
    pub height: f32,
    pub button: f32,
    pub margins: f32,
    pub title: f32,
    pub font: f32,
    pub huge: f32,
    pub card_w: f32,
}

impl Metrics {
    pub fn new(w: i32, h: i32) -> Metrics {
        let app = w.min(h).max(240) as f32;
        let button = (app / 10.0).round();
        let margins = (app / 30.0).round();
        let card_h = app - 4.0 * margins - (button * 1.5).round();
        let card_w = (2.0 * card_h)
            .min(w as f32 - 2.0 * (2.0 * button + 18.0))
            .max(app * 0.75)
            .round();
        Metrics {
            height: app,
            button: (app / 10.0).round(),
            margins: (app / 30.0).round(),
            title: (app / 25.0).round(),
            font: (app / 26.0).round(),
            huge: (app / 10.0).round(),
            card_w,
        }
    }

    pub fn css(&self) -> String {
        let b = self.button;
        let m = self.margins;
        format!(
            ".mvm-title {{ font-size: {t}px; font-weight: 600; }}
.mvm-subtitle {{ font-size: {st}px; }}
.mvm-text {{ font-size: {f}px; }}
.mvm-huge {{ font-size: {hg}px; }}
.mvm-push {{ min-height: {b}px; min-width: {b3}px; border-radius: {r}px; font-size: {bf}px; padding: 0 {m}px; }}
.mvm-icon {{ min-width: {b}px; min-height: {b}px; }}
.mvm-icon-large {{ min-width: {b2}px; min-height: {b2}px; }}
.mvm-list-item {{ min-height: {li}px; font-size: {lf}px; padding: 0 {m}px; }}
.mvm-margins {{ margin: {m}px; }}
.mvm-row {{ margin-top: {m}px; border-spacing: {m2}px; }}
.mvm-titlecard {{ min-height: {tc}px; min-width: {tc2}px; }}
.mvm-difficulty {{ min-width: {b4}px; min-height: {b15}px; }}
.mvm-stars {{ min-height: {sh}px; min-width: {sw}px; }}
",
            t = self.title,
            st = (self.title * 0.8).round(),
            f = self.font,
            hg = self.huge,
            b = b,
            b2 = b * 2.0,
            b3 = b * 3.0,
            b4 = b * 4.0,
            b15 = (b * 1.5).round(),
            bf = (b / 2.0).round(),
            r = (b * 0.2).round(),
            m = m,
            m2 = m * 2.0,
            li = (self.height / 8.0).round(),
            lf = (self.height / 8.0 / 2.6).round(),
            tc = (self.card_w / 2.0).round(),
            tc2 = self.card_w,
            sh = (self.height / 5.0).round(),
            sw = (self.height / 5.0 * 256.0 / 92.0).round(),
        )
    }
}

pub fn label(text: &str, class: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class(class);
    l
}

pub fn push_button(text: &str, color: &str) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.set_focus_on_click(false);
    b.add_css_class("mvm-push");
    b.add_css_class(color);
    b
}

pub fn fit(tex: &gtk::gdk::Texture, w: f32, h: f32) -> gtk::graphene::Rect {
    let (tw, th) = (tex.width() as f32, tex.height() as f32);
    let k = (w / tw).min(h / th);
    canvas::rect((w - tw * k) / 2.0, (h - th * k) / 2.0, tw * k, th * k)
}

/// `region` is in texture pixels.
pub fn focus(
    s: &gtk::Snapshot,
    tex: &gtk::gdk::Texture,
    w: f32,
    h: f32,
    region: (f32, f32, f32, f32),
) {
    let (rx, ry, rw, rh) = region;
    let k = (w / rw).min(h / rh);
    let (ox, oy) = ((w - rw * k) / 2.0 - rx * k, (h - rh * k) / 2.0 - ry * k);
    s.push_clip(&canvas::rect(0.0, 0.0, w, h));
    canvas::texture(
        s,
        tex,
        &canvas::rect(ox, oy, tex.width() as f32 * k, tex.height() as f32 * k),
    );
    s.pop();
}

pub fn picture(assets: &Rc<Assets>, rel: &str) -> Canvas {
    let tex = assets.texture(rel);
    Canvas::new(move |_, s, w, h| canvas::texture(s, &tex, &fit(&tex, w, h)))
}

pub fn icon_button(
    assets: &Rc<Assets>,
    rel: &str,
    pushed: Option<&str>,
    tooltip: &str,
) -> gtk::Button {
    let b = gtk::Button::new();
    b.set_focus_on_click(false);
    b.add_css_class("mvm-icon");
    b.add_css_class("flat");
    b.set_tooltip_text(Some(tooltip));
    set_icon(&b, assets, rel, pushed);
    b
}

pub fn set_icon(button: &gtk::Button, assets: &Rc<Assets>, rel: &str, pushed: Option<&str>) {
    let normal = assets.texture(rel);
    let down = pushed.map(|p| assets.texture(p));
    let weak = button.downgrade();
    let c = Canvas::new(move |_, s, w, h| {
        let active = weak
            .upgrade()
            .is_some_and(|b| b.state_flags().contains(gtk::StateFlags::ACTIVE));
        let tex = match (&down, active) {
            (Some(d), true) => d,
            _ => &normal,
        };
        canvas::texture(s, tex, &fit(tex, w, h));
    });
    let cc = c.clone();
    button.connect_state_flags_changed(move |_, _| cc.queue_draw());
    button.set_child(Some(&c));
}
