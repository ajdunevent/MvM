use crate::assets::Assets;
use crate::audio::Audio;
use crate::board::{self, Geometry, PopupAction, View};
use crate::canvas::{self, Canvas, rect, rgba};
use crate::storage::{Progress, Settings};
use crate::ui::{self, Metrics};
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use machines_vs_machines::core::game::{Difficulty, Event, Game, Status, TPS};
use machines_vs_machines::core::gesture;
use machines_vs_machines::core::pack::Pack;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

const CHEATS: [(&str, Cheat); 2] = [("mvm", Cheat::Money), ("vmv", Cheat::Towers)];
const CHEAT_GAP: Duration = Duration::from_secs(3);
const DIFFICULTY_COLORS: [u32; 3] = [0x27ae60, 0xe67e22, 0xc0392b];
const DIFFICULTY_NAMES: [&str; 3] = ["easy", "medium", "hard"];
const LEVELS_PER_PAGE: usize = 6;

#[derive(Clone, Copy)]
enum Cheat {
    Money,
    Towers,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Main,
    Levels,
    Game,
}

struct Panel {
    root: gtk::Box,
    stats: gtk::Box,
    money: gtk::Label,
    lives: gtk::Label,
    points: gtk::Label,
    wave: gtk::Label,
    header: gtk::Box,
    cluster: gtk::Box,
    rows: gtk::Box,
    spacer: gtk::Box,
    tiles: RefCell<Vec<Canvas>>,
    buttons: gtk::Box,
    speed1: gtk::Button,
    speed2: gtk::Button,
}

pub struct Window {
    pub window: adw::ApplicationWindow,
    assets: Rc<Assets>,
    pack: Rc<Pack>,
    settings: RefCell<Settings>,
    progress: RefCell<Progress>,
    audio: Audio,
    toolbar: adw::ToolbarView,
    overlay: gtk::Overlay,
    stack: gtk::Stack,
    modals: RefCell<Vec<gtk::Widget>>,
    css: gtk::CssProvider,
    metrics: Cell<Metrics>,
    page: Cell<Page>,
    game: RefCell<Option<Game>>,
    view: RefCell<View>,
    board: Canvas,
    game_box: gtk::Box,
    panel: Panel,
    difficulty: Canvas,
    levels_title: gtk::Label,
    levels_difficulty: gtk::Label,
    levels_points: gtk::Label,
    carousel: adw::Carousel,
    levels_backdrop: Canvas,
    level_tiles: RefCell<Vec<Canvas>>,
    clock: Cell<Option<i64>>,
    acc: Cell<f64>,
    shown: Cell<(i32, i32, i32, i32, usize)>,
    restore: gtk::Button,
    stroke: RefCell<Vec<(f32, f32)>>,
    typed: RefCell<(String, Option<Instant>)>,
    plan: Cell<Option<Plan>>,
    inhibit: Cell<Option<u32>>,
    level_cols: Cell<usize>,
    board_overlay: gtk::Overlay,
    close: gtk::Button,
    restore_icon: Cell<Option<bool>>,
}

fn now_secs(widget: &impl IsA<gtk::Widget>) -> f64 {
    widget
        .frame_clock()
        .map(|c| c.frame_time() as f64 / 1e6)
        .unwrap_or_else(|| glib::monotonic_time() as f64 / 1e6)
}

const PAD: f32 = 6.0;
const GAP: f32 = 3.0;
const BAR_GAP: f32 = 16.0;

#[derive(Clone, Copy, PartialEq, Debug)]
struct Plan {
    bottom: bool,
    split: bool,
    per_row: usize,
    tile: i32,
    button: i32,
    panel_w: i32,
}

fn plan_layout(
    w: f32,
    h: f32,
    cols: usize,
    rows: usize,
    tiles: usize,
    header: f32,
    stats: (f32, f32),
    min_button: f32,
) -> Plan {
    let (cf, rf) = (cols as f32, rows as f32);
    let field = board::fit(
        |m| (w - 2.0 * PAD - 2.0 * GAP) / (cf + 2.0 * m + 3.0),
        |m| h / (rf + 2.0 * m),
    );
    let top = header + PAD;
    let tile = field
        .min((h - top - 2.0 * PAD - 2.0 * GAP - min_button - PAD) / 3.0)
        .floor()
        .max(16.0);
    let panel_w = 3.0 * tile + 2.0 * GAP + 2.0 * PAD;
    let button = ((panel_w - 4.0 * PAD) / 3.0)
        .min(h - top - 3.0 * tile - 2.0 * GAP - 3.0 * PAD)
        .min(tile)
        .max(min_button)
        .floor();
    let mut best = (
        tile,
        field,
        Plan {
            bottom: false,
            split: false,
            per_row: 3,
            tile: tile as i32,
            button: button as i32,
            panel_w: panel_w as i32,
        },
    );
    let mut candidates = Vec::new();
    for split in [false, true] {
        for per_row in [tiles, tiles.div_ceil(2), 3] {
            let lines = tiles.div_ceil(per_row);
            let bar = |f: f32| {
                let b = f.min(64.0).max(min_button);
                let buttons = 2.0 * b + 6.0 + 2.0 * PAD;
                let (cluster_w, cluster_h) = (buttons.max(stats.0), stats.1 + 6.0 + b + 2.0 * PAD);
                let avail = w - 2.0 * PAD - 2.0 * PAD - cluster_w - BAR_GAP - 2.0 * 4.0 - 4.0;
                let t = f.min((avail - (per_row as f32 - 1.0) * GAP) / per_row as f32);
                let height =
                    (lines as f32 * t + (lines as f32 - 1.0) * GAP + 2.0 * PAD).max(cluster_h);
                (t, b, height)
            };
            let (mut lo, mut hi) = (1.0f32, 400.0f32);
            for _ in 0..40 {
                let mid = (lo + hi) / 2.0;
                if mid <= board::board_field(w, h - bar(mid).2, cols, rows, split) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let f = lo.floor();
            let (t, b, _) = bar(f);
            let t = t.floor();
            if t < 16.0 {
                continue;
            }
            let plan = Plan {
                bottom: true,
                split,
                per_row,
                tile: t as i32,
                button: b.floor() as i32,
                panel_w: -1,
            };
            candidates.push((split, lines, t, f, plan));
        }
    }
    let pick = |split: bool| {
        let all: Vec<_> = candidates.iter().filter(|c| c.0 == split).collect();
        let top = all.iter().map(|c| c.2).fold(0.0f32, f32::max);
        all.into_iter()
            .filter(|c| c.2 >= (0.8 * top).max(40.0).min(top))
            .min_by(|a, b| a.1.cmp(&b.1).then(b.2.total_cmp(&a.2)))
            .map(|c| (c.2, c.3, c.4))
    };
    if let Some(c) = pick(false)
        && (c.0, c.1) > (best.0, best.1)
    {
        best = c;
    }
    match pick(true) {
        Some(bs) if bs.0 > best.0 * 1.1 => bs.2,
        _ => best.2,
    }
}

impl Window {
    pub fn new(app: &adw::Application) -> Rc<Window> {
        let assets = Rc::new(Assets::new());
        let pack = Rc::new(Pack::load(&assets.dir).unwrap_or_else(|e| {
            eprintln!("failed to load game data: {e}");
            std::process::exit(1);
        }));
        let settings = Settings::load();
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Machines vs Machines")
            .default_width(settings.window_width)
            .default_height(settings.window_height)
            .width_request(360)
            .height_request(294)
            .build();
        if settings.maximized {
            window.maximize();
        }
        let css = gtk::CssProvider::new();
        gtk::style_context_add_provider_for_display(
            &gdk::Display::default().unwrap(),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
        );

        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(&stack));
        overlay.add_css_class("mvm");
        let toolbar = adw::ToolbarView::new();
        let header = adw::HeaderBar::new();
        header.set_show_title(false);
        header.add_css_class("flat");
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&overlay));
        toolbar.add_css_class("mvm");
        window.set_content(Some(&toolbar));

        let panel = Self::build_panel(&assets);
        let game_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let board = Canvas::default();
        board.set_hexpand(true);
        board.set_vexpand(true);
        board.set_overflow(gtk::Overflow::Hidden);

        let restore = ui::icon_button(&assets, "ui/restore-button.png", None, "");
        let close = ui::icon_button(
            &assets,
            "ui/close-button.png",
            Some("ui/close-button-pushed.png"),
            "Quit",
        );
        let w = Rc::new(Window {
            window,
            assets,
            pack,
            settings: RefCell::new(settings),
            progress: RefCell::new(Progress::load()),
            audio: Audio::default(),
            toolbar,
            overlay,
            stack,
            modals: RefCell::default(),
            css,
            metrics: Cell::new(Metrics::default()),
            page: Cell::new(Page::Main),
            game: RefCell::default(),
            view: RefCell::default(),
            board,
            game_box,
            panel,
            difficulty: Canvas::default(),
            levels_title: ui::label("", "mvm-title"),
            levels_difficulty: ui::label("", "mvm-subtitle"),
            levels_points: ui::label("0", "mvm-text"),
            carousel: adw::Carousel::new(),
            levels_backdrop: Canvas::default(),
            level_tiles: RefCell::default(),
            clock: Cell::new(None),
            acc: Cell::new(0.0),
            shown: Cell::new((-1, -1, -1, -1, 0)),
            restore,
            stroke: RefCell::new(Vec::new()),
            typed: RefCell::new((String::new(), None)),
            plan: Cell::new(None),
            inhibit: Cell::new(None),
            level_cols: Cell::new(0),
            board_overlay: gtk::Overlay::new(),
            close,
            restore_icon: Cell::new(None),
        });
        w.build_main_page();
        w.build_levels_page();
        w.build_game_page();
        w.connect_window();
        w.add_actions();
        {
            let s = w.settings.borrow();
            w.audio.configure(s.sound, s.music_volume, s.effects_volume);
        }
        w.show_page(Page::Main);
        w
    }

    pub fn present(self: &Rc<Self>) {
        self.window.present();
        self.update_metrics();
    }

    fn difficulty(&self) -> Difficulty {
        Difficulty::from_index(self.settings.borrow().difficulty)
    }

    fn locked(&self) -> Vec<Vec<bool>> {
        let progress = self.progress.borrow();
        let p = &progress.difficulties[self.difficulty().index()];
        self.pack
            .towers
            .iter()
            .map(|t| {
                t.configs
                    .iter()
                    .enumerate()
                    .map(|(l, c)| c.locked && !p.tower_unlocked(t.id, l))
                    .collect()
            })
            .collect()
    }

    fn update_metrics(&self) {
        let h = match self.overlay.height() {
            0 => self.window.height(),
            h => h,
        };
        let w = self.window.width();
        let m = Metrics::new(w, h);
        if m != self.metrics.get() {
            self.metrics.set(m);
            self.css.load_from_string(&m.css());
        }
        self.update_panel_size();
        self.arrange_levels();
    }

    fn arrange_levels(&self) {
        let (w, h) = (
            self.overlay.width() as f32 - 48.0,
            self.overlay.height() as f32 - 100.0,
        );
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let cols = if (w / 2.0).min(h / 3.0) > (w / 3.0).min(h / 2.0) {
            2
        } else {
            3
        };
        let rows = LEVELS_PER_PAGE.div_ceil(cols) as f32;
        let cell_h = ((w / cols as f32) * 1.1).min(h / rows).floor() as i32;
        let tiles = self.level_tiles.borrow();
        let rearrange = self.level_cols.replace(cols) != cols;
        for (i, tile) in tiles.iter().enumerate() {
            tile.set_size_request(-1, cell_h);
            if rearrange {
                let grid = tile.parent().unwrap().downcast::<gtk::Grid>().unwrap();
                grid.remove(tile);
                let j = i % LEVELS_PER_PAGE;
                grid.attach(tile, (j % cols) as i32, (j / cols) as i32, 1, 1);
            }
        }
    }

    fn update_panel_size(&self) {
        let (w, h) = (self.overlay.width() as f32, self.overlay.height() as f32);
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let (cols, rows) = self
            .game
            .borrow()
            .as_ref()
            .map_or((10, 5), |g| (g.columns(), g.rows()));
        let header = self.panel.header.measure(gtk::Orientation::Vertical, -1).0 as f32;
        let stats = (
            self.panel
                .header
                .measure(gtk::Orientation::Horizontal, -1)
                .1 as f32
                + 16.0,
            header,
        );
        let plan = plan_layout(
            w,
            h,
            cols,
            rows,
            self.panel.tiles.borrow().len(),
            header,
            stats,
            self.metrics.get().button,
        );
        let old = self.plan.get();
        if old == Some(plan) {
            return;
        }
        self.plan.set(Some(plan));
        self.apply_plan(plan, old);
    }

    fn connect_window(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let resize = move || {
            if let Some(w) = weak.upgrade() {
                w.update_header();
                w.update_metrics();
            }
        };
        let r = resize.clone();
        self.window.connect_default_width_notify(move |_| r());
        let r = resize.clone();
        self.window.connect_default_height_notify(move |_| r());
        let r = resize.clone();
        self.window.connect_maximized_notify(move |_| r());
        let r = resize.clone();
        self.window.connect_fullscreened_notify(move |_| r());
        let r = resize;
        self.window
            .settings()
            .connect_gtk_decoration_layout_notify(move |_| r());
        let weak = Rc::downgrade(self);
        self.window.add_tick_callback(move |_, _| {
            if let Some(w) = weak.upgrade() {
                w.update_metrics();
                w.update_inhibit();
            }
            glib::ControlFlow::Continue
        });

        let weak = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |win| {
            let Some(w) = weak.upgrade() else { return };
            w.audio.suspend(!win.is_active());
            if !win.is_active() && w.page.get() == Page::Game {
                w.pause();
            }
        });

        let weak = Rc::downgrade(self);
        self.window.connect_close_request(move |win| {
            if let Some(w) = weak.upgrade() {
                let mut s = w.settings.borrow_mut();
                s.maximized = win.is_maximized();
                if !win.is_maximized() && !win.is_fullscreen() {
                    s.window_width = win.width();
                    s.window_height = win.height();
                }
                s.save();
            }
            glib::Propagation::Proceed
        });

        let keys = gtk::EventControllerKey::new();
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, _| {
            let Some(w) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            match key {
                gdk::Key::Escape => {
                    w.back();
                    glib::Propagation::Stop
                }
                gdk::Key::space | gdk::Key::p
                    if w.page.get() == Page::Game && w.modals.borrow().is_empty() =>
                {
                    w.pause();
                    glib::Propagation::Stop
                }
                _ => {
                    if let Some(c) = key.to_unicode().filter(|c| c.is_alphabetic()) {
                        w.typed(c.to_ascii_lowercase());
                    }
                    glib::Propagation::Proceed
                }
            }
        });
        self.window.add_controller(keys);
    }

    fn add_actions(self: &Rc<Self>) {
        let fullscreen = gio::SimpleAction::new("fullscreen", None);
        let weak = self.window.downgrade();
        fullscreen.connect_activate(move |_, _| {
            if let Some(w) = weak.upgrade() {
                w.set_fullscreened(!w.is_fullscreen());
            }
        });
        self.window.add_action(&fullscreen);
    }

    fn back(self: &Rc<Self>) {
        if let Some(top) = self.modals.borrow().last().cloned() {
            if top.widget_name() == "pause" {
                self.resume();
            } else if top.widget_name() != "results" {
                self.close_modal();
            }
            return;
        }
        match self.page.get() {
            Page::Game => self.pause(),
            Page::Levels => self.show_page(Page::Main),
            Page::Main => {}
        }
    }

    fn update_header(&self) {
        let fullscreen = self.window.is_fullscreen();
        let hidden = fullscreen || self.window.is_maximized();
        self.toolbar.set_reveal_top_bars(!hidden);
        let layout = self
            .window
            .settings()
            .gtk_decoration_layout()
            .unwrap_or_default();
        let has = |name: &str| layout.split([':', ',']).any(|b| b == name);
        self.restore.set_visible(hidden && has("maximize"));
        self.close.set_visible(hidden && has("close"));
        if self.restore_icon.replace(Some(fullscreen)) != Some(fullscreen) {
            let (icon, pushed, tip) = if fullscreen {
                (
                    "unfullscreen",
                    "unfullscreen-button-pushed",
                    "Leave Fullscreen",
                )
            } else {
                ("restore", "restore-button-pushed", "Restore")
            };
            ui::set_icon(
                &self.restore,
                &self.assets,
                &format!("ui/{icon}-button.png"),
                Some(&format!("ui/{pushed}.png")),
            );
            self.restore.set_tooltip_text(Some(tip));
        }
    }

    fn show_page(self: &Rc<Self>, page: Page) {
        self.page.set(page);
        self.stack.set_visible_child_name(match page {
            Page::Main => "main",
            Page::Levels => "levels",
            Page::Game => "game",
        });
        self.update_header();
        GtkWindowExt::set_focus(&self.window, None::<&gtk::Widget>);
        match page {
            Page::Main | Page::Levels => {
                self.audio.set_music(Some(
                    self.assets
                        .path(&format!("sounds/{}.ogg", self.pack.title_sound)),
                ));
                if page == Page::Levels {
                    self.refresh_levels();
                }
                self.difficulty.queue_draw();
            }
            Page::Game => {}
        }
    }

    fn build_main_page(self: &Rc<Self>) {
        let page = gtk::Overlay::new();
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.set_halign(gtk::Align::Center);
        column.set_valign(gtk::Align::Center);
        column.add_css_class("mvm-margins");

        let title = self.assets.texture("title.png");
        let card = Canvas::new(move |_, s, w, h| {
            let r = rect(0.0, 0.0, w, h);
            let shadow = gtk::gsk::RoundedRect::from_rect(r, 2.0);
            s.append_outset_shadow(&shadow, &rgba(0x000000, 0.35), 0.0, 2.0, 2.0, 8.0);
            s.append_color(&rgba(0xffffff, 1.0), &r);
            let inset = h / 20.0;
            canvas::texture(
                s,
                &title,
                &ui::fit(&title, w - 2.0 * inset, h - 2.0 * inset).offset_r(inset, inset),
            );
        });
        card.add_css_class("mvm-titlecard");
        column.append(&card);

        let track = self.assets.texture("ui/difficulty-selector.png");
        let weak = Rc::downgrade(self);
        let difficulty = &self.difficulty;
        difficulty.imp_set_draw(move |c, s, w, h| {
            let Some(win) = weak.upgrade() else { return };
            let d = win.difficulty().index();
            let base = w / 13.0;
            let ih = w / 3.5;
            canvas::texture(s, &track, &rect(0.0, 0.0, w, ih));
            let marks = [1.2, 6.05, 11.4];
            let color = rgba(DIFFICULTY_COLORS[d], 1.0);
            let bar_h = base * 0.5;
            let bar = rect(
                marks[0] * base - base * 0.25,
                ih / 2.0 - bar_h / 2.0,
                (marks[d] - marks[0]) * base + base * 0.5,
                bar_h,
            );
            canvas::rounded(s, &bar, bar_h / 2.0, &color);
            let size = [1.0, 1.6, 2.0][d] * base;
            let bubble = rect(
                marks[d] * base - size / 2.0,
                ih / 2.0 - size / 2.0,
                size,
                size,
            );
            canvas::rounded(s, &bubble, size / 2.0, &color);
            let l = canvas::layout(c, DIFFICULTY_NAMES[d], h / 4.0, false);
            let (tw, th) = canvas::text_size(&l);
            let x = match d {
                0 => 0.0,
                1 => (w - tw) / 2.0,
                _ => w - tw - th / 4.0,
            };
            s.save();
            s.translate(&gtk::graphene::Point::new(x, h - th));
            s.append_layout(&l, &color);
            s.restore();
        });
        difficulty.add_css_class("mvm-difficulty");
        difficulty.set_halign(gtk::Align::Center);
        difficulty.set_valign(gtk::Align::Center);
        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        click.connect_released(move |g, _, x, _| {
            let Some(win) = weak.upgrade() else { return };
            let w = g.widget().unwrap().width() as f64;
            let d = ((3.0 * x / w).floor() as usize).min(2);
            win.settings.borrow_mut().difficulty = d;
            win.settings.borrow().save();
            win.difficulty.queue_draw();
        });
        difficulty.add_controller(click);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.set_halign(gtk::Align::Center);
        row.add_css_class("mvm-row");
        row.append(difficulty);
        let play = ui::push_button("Play!", "blue");
        play.set_valign(gtk::Align::Center);
        row.append(&play);
        column.append(&row);
        page.set_child(Some(&column));

        let weak = Rc::downgrade(self);
        play.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.show_page(Page::Levels);
            }
        });

        let corner = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        corner.set_halign(gtk::Align::Start);
        corner.set_valign(gtk::Align::End);
        corner.set_margin_start(6);
        corner.set_margin_bottom(6);
        let settings = ui::icon_button(&self.assets, "ui/sound-settings.png", None, "Settings");
        let weak = Rc::downgrade(self);
        settings.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.open_settings();
            }
        });
        let info = ui::icon_button(&self.assets, "ui/tower-info.png", None, "Information");
        let weak = Rc::downgrade(self);
        info.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.open_info();
            }
        });
        corner.append(&settings);
        corner.append(&info);

        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        controls.set_halign(gtk::Align::End);
        controls.set_valign(gtk::Align::Start);
        controls.set_margin_end(6);
        controls.set_margin_top(6);
        let weak = Rc::downgrade(self);
        self.restore.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                if w.window.is_fullscreen() {
                    w.window.unfullscreen();
                } else {
                    w.window.unmaximize();
                }
            }
        });
        controls.append(&self.restore);
        controls.append(&self.close);
        let weak = Rc::downgrade(self);
        self.close.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.window.close();
            }
        });
        page.add_overlay(&controls);
        page.add_overlay(&corner);
        self.stack.add_named(&page, Some("main"));
    }

    fn build_levels_page(self: &Rc<Self>) {
        let page = gtk::Overlay::new();
        let layers = gtk::Overlay::new();
        let under = gtk::Box::new(gtk::Orientation::Vertical, 0);
        under.set_hexpand(true);
        under.set_vexpand(true);
        layers.set_child(Some(&under));
        let backdrop = &self.levels_backdrop;
        backdrop.set_halign(gtk::Align::End);
        backdrop.set_valign(gtk::Align::End);
        backdrop.set_can_target(false);
        layers.add_overlay(backdrop);

        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        self.levels_title.set_margin_top(8);
        let heading = gtk::Box::new(gtk::Orientation::Vertical, 0);
        heading.append(&self.levels_title);
        heading.append(&self.levels_difficulty);
        let header = gtk::CenterBox::new();
        header.set_center_widget(Some(&heading));
        let pages = self.pack.levels.len().div_ceil(LEVELS_PER_PAGE);
        let mut flip = Vec::new();
        for (icon, step, start) in [
            ("go-previous-symbolic", -1i32, true),
            ("go-next-symbolic", 1, false),
        ] {
            let b = gtk::Button::from_icon_name(icon);
            b.add_css_class("flat");
            b.add_css_class("mvm-chevron");
            b.set_focus_on_click(false);
            b.set_valign(gtk::Align::Center);
            b.set_margin_start(6);
            b.set_margin_end(6);
            let weak = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                let Some(w) = weak.upgrade() else { return };
                let target =
                    (w.carousel.position().round() as i32 + step).clamp(0, pages as i32 - 1);
                w.carousel
                    .scroll_to(&w.carousel.nth_page(target as u32), true);
            });
            if start {
                header.set_start_widget(Some(&b));
            } else {
                header.set_end_widget(Some(&b));
            }
            flip.push(b);
        }
        column.append(&header);
        self.carousel.set_vexpand(true);
        self.carousel.set_hexpand(true);
        self.carousel.set_spacing(48);
        let mut tiles = Vec::new();
        for p in 0..pages {
            let grid = gtk::Grid::new();
            grid.set_column_homogeneous(true);
            grid.set_row_homogeneous(true);
            grid.set_hexpand(true);
            grid.set_vexpand(true);
            grid.set_margin_start(24);
            grid.set_margin_end(24);
            grid.set_margin_bottom(8);
            grid.set_row_spacing(8);
            grid.set_column_spacing(8);
            grid.set_valign(gtk::Align::Center);
            for i in 0..LEVELS_PER_PAGE {
                let level = p * LEVELS_PER_PAGE + i;
                if level >= self.pack.levels.len() {
                    break;
                }
                let tile = self.level_tile(level);
                grid.attach(&tile, (i % 3) as i32, (i / 3) as i32, 1, 1);
                tiles.push(tile);
            }
            self.carousel.append(&grid);
        }
        self.level_tiles.replace(tiles);
        column.append(&self.carousel);
        let dots = adw::CarouselIndicatorDots::new();
        dots.set_carousel(Some(&self.carousel));
        dots.set_margin_bottom(4);
        column.append(&dots);
        layers.add_overlay(&column);
        page.set_child(Some(&layers));

        let update = {
            let flip = flip.clone();
            move |i: u32| {
                flip[0].set_sensitive(i > 0);
                flip[1].set_sensitive((i as usize) + 1 < pages);
            }
        };
        update(self.settings.borrow().level_page);
        let weak = Rc::downgrade(self);
        self.carousel.connect_page_changed(move |_, i| {
            update(i);
            if let Some(w) = weak.upgrade() {
                w.settings.borrow_mut().level_page = i;
            }
        });

        let home = ui::icon_button(&self.assets, "ui/main-menu-button.png", None, "Main Menu");
        home.set_halign(gtk::Align::Start);
        home.set_valign(gtk::Align::End);
        home.set_margin_start(6);
        home.set_margin_bottom(6);
        let weak = Rc::downgrade(self);
        home.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.show_page(Page::Main);
            }
        });
        page.add_overlay(&home);

        let score = gtk::Button::new();
        score.add_css_class("flat");
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let star = ui::picture(&self.assets, "ui/dark-star.png");
        star.set_size_request(28, 28);
        row.append(&star);
        row.append(&self.levels_points);
        score.set_child(Some(&row));
        score.set_halign(gtk::Align::End);
        score.set_valign(gtk::Align::End);
        score.set_margin_end(6);
        score.set_margin_bottom(6);
        score.set_tooltip_text(Some("Score"));
        let weak = Rc::downgrade(self);
        score.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.open_score();
            }
        });
        page.add_overlay(&score);
        self.stack.add_named(&page, Some("levels"));
    }

    fn level_tile(self: &Rc<Self>, level: usize) -> Canvas {
        let weak = Rc::downgrade(self);
        let preview = self
            .assets
            .texture(&format!("previews/level{}.jpg", level + 1));
        let tile = Canvas::new(move |c, s, w, h| {
            let Some(win) = weak.upgrade() else { return };
            let progress = win.progress.borrow();
            let p = &progress.difficulties[win.difficulty().index()];
            let base = (h / 1.85).min(w / 1.5);
            let (sw, sh) = (base * 1.5, base);
            let x = (w - sw) / 2.0;
            let y = (h - sh) / 2.0;
            let r = rect(x, y, sw, sh);
            let unlocked =
                level <= p.highest_unlocked || std::env::var_os("MVM_UNLOCK_ALL").is_some();
            let radius = base * 0.18;
            let rr = gtk::gsk::RoundedRect::from_rect(r, radius);
            s.push_rounded_clip(&rr);
            if unlocked {
                let (pw, ph) = (preview.width() as f32, preview.height() as f32);
                let k = (sw / pw).max(sh / ph);
                canvas::texture(
                    s,
                    &preview,
                    &rect(
                        x + (sw - pw * k) / 2.0,
                        y + (sh - ph * k) / 2.0,
                        pw * k,
                        ph * k,
                    ),
                );
            } else {
                s.append_color(&rgba(0xffffff, 1.0), &r);
            }
            s.pop();
            let d = base / 2.0;
            let badge = rect(x + (sw - d) / 2.0, y + sh - d - 4.0, d, d);
            if unlocked {
                canvas::rounded(s, &badge, d / 2.0, &rgba(0xededed, 0.8));
                let l = canvas::layout(c, &(level + 1).to_string(), d / 2.0, false);
                let (tw, th) = canvas::text_size(&l);
                s.save();
                s.translate(&gtk::graphene::Point::new(
                    badge.x() + (d - tw) / 2.0,
                    badge.y() + (d - th) / 2.0,
                ));
                s.append_layout(&l, &rgba(0x333333, 1.0));
                s.restore();
                let reward = win.pack.levels[level].reward_points.max(1);
                let stars = (3 * p.highscore(level) / reward).clamp(0, 3);
                let st = win.assets.texture(&format!("ui/three-stars-{stars}.png"));
                let stw = base;
                let sth = stw / 3.0;
                canvas::texture(
                    s,
                    &st,
                    &ui::fit(&st, stw, sth).offset_r((w - stw) / 2.0, y - sth - sth / 4.0),
                );
            } else {
                canvas::texture(s, &win.assets.texture("ui/lock.png"), &badge);
            }
        });
        tile.set_hexpand(true);
        tile.set_vexpand(true);
        tile.set_cursor_from_name(Some("pointer"));
        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        click.connect_released(move |_, _, _, _| {
            let Some(win) = weak.upgrade() else { return };
            let unlocked = level
                <= win.progress.borrow().difficulties[win.difficulty().index()].highest_unlocked
                || std::env::var_os("MVM_UNLOCK_ALL").is_some();
            if unlocked {
                win.open_level_splash(level);
            }
        });
        tile.add_controller(click);
        tile
    }

    fn refresh_levels(self: &Rc<Self>) {
        let d = self.difficulty().index();
        self.levels_title.set_label(&self.pack.name);
        self.levels_difficulty.set_label(DIFFICULTY_NAMES[d]);
        self.levels_difficulty
            .set_css_classes(&["mvm-subtitle", ["easy", "medium", "hard"][d]]);
        self.levels_points
            .set_label(&self.progress.borrow().difficulties[d].points.to_string());
        for t in self.level_tiles.borrow().iter() {
            t.queue_draw();
        }
        let page = self
            .settings
            .borrow()
            .level_page
            .min(self.carousel.n_pages().saturating_sub(1));
        if page < self.carousel.n_pages() {
            self.carousel
                .scroll_to(&self.carousel.nth_page(page), false);
        }
        let n = self.pack.towers.len() + self.pack.enemies.len();
        let pick = (glib::random_int_range(0, n as i32)) as usize;
        let (image, base) = if pick < self.pack.towers.len() {
            let c = &self.pack.towers[pick].configs[0];
            (format!("towers/{}", c.image), c.base_size)
        } else {
            let e = self
                .pack
                .enemies
                .values()
                .nth(pick - self.pack.towers.len())
                .unwrap();
            (format!("enemies/{}", e.image), e.base_size)
        };
        let tex = self.assets.texture(&image);
        self.levels_backdrop.imp_set_draw(move |_, s, w, h| {
            s.push_opacity(0.2);
            canvas::frame(s, &tex, base, 0, 0, &rect(0.0, 0.0, w, h));
            s.pop();
        });
        let size = (self.metrics.get().height * 0.75) as i32;
        self.levels_backdrop.set_size_request(size, size);
        self.levels_backdrop.queue_draw();
    }

    fn build_panel(assets: &Rc<Assets>) -> Panel {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 4);
        root.add_css_class("mvm-panel");
        root.set_hexpand(false);
        let stats = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        stats.set_margin_start(6);
        stats.set_margin_end(6);
        let stat = |icon: &str| {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 2);
            let p = ui::picture(assets, icon);
            p.set_size_request(18, 18);
            let l = gtk::Label::new(Some("0"));
            l.add_css_class("mvm-panel-value");
            b.append(&p);
            b.append(&l);
            (b, l)
        };
        let (mb, money) = stat("ui/dollar.png");
        let (lb, lives) = stat("ui/heart.png");
        let (pb, points) = stat("ui/star.png");
        stats.append(&mb);
        stats.append(&lb);
        stats.append(&pb);
        let header = gtk::Box::new(gtk::Orientation::Vertical, 4);
        header.add_css_class("mvm-panel-header");
        let wave = gtk::Label::new(None);
        wave.add_css_class("mvm-panel-wave");
        wave.set_margin_top(6);
        wave.set_margin_start(6);
        wave.set_margin_end(6);
        header.append(&wave);
        header.append(&stats);
        root.append(&header);
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 3);
        rows.set_margin_start(6);
        rows.set_margin_end(6);
        rows.set_margin_top(6);
        rows.set_margin_bottom(6);
        root.append(&rows);
        let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.append(&spacer);
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        buttons.set_margin_start(6);
        buttons.set_margin_end(6);
        buttons.set_margin_top(6);
        buttons.set_margin_bottom(6);
        buttons.set_valign(gtk::Align::End);
        let speed1 = ui::icon_button(
            assets,
            "ui/1x-button.png",
            Some("ui/1x-button-pushed.png"),
            "Normal Speed",
        );
        let speed2 = ui::icon_button(
            assets,
            "ui/2x-button.png",
            Some("ui/2x-button-pushed.png"),
            "Double Speed",
        );
        speed1.set_visible(false);
        root.append(&buttons);
        Panel {
            root,
            stats,
            money,
            lives,
            points,
            wave,
            header,
            cluster: gtk::Box::new(gtk::Orientation::Vertical, 6),
            rows,
            spacer,
            tiles: RefCell::default(),
            buttons,
            speed1,
            speed2,
        }
    }

    fn build_game_page(self: &Rc<Self>) {
        let pause = ui::icon_button(
            &self.assets,
            "ui/pause-button.png",
            Some("ui/pause-button-pushed.png"),
            "Pause",
        );
        let weak = Rc::downgrade(self);
        pause.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.pause();
            }
        });
        self.panel.buttons.append(&pause);
        self.panel.buttons.append(&self.panel.speed1);
        self.panel.buttons.append(&self.panel.speed2);
        for (button, speed) in [(&self.panel.speed1, 1), (&self.panel.speed2, 2)] {
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(w) = weak.upgrade() {
                    if let Some(g) = w.game.borrow_mut().as_mut() {
                        g.speed = speed;
                    }
                    w.refresh_panel();
                }
            });
        }

        let tiles = (0..self.pack.towers.len())
            .map(|i| self.shop_tile(i))
            .collect();
        self.panel.tiles.replace(tiles);

        let weak = Rc::downgrade(self);
        self.board.imp_set_draw(move |c, s, w, h| {
            let Some(win) = weak.upgrade() else { return };
            if let Some(g) = win.game.borrow().as_ref() {
                board::draw(c, s, w, h, g, &win.view.borrow(), &win.assets);
            }
        });
        let weak = Rc::downgrade(self);
        self.board.add_tick_callback(move |_, clock| {
            if let Some(w) = weak.upgrade() {
                w.frame(clock.frame_time());
            }
            glib::ControlFlow::Continue
        });
        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        click.connect_released(move |_, _, x, y| {
            if let Some(w) = weak.upgrade() {
                w.board_clicked(x, y);
            }
        });
        self.board.add_controller(click);
        let press = gtk::GestureLongPress::new();
        let weak = Rc::downgrade(self);
        press.connect_pressed(move |_, x, y| {
            if let Some(w) = weak.upgrade() {
                w.board_long_press(x, y);
            }
        });
        self.board.add_controller(press);
        let drag = gtk::GestureDrag::new();
        let weak = Rc::downgrade(self);
        drag.connect_drag_begin(move |_, x, y| {
            if let Some(w) = weak.upgrade() {
                *w.stroke.borrow_mut() = vec![(x as f32, y as f32)];
            }
        });
        let weak = Rc::downgrade(self);
        drag.connect_drag_update(move |d, dx, dy| {
            if let (Some(w), Some((x, y))) = (weak.upgrade(), d.start_point()) {
                w.stroke
                    .borrow_mut()
                    .push(((x + dx) as f32, (y + dy) as f32));
            }
        });
        let weak = Rc::downgrade(self);
        drag.connect_drag_end(move |_, _, _| {
            if let Some(w) = weak.upgrade() {
                w.board_stroke();
            }
        });
        self.board.add_controller(drag);

        self.board.set_hexpand(true);
        self.board.set_vexpand(true);
        self.board_overlay.set_child(Some(&self.board));
        self.game_box.append(&self.board_overlay);
        self.game_box.append(&self.panel.root);
        self.stack.add_named(&self.game_box, Some("game"));
    }

    fn place_panel(&self) {
        self.plan.set(None);
        self.update_panel_size();
    }

    fn apply_plan(&self, plan: Plan, old: Option<Plan>) {
        let p = &self.panel;
        let left = self.settings.borrow().controls_left;
        let align = if left {
            gtk::Align::Start
        } else {
            gtk::Align::End
        };
        if old.is_none_or(|o| o.bottom != plan.bottom || o.per_row != plan.per_row) {
            for w in [
                p.header.clone().upcast::<gtk::Widget>(),
                p.buttons.clone().upcast(),
                p.cluster.clone().upcast(),
                p.rows.clone().upcast(),
                p.spacer.clone().upcast(),
            ] {
                if let Some(parent) = w.parent() {
                    if let Ok(o) = parent.clone().downcast::<gtk::Overlay>() {
                        o.remove_overlay(&w);
                    } else if let Ok(b) = parent.downcast::<gtk::Box>() {
                        b.remove(&w);
                    }
                }
            }
            if plan.bottom {
                self.game_box.set_orientation(gtk::Orientation::Vertical);
                p.root.set_orientation(gtk::Orientation::Horizontal);
                p.spacer.set_vexpand(false);
                p.spacer.set_hexpand(true);
                p.spacer.set_size_request(BAR_GAP as i32, -1);
                p.header.add_css_class("mvm-stats-float");
                p.header.set_valign(gtk::Align::Start);
                p.cluster.set_orientation(gtk::Orientation::Vertical);
                p.cluster.set_valign(gtk::Align::Fill);
                p.cluster.append(&p.header);
                p.cluster.append(&p.buttons);
                p.root.append(&p.cluster);
                p.root.append(&p.spacer);
                p.root.append(&p.rows);
                p.buttons.set_valign(gtk::Align::Center);
                p.rows.set_valign(gtk::Align::Center);
            } else {
                self.game_box.set_orientation(gtk::Orientation::Horizontal);
                p.root.set_orientation(gtk::Orientation::Vertical);
                p.spacer.set_hexpand(false);
                p.spacer.set_vexpand(true);
                p.spacer.set_size_request(-1, -1);
                p.header.remove_css_class("mvm-stats-float");
                p.header.set_valign(gtk::Align::Fill);
                p.header.set_margin_top(0);
                p.header.set_margin_start(0);
                p.header.set_margin_end(0);
                p.root.append(&p.header);
                p.root.append(&p.rows);
                p.root.append(&p.spacer);
                p.root.append(&p.buttons);
                p.buttons.set_valign(gtk::Align::End);
                p.rows.set_valign(gtk::Align::Start);
            }
            while let Some(row) = p.rows.first_child() {
                let row = row.downcast::<gtk::Box>().unwrap();
                while let Some(t) = row.first_child() {
                    row.remove(&t);
                }
                p.rows.remove(&row);
            }
            for chunk in p.tiles.borrow().chunks(plan.per_row) {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 3);
                for t in chunk {
                    row.append(t);
                }
                p.rows.append(&row);
            }
        }
        let mut row = p.rows.first_child();
        while let Some(r) = row {
            r.set_halign(align);
            row = r.next_sibling();
        }
        p.header.set_halign(gtk::Align::Fill);
        p.stats.set_halign(gtk::Align::Center);
        p.wave.set_halign(gtk::Align::Center);
        p.wave.set_xalign(0.5);
        p.stats.set_direction(gtk::TextDirection::Ltr);
        p.rows.set_halign(align);
        if plan.bottom {
            let first = if left {
                &p.rows.clone().upcast::<gtk::Widget>()
            } else {
                &p.cluster.clone().upcast()
            };
            p.root.reorder_child_after(first, None::<&gtk::Widget>);
            p.root.reorder_child_after(&p.spacer, Some(first));
            let edge = if left {
                gtk::Align::End
            } else {
                gtk::Align::Start
            };
            p.header.set_halign(edge);
            p.header.set_css_classes(&[
                "mvm-panel-header",
                "mvm-stats-float",
                if left { "tab-right" } else { "tab-left" },
            ]);
            p.cluster
                .set_margin_start(if left { PAD as i32 } else { 0 });
            p.cluster.set_margin_end(if left { 0 } else { PAD as i32 });
            p.buttons.set_halign(gtk::Align::Center);
        } else {
            p.buttons.set_halign(align);
            if left {
                self.game_box
                    .reorder_child_after(&p.root, None::<&gtk::Widget>);
            } else {
                self.game_box
                    .reorder_child_after(&p.root, Some(&self.board_overlay));
            }
        }
        if plan.bottom {
            self.game_box
                .reorder_child_after(&p.root, Some(&self.board_overlay));
        }
        p.root
            .set_size_request(if plan.bottom { -1 } else { plan.panel_w }, -1);
        for t in p.tiles.borrow().iter() {
            t.set_size_request(plan.tile, plan.tile);
        }
        let mut child = p.buttons.first_child();
        while let Some(c) = child {
            c.set_size_request(plan.button, plan.button);
            child = c.next_sibling();
        }
        {
            let mut view = self.view.borrow_mut();
            view.split = plan.split;
        }
        self.board.queue_draw();
    }

    fn shop_tile(self: &Rc<Self>, index: usize) -> Canvas {
        let weak = Rc::downgrade(self);
        let tile = Canvas::new(move |c, s, w, h| {
            let Some(win) = weak.upgrade() else { return };
            let game = win.game.borrow();
            let Some(g) = game.as_ref() else { return };
            let cfg = &win.pack.towers[index].configs[0];
            let locked = g.locked[index][0];
            let points = win.progress.borrow().difficulties[win.difficulty().index()].points;
            let empty_selected = win
                .view
                .borrow()
                .selected
                .is_some_and(|f| g.towers[f].is_none() && g.tower_allowed(f));
            let enabled = if locked {
                points >= cfg.unlock_points
            } else {
                empty_selected && g.money >= cfg.cost
            };
            let r = rect(0.0, 0.0, w, h);
            s.append_color(&rgba(0xededed, 1.0), &r);
            s.push_opacity(if enabled { 1.0 } else { 0.3 });
            canvas::frame(
                s,
                &win.assets.texture(&format!("towers/{}", cfg.image)),
                cfg.base_size,
                0,
                0,
                &r,
            );
            s.pop();
            if locked {
                canvas::texture(
                    s,
                    &win.assets.texture("ui/lock.png"),
                    &rect(w / 2.0, h / 2.0, w / 2.0, h / 2.0),
                );
            } else {
                canvas::price_tag(c, s, w, h, h / 2.6, w * 1.5, &format!("{}$", cfg.cost));
            }
        });
        tile.set_cursor_from_name(Some("pointer"));
        tile.set_tooltip_text(Some(&self.pack.towers[index].name));
        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        click.connect_released(move |_, _, _, _| {
            if let Some(w) = weak.upgrade() {
                w.shop_clicked(index);
            }
        });
        tile.add_controller(click);
        let press = gtk::GestureLongPress::new();
        let weak = Rc::downgrade(self);
        press.connect_pressed(move |_, _, _| {
            if let Some(w) = weak.upgrade() {
                w.open_tower_info(index, 0);
            }
        });
        tile.add_controller(press);
        let right = gtk::GestureClick::new();
        right.set_button(3);
        let weak = Rc::downgrade(self);
        right.connect_released(move |_, _, _, _| {
            if let Some(w) = weak.upgrade() {
                w.open_tower_info(index, 0);
            }
        });
        tile.add_controller(right);
        tile
    }

    fn shop_clicked(self: &Rc<Self>, index: usize) {
        let locked = self
            .game
            .borrow()
            .as_ref()
            .is_some_and(|g| g.locked[index][0]);
        if locked {
            self.open_tower_info(index, 0);
            return;
        }
        let sel = self.view.borrow().selected;
        let mut built = false;
        if let (Some(f), Some(g)) = (sel, self.game.borrow_mut().as_mut()) {
            built = g.build(f, index);
        }
        if built {
            self.view.borrow_mut().selected = None;
        }
        self.refresh_panel();
        self.board.queue_draw();
    }

    fn board_stroke(self: &Rc<Self>) {
        let stroke = std::mem::take(&mut *self.stroke.borrow_mut());
        let (x0, x1) = stroke
            .iter()
            .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.0), a.1.max(p.0)));
        let (y0, y1) = stroke
            .iter()
            .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
        if (x1 - x0).max(y1 - y0) < 20.0 {
            return;
        }
        if self.running() {
            self.typed(gesture::letter(&stroke).unwrap_or('?'));
        }
    }

    fn typed(self: &Rc<Self>, c: char) {
        let now = Instant::now();
        let mut typed = self.typed.borrow_mut();
        if typed.1.is_some_and(|t| now - t > CHEAT_GAP) {
            typed.0.clear();
        }
        typed.1 = Some(now);
        typed.0.push(c);
        if typed.0.len() > 3 {
            typed.0.remove(0);
        }
        let Some(&(_, cheat)) = CHEATS.iter().find(|c| c.0 == typed.0) else {
            return;
        };
        if self.running() {
            typed.0.clear();
            drop(typed);
            self.cheat(cheat);
        }
    }

    fn update_inhibit(&self) {
        let running = self.running();
        if running == self.inhibit.get().is_some() {
            return;
        }
        let Some(app) = self.window.application() else {
            return;
        };
        match self.inhibit.take() {
            Some(0) => {}
            Some(cookie) => app.uninhibit(cookie),
            None => {
                let cookie = app.inhibit(
                    Some(&self.window),
                    gtk::ApplicationInhibitFlags::IDLE,
                    Some("Playing a level"),
                );
                self.inhibit.set(Some(cookie));
            }
        }
    }

    fn running(&self) -> bool {
        self.page.get() == Page::Game
            && self
                .game
                .borrow()
                .as_ref()
                .is_some_and(|g| g.status == Status::Running)
    }

    fn cheat(self: &Rc<Self>, cheat: Cheat) {
        match cheat {
            Cheat::Money => {
                if let Some(g) = self.game.borrow_mut().as_mut() {
                    g.money = g.money.saturating_add(g.level.start_money.saturating_mul(100));
                }
            }
            Cheat::Towers => {
                let d = self.difficulty().index();
                {
                    let mut progress = self.progress.borrow_mut();
                    for t in &self.pack.towers {
                        for level in 0..t.configs.len() {
                            progress.difficulties[d].unlock_tower(t.id, level);
                        }
                    }
                    progress.save();
                }
                let locked = self.locked();
                if let Some(g) = self.game.borrow_mut().as_mut() {
                    g.locked = locked;
                }
                self.shown.set((-1, -1, -1, -1, usize::MAX));
            }
        }
        let sound = self.assets.path("sounds/cash.wav");
        if sound.exists() {
            self.audio.effect(sound);
        }
        self.refresh_panel();
    }

    fn board_clicked(self: &Rc<Self>, x: f64, y: f64) {
        GtkWindowExt::set_focus(&self.window, None::<&gtk::Widget>);
        let (w, h) = (self.board.width() as f32, self.board.height() as f32);
        let action = {
            let game = self.game.borrow();
            let Some(g) = game.as_ref() else { return };
            if g.status != Status::Running {
                return;
            }
            let geo = Geometry::new(g, w, h, &self.view.borrow());
            let sel = self.view.borrow().selected;
            if let Some(f) = sel
                && g.towers[f].is_some()
                && let Some(hit) = board::popup_hit(g, &geo, f, w, h, x, y)
            {
                hit.map(|a| (f, a))
            } else {
                let field = geo.field_at(g, x, y).filter(|&f| g.tower_allowed(f));
                self.view.borrow_mut().selected = field;
                None
            }
        };
        if let Some((field, a)) = action {
            match a {
                PopupAction::Info => {
                    let (t, l) = {
                        let game = self.game.borrow();
                        let tw = game.as_ref().unwrap().towers[field].as_ref().unwrap();
                        (tw.template, tw.level)
                    };
                    self.open_tower_info(t, l);
                }
                PopupAction::Upgrade => {
                    let (locked, t, l) = {
                        let game = self.game.borrow();
                        let g = game.as_ref().unwrap();
                        let tw = g.towers[field].as_ref().unwrap();
                        (
                            g.locked[tw.template][tw.level + 1],
                            tw.template,
                            tw.level + 1,
                        )
                    };
                    if locked {
                        self.open_tower_info(t, l);
                    } else if self.game.borrow_mut().as_mut().unwrap().upgrade(field) {
                        self.view.borrow_mut().selected = None;
                    }
                }
                PopupAction::Sell => {
                    self.game.borrow_mut().as_mut().unwrap().sell(field);
                }
            }
        }
        self.refresh_panel();
        self.board.queue_draw();
    }

    fn board_long_press(self: &Rc<Self>, x: f64, y: f64) {
        let (w, h) = (self.board.width() as f32, self.board.height() as f32);
        let info = {
            let game = self.game.borrow();
            let Some(g) = game.as_ref() else { return };
            let geo = Geometry::new(g, w, h, &self.view.borrow());
            geo.field_at(g, x, y)
                .and_then(|f| g.towers[f].as_ref())
                .map(|t| (t.template, t.level))
        };
        if let Some((t, l)) = info {
            self.open_tower_info(t, l);
        }
    }

    fn start_level(self: &Rc<Self>, level: usize) {
        self.close_all_modals();
        let game = Game::new(self.pack.clone(), level, self.difficulty(), self.locked());
        self.audio.set_music(Some(
            self.assets
                .path(&format!("sounds/{}.ogg", self.pack.levels[level].sound)),
        ));
        self.game.replace(Some(game));
        self.view.borrow_mut().reset(now_secs(&self.board));
        self.clock.set(None);
        self.acc.set(0.0);
        self.shown.set((-1, -1, -1, -1, usize::MAX));
        self.show_page(Page::Game);
        self.refresh_panel();
        GtkWindowExt::set_focus(&self.window, None::<&gtk::Widget>);
    }

    fn frame(self: &Rc<Self>, frame_time: i64) {
        if self.page.get() != Page::Game {
            self.clock.set(None);
            return;
        }
        let dt = self
            .clock
            .replace(Some(frame_time))
            .map_or(0.0, |l| (frame_time - l) as f64 / 1e6);
        let tick = 1.0 / TPS as f64;
        let mut acc = (self.acc.get() + dt).min(tick * 5.0);
        let mut events = Vec::new();
        if let Some(g) = self.game.borrow_mut().as_mut() {
            while acc >= tick {
                acc -= tick;
                g.tick();
            }
            events.append(&mut g.events);
        }
        self.acc.set(acc);
        let now = frame_time as f64 / 1e6;
        if let Some(g) = self.game.borrow().as_ref() {
            self.view.borrow_mut().advance(now, g);
        }
        let mut finished = None;
        for e in events {
            match e {
                Event::ShotSound(sound) => self
                    .audio
                    .effect(self.assets.path(&format!("towers/{sound}.wav"))),
                Event::Explosion(x, y) => {
                    self.view.borrow_mut().explode(x, y);
                    self.audio.effect(self.assets.path("enemies/Explosion.wav"));
                }
                Event::LifeLost => {}
                Event::Won => finished = Some(true),
                Event::Lost => finished = Some(false),
            }
        }
        self.refresh_panel();
        self.board.queue_draw();
        if let Some(won) = finished {
            self.finish(won);
        }
    }

    fn refresh_panel(&self) {
        let game = self.game.borrow();
        let Some(g) = game.as_ref() else { return };
        let points = self.progress.borrow().difficulties[self.difficulty().index()].points;
        let sel = self.view.borrow().selected.unwrap_or(usize::MAX);
        let state = (g.money, g.lives, points, g.current_wave, sel);
        if state != self.shown.get() {
            self.shown.set(state);
            self.panel.money.set_label(&g.money.to_string());
            self.panel.lives.set_label(&g.lives.to_string());
            self.panel.points.set_label(&points.to_string());
            self.panel.wave.set_label(&format!(
                "Level {} · Wave {}/{}",
                g.level_index + 1,
                (g.current_wave + 1).max(0),
                g.waves()
            ));
            for t in self.panel.tiles.borrow().iter() {
                t.queue_draw();
            }
        }
        self.panel.speed1.set_visible(g.speed == 2);
        self.panel.speed2.set_visible(g.speed == 1);
    }

    fn pause(self: &Rc<Self>) {
        let paused = {
            let mut game = self.game.borrow_mut();
            match game.as_mut() {
                Some(g) if g.status == Status::Running => {
                    g.pause();
                    true
                }
                _ => false,
            }
        };
        if paused && self.page.get() == Page::Game {
            self.open_pause();
        }
    }

    fn resume(self: &Rc<Self>) {
        self.close_all_modals();
        if let Some(g) = self.game.borrow_mut().as_mut() {
            g.resume();
        }
        self.clock.set(None);
        GtkWindowExt::set_focus(&self.window, None::<&gtk::Widget>);
    }

    fn finish(self: &Rc<Self>, won: bool) {
        let (level, earned) = {
            let game = self.game.borrow();
            let g = game.as_ref().unwrap();
            (g.level_index, g.earned_points())
        };
        let d = self.difficulty().index();
        let mut best = false;
        if won {
            let mut progress = self.progress.borrow_mut();
            let p = &mut progress.difficulties[d];
            let hs = p.highscore(level);
            if earned > hs {
                p.points += earned - hs;
                p.total_points += earned - hs;
                p.highscores.insert(level, earned);
            }
            best = earned == p.highscore(level);
            if level == p.highest_unlocked {
                p.highest_unlocked += 1;
            }
            progress.save();
        }
        self.view.borrow_mut().selected = None;
        self.open_results(won, level, earned, best);
    }

    fn quit_game(self: &Rc<Self>, page: Page) {
        self.close_all_modals();
        self.game.replace(None);
        self.show_page(page);
    }

    fn push_modal(self: &Rc<Self>, widget: &gtk::Widget) {
        self.overlay.add_overlay(widget);
        self.modals.borrow_mut().push(widget.clone());
    }

    fn close_modal(self: &Rc<Self>) {
        if let Some(w) = self.modals.borrow_mut().pop() {
            self.overlay.remove_overlay(&w);
        }
    }

    fn close_all_modals(self: &Rc<Self>) {
        while !self.modals.borrow().is_empty() {
            self.close_modal();
        }
    }

    fn modal(
        self: &Rc<Self>,
        name: &str,
        title: Option<&str>,
        dismiss: bool,
    ) -> (gtk::Overlay, gtk::Overlay) {
        let outer = gtk::Overlay::new();
        outer.set_widget_name(name);
        outer.add_css_class("mvm-modal");
        let back = gtk::Box::new(gtk::Orientation::Vertical, 0);
        back.set_hexpand(true);
        back.set_vexpand(true);
        outer.set_child(Some(&back));
        if dismiss {
            let click = gtk::GestureClick::new();
            let weak = Rc::downgrade(self);
            let name = name.to_string();
            click.connect_released(move |_, _, _, _| {
                if let Some(w) = weak.upgrade() {
                    if name == "pause" {
                        w.resume();
                    } else {
                        w.close_modal();
                    }
                }
            });
            back.add_controller(click);
        }
        let inner = gtk::Overlay::new();
        inner.add_css_class("mvm-modal-box");
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.set_hexpand(true);
        content.set_vexpand(true);
        let stop = gtk::GestureClick::new();
        stop.set_propagation_phase(gtk::PropagationPhase::Capture);
        content.add_controller(stop);
        inner.set_child(Some(&content));
        if let Some(t) = title {
            let l = ui::label(t, "mvm-text");
            l.set_valign(gtk::Align::Start);
            l.set_halign(gtk::Align::Center);
            l.set_margin_top(self.metrics.get().margins as i32);
            inner.add_overlay(&l);
        }
        outer.add_overlay(&inner);
        let (w, h) = (self.overlay.width(), self.overlay.height());
        let side = if w < h { 0.06 } else { 0.14 };
        inner.set_margin_start((w as f32 * side) as i32);
        inner.set_margin_end((w as f32 * side) as i32);
        inner.set_margin_top((h as f32 * 0.14) as i32);
        inner.set_margin_bottom((h as f32 * 0.14) as i32);
        (outer, inner)
    }

    fn open_pause(self: &Rc<Self>) {
        let level = self.game.borrow().as_ref().map_or(0, |g| g.level_index);
        let (outer, inner) = self.modal("pause", Some(&format!("LEVEL {}", level + 1)), true);
        let column = gtk::Box::new(
            gtk::Orientation::Vertical,
            (self.metrics.get().height / 30.0) as i32,
        );
        column.set_halign(gtk::Align::Center);
        column.set_valign(gtk::Align::Center);
        for (icon, text, which) in [
            ("ui/reset-button.png", "Restart level", 0),
            ("ui/levels-view-button.png", "Back to level selection", 1),
            ("ui/main-menu-button.png", "Back to main menu", 2),
        ] {
            let b = self.list_item(icon, text);
            let weak = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                let Some(w) = weak.upgrade() else { return };
                match which {
                    0 => w.start_level(level),
                    1 => w.quit_game(Page::Levels),
                    _ => w.quit_game(Page::Main),
                }
            });
            column.append(&b);
        }
        inner.add_overlay(&column);

        let resume = ui::icon_button(
            &self.assets,
            "ui/play-button.png",
            Some("ui/play-button-pushed.png"),
            "Resume",
        );
        resume.add_css_class("mvm-round");
        resume.add_css_class("mvm-icon-large");
        resume.set_halign(gtk::Align::Start);
        resume.set_valign(gtk::Align::End);
        let weak = Rc::downgrade(self);
        resume.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.resume();
            }
        });
        inner.add_overlay(&resume);

        let sound = gtk::Button::new();
        sound.add_css_class("mvm-icon");
        sound.add_css_class("mvm-icon-large");
        sound.add_css_class("mvm-round");
        sound.add_css_class("flat");
        sound.set_tooltip_text(Some("Sound"));
        sound.set_halign(gtk::Align::End);
        sound.set_valign(gtk::Align::End);
        let set = {
            let assets = self.assets.clone();
            move |b: &gtk::Button, on: bool| {
                if on {
                    ui::set_icon(
                        b,
                        &assets,
                        "ui/sound-off-button.png",
                        Some("ui/sound-off-button-pushed.png"),
                    );
                } else {
                    ui::set_icon(
                        b,
                        &assets,
                        "ui/sound-on-button.png",
                        Some("ui/sound-on-button-pushed.png"),
                    );
                }
            }
        };
        set(&sound, self.settings.borrow().sound);
        let weak = Rc::downgrade(self);
        sound.connect_clicked(move |b| {
            let Some(w) = weak.upgrade() else { return };
            let on = !w.settings.borrow().sound;
            w.settings.borrow_mut().sound = on;
            w.settings.borrow().save();
            w.apply_audio();
            set(b, on);
        });
        inner.add_overlay(&sound);
        self.push_modal(outer.upcast_ref());
    }

    fn list_item(&self, icon: &str, text: &str) -> gtk::Button {
        let b = gtk::Button::new();
        b.add_css_class("flat");
        b.add_css_class("mvm-list-item");
        b.set_focus_on_click(false);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let p = ui::picture(&self.assets, icon);
        let size = (self.metrics.get().height / 8.0 * 0.8) as i32;
        p.set_size_request(size, size);
        row.append(&p);
        let l = gtk::Label::new(Some(text));
        l.set_xalign(0.0);
        row.append(&l);
        b.set_child(Some(&row));
        b
    }

    fn apply_audio(&self) {
        let s = self.settings.borrow();
        self.audio
            .configure(s.sound, s.music_volume, s.effects_volume);
    }

    fn stars_picture(&self, rel: &str) -> Canvas {
        let p = ui::picture(&self.assets, rel);
        p.add_css_class("mvm-stars");
        p.set_halign(gtk::Align::Center);
        p
    }

    fn open_level_splash(self: &Rc<Self>, level: usize) {
        let (outer, inner) = self.modal("splash", None, true);
        let title = ui::label(&format!("LEVEL {}", level + 1), "mvm-title");
        title.set_valign(gtk::Align::Start);
        title.set_margin_top(self.metrics.get().margins as i32);
        inner.add_overlay(&title);
        let d = self.difficulty().index();
        let hs = self.progress.borrow().difficulties[d].highscore(level);
        let reward = self.pack.levels[level].reward_points.max(1);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 8);
        column.set_valign(gtk::Align::Center);
        column.set_halign(gtk::Align::Center);
        column.append(&self.stars_picture(&format!(
            "ui/three-stars-{}.png",
            (3 * hs / reward).clamp(0, 3)
        )));
        let best = ui::label(&format!("Best Score: {hs}/{reward}"), "mvm-huge");
        best.set_wrap(true);
        best.set_justify(gtk::Justification::Center);
        column.append(&best);
        column.set_margin_bottom((self.metrics.get().button * 1.5) as i32);
        inner.add_overlay(&column);
        let play = ui::push_button("Play", "blue");
        play.set_halign(gtk::Align::Center);
        play.set_valign(gtk::Align::End);
        play.set_margin_bottom((self.metrics.get().button / 2.0) as i32);
        let weak = Rc::downgrade(self);
        play.connect_clicked(move |_| {
            let Some(w) = weak.upgrade() else { return };
            if !w.settings.borrow().tutorial_shown {
                w.settings.borrow_mut().tutorial_shown = true;
                w.settings.borrow().save();
                w.close_modal();
                w.open_tutorial(Some(level));
            } else {
                w.start_level(level);
            }
        });
        inner.add_overlay(&play);
        let back = ui::icon_button(&self.assets, "ui/levels-view-button.png", None, "Back");
        back.set_halign(gtk::Align::Start);
        back.set_valign(gtk::Align::End);
        back.add_css_class("mvm-margins");
        let weak = Rc::downgrade(self);
        back.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.close_modal();
            }
        });
        inner.add_overlay(&back);
        self.push_modal(outer.upcast_ref());
    }

    fn open_results(self: &Rc<Self>, won: bool, level: usize, earned: i32, best: bool) {
        let outer = gtk::Overlay::new();
        outer.set_widget_name("results");
        outer.add_css_class("mvm-page");
        let fill = gtk::Box::new(gtk::Orientation::Vertical, 0);
        fill.set_hexpand(true);
        fill.set_vexpand(true);
        outer.set_child(Some(&fill));
        let m = self.metrics.get();
        let title = ui::label(&format!("LEVEL {}", level + 1), "mvm-title");
        title.set_valign(gtk::Align::Start);
        title.set_margin_top(m.margins as i32);
        outer.add_overlay(&title);
        let reward = self.pack.levels[level].reward_points.max(1);
        let column = gtk::Box::new(gtk::Orientation::Vertical, m.margins as i32);
        column.set_valign(gtk::Align::Center);
        column.set_halign(gtk::Align::Center);
        let image = if won {
            format!("ui/three-stars-{}.png", (3 * earned / reward).clamp(0, 3))
        } else {
            "ui/star-fail.png".to_string()
        };
        column.append(&self.stars_picture(&image));
        let text = if !won {
            "Failed".to_string()
        } else if best {
            format!("New Best Score: {earned}/{reward}")
        } else {
            format!("Score: {earned}/{reward}")
        };
        let result = ui::label(&text, "mvm-huge");
        result.set_wrap(true);
        result.set_justify(gtk::Justification::Center);
        column.append(&result);
        column.set_margin_bottom(m.button as i32);
        outer.add_overlay(&column);
        let retry = ui::push_button("Retry", "blue");
        retry.set_halign(gtk::Align::Start);
        retry.set_valign(gtk::Align::End);
        retry.add_css_class("mvm-margins");
        let weak = Rc::downgrade(self);
        retry.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.start_level(level);
            }
        });
        outer.add_overlay(&retry);
        let okay = ui::push_button("Okay", "green");
        okay.set_halign(gtk::Align::End);
        okay.set_valign(gtk::Align::End);
        okay.add_css_class("mvm-margins");
        let weak = Rc::downgrade(self);
        okay.connect_clicked(move |_| {
            let Some(w) = weak.upgrade() else { return };
            let d = w.difficulty().index();
            let complete =
                w.progress.borrow().difficulties[d].total_points >= w.pack.total_points();
            if won && complete {
                w.open_finish();
            } else {
                w.quit_game(Page::Levels);
            }
        });
        outer.add_overlay(&okay);
        self.push_modal(outer.upcast_ref());
    }

    fn open_finish(self: &Rc<Self>) {
        let outer = gtk::Overlay::new();
        outer.set_widget_name("results");
        outer.add_css_class("mvm-page");
        let d = self.difficulty().index();
        let tex = self
            .assets
            .texture(&format!("finish-{}.png", DIFFICULTY_NAMES[d]));
        let pic = Canvas::new(move |_, s, w, h| {
            ui::focus(s, &tex, w, h, (680.0, 230.0, 690.0, 560.0));
        });
        pic.set_hexpand(true);
        pic.set_vexpand(true);
        outer.set_child(Some(&pic));
        let okay = ui::push_button("Okay", "green");
        okay.set_halign(gtk::Align::End);
        okay.set_valign(gtk::Align::End);
        okay.add_css_class("mvm-margins");
        let weak = Rc::downgrade(self);
        okay.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.quit_game(Page::Levels);
            }
        });
        outer.add_overlay(&okay);
        self.push_modal(outer.upcast_ref());
    }

    fn open_tutorial(self: &Rc<Self>, then: Option<usize>) {
        let outer = gtk::Overlay::new();
        outer.set_widget_name("tutorial");
        outer.add_css_class("mvm-page");
        let page = Rc::new(Cell::new(1u32));
        let weak = Rc::downgrade(self);
        let p = page.clone();
        let pic = Canvas::new(move |_, s, w, h| {
            let Some(win) = weak.upgrade() else { return };
            let tex = win
                .assets
                .texture(&format!("tutorial/tutorial-{}.png", p.get()));
            s.append_color(&rgba(0xf1f1ec, 1.0), &rect(0.0, 0.0, w, h));
            ui::focus(s, &tex, w, h, (724.0, 240.0, 600.0, 520.0));
        });
        pic.set_hexpand(true);
        pic.set_vexpand(true);
        pic.set_cursor_from_name(Some("pointer"));
        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(self);
        let pc = pic.clone();
        click.connect_released(move |_, _, _, _| {
            let Some(w) = weak.upgrade() else { return };
            if page.get() < 6 {
                page.set(page.get() + 1);
                pc.queue_draw();
            } else {
                w.close_modal();
                if let Some(level) = then {
                    w.start_level(level);
                }
            }
        });
        pic.add_controller(click);
        outer.set_child(Some(&pic));
        self.push_modal(outer.upcast_ref());
    }

    fn open_tower_info(self: &Rc<Self>, tower: usize, selected: usize) {
        let was_running = {
            let mut game = self.game.borrow_mut();
            match game.as_mut() {
                Some(g) if g.status == Status::Running => {
                    g.pause();
                    true
                }
                _ => false,
            }
        };
        let tpl = self.pack.towers[tower].clone();
        let (outer, inner) = self.modal("tower", None, true);
        if was_running {
            let weak = Rc::downgrade(self);
            outer.connect_unrealize(move |_| {
                if let Some(w) = weak.upgrade()
                    && let Some(g) = w.game.borrow_mut().as_mut()
                {
                    g.resume();
                    w.clock.set(None);
                }
            });
        }
        let m = self.metrics.get();
        let selected = Rc::new(Cell::new(selected.min(tpl.configs.len() - 1)));
        let (ow, oh) = (self.overlay.width() as f32, self.overlay.height() as f32);
        let portrait = ow < oh;
        let inner_w = ow * if portrait { 0.88 } else { 0.72 } - 2.0 * m.margins;
        let n = tpl.configs.len() as f32;
        let tile_size = (m.button * 2.0)
            .min((inner_w - (n - 1.0) * m.button / 2.0) / n)
            .floor() as i32;
        let column = gtk::Box::new(gtk::Orientation::Vertical, m.margins as i32);
        column.set_margin_top(m.margins as i32);
        column.set_margin_start(m.margins as i32);
        column.set_margin_end(m.margins as i32);
        column.set_valign(gtk::Align::Start);
        let name = ui::label(&tpl.name, "mvm-title");
        column.append(&name);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, (m.button / 2.0) as i32);
        row.set_halign(gtk::Align::Center);
        let stats = gtk::Grid::new();
        stats.set_column_spacing((m.margins * 4.0) as u32);
        stats.set_row_spacing(2);
        stats.set_column_homogeneous(true);
        let values: Vec<gtk::Label> = (0..6)
            .map(|i| {
                let l = ui::label("", "mvm-text");
                l.set_xalign(1.0);
                l.set_hexpand(true);
                let key = ui::label(
                    [
                        "Damage:",
                        "Slowdown:",
                        "Radius:",
                        "Shot duration:",
                        "Shot recovery:",
                        "Cost:",
                    ][i],
                    "mvm-text",
                );
                key.set_xalign(0.0);
                let cell = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                cell.append(&key);
                cell.append(&l);
                if portrait {
                    stats.attach(&cell, 0, i as i32, 1, 1);
                } else {
                    stats.attach(&cell, (i / 3) as i32, (i % 3) as i32, 1, 1);
                }
                l
            })
            .collect();
        let unlock = ui::push_button("", "green");
        let points = self.progress.borrow().difficulties[self.difficulty().index()].points;
        let locked_now = self.locked();
        let tiles: Rc<RefCell<Vec<Canvas>>> = Rc::default();
        let refresh = {
            let tpl = tpl.clone();
            let values = values.clone();
            let unlock = unlock.clone();
            let selected = selected.clone();
            let tiles = tiles.clone();
            let locked_now = locked_now.clone();
            move || {
                let c = &tpl.configs[selected.get()];
                values[0].set_label(&c.damage.to_string());
                values[1].set_label(&c.slowdown.to_string());
                values[2].set_label(&c.radius.to_string());
                values[3].set_label(&format!("{} ms", c.shot_duration_ms));
                values[4].set_label(&format!("{} ms", c.shot_recovery_ms));
                values[5].set_label(&format!("{} $", c.cost));
                let locked = locked_now[tower][selected.get()];
                unlock.set_opacity(if locked { 1.0 } else { 0.0 });
                unlock.set_can_target(locked);
                let enough = points >= c.unlock_points;
                unlock.set_sensitive(enough);
                unlock.set_css_classes(&["mvm-push", if enough { "green" } else { "grey" }]);
                unlock.set_label(&if enough {
                    format!("Unlock tower ({} ⚝)", c.unlock_points)
                } else {
                    format!("Get {} more ⚝ to unlock!", c.unlock_points - points)
                });
                for t in tiles.borrow().iter() {
                    t.queue_draw();
                }
            }
        };
        let refresh = Rc::new(refresh);
        for (i, c) in tpl.configs.iter().enumerate() {
            let tex = self.assets.texture(&format!("towers/{}", c.image));
            let base = c.base_size;
            let sel = selected.clone();
            let lock = self.assets.texture("ui/lock.png");
            let locked = locked_now[tower][i];
            let tile = Canvas::new(move |_, s, w, h| {
                s.push_opacity(if sel.get() == i { 1.0 } else { 0.6 });
                canvas::frame(s, &tex, base, 0, 0, &rect(0.0, 0.0, w, h));
                if locked {
                    canvas::texture(s, &lock, &rect(w / 2.0, h / 2.0, w / 2.0, h / 2.0));
                }
                s.pop();
            });
            tile.set_size_request(tile_size, tile_size);
            tile.set_cursor_from_name(Some("pointer"));
            let click = gtk::GestureClick::new();
            let sel = selected.clone();
            let r = refresh.clone();
            click.connect_released(move |_, _, _, _| {
                sel.set(i);
                r();
            });
            tile.add_controller(click);
            row.append(&tile);
            tiles.borrow_mut().push(tile);
        }
        column.append(&row);
        column.append(&stats);
        inner.add_overlay(&column);
        let bottom = gtk::Box::new(
            if portrait {
                gtk::Orientation::Vertical
            } else {
                gtk::Orientation::Horizontal
            },
            m.margins as i32,
        );
        bottom.set_valign(gtk::Align::End);
        bottom.add_css_class("mvm-margins");
        let weak = Rc::downgrade(self);
        let sel = selected.clone();
        let id = tpl.id;
        let cost = tpl
            .configs
            .iter()
            .map(|c| c.unlock_points)
            .collect::<Vec<_>>();
        unlock.connect_clicked(move |_| {
            let Some(w) = weak.upgrade() else { return };
            let level = sel.get();
            {
                let mut progress = w.progress.borrow_mut();
                let p = &mut progress.difficulties[w.difficulty().index()];
                if p.points >= cost[level] {
                    p.points -= cost[level];
                    p.unlock_tower(id, level);
                }
                progress.save();
            }
            let locked = w.locked();
            if let Some(g) = w.game.borrow_mut().as_mut() {
                g.locked = locked;
            }
            w.shown.set((-1, -1, -1, -1, usize::MAX));
            w.refresh_panel();
            w.close_modal();
        });
        bottom.append(&unlock);
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        bottom.append(&spacer);
        let close = ui::push_button("Close", "blue");
        let weak = Rc::downgrade(self);
        close.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.close_modal();
            }
        });
        bottom.append(&close);
        inner.add_overlay(&bottom);
        refresh();
        self.push_modal(outer.upcast_ref());
    }

    fn open_score(self: &Rc<Self>) {
        let (outer, inner) = self.modal("score", None, true);
        let d = self.difficulty().index();
        let m = self.metrics.get();
        let top = gtk::Box::new(gtk::Orientation::Vertical, 0);
        top.set_valign(gtk::Align::Start);
        top.set_margin_top(m.margins as i32);
        top.append(&ui::label(&self.pack.name, "mvm-title"));
        let dl = ui::label(DIFFICULTY_NAMES[d], "mvm-subtitle");
        dl.add_css_class(DIFFICULTY_NAMES[d]);
        top.append(&dl);
        inner.add_overlay(&top);
        let (levels, total) = {
            let p = &self.progress.borrow().difficulties[d];
            (
                p.highest_unlocked.min(self.pack.levels.len()),
                p.total_points,
            )
        };
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.set_valign(gtk::Align::Center);
        let l1 = ui::label(
            &format!("Levels: {levels}/{}", self.pack.levels.len()),
            "mvm-huge",
        );
        l1.add_css_class("blue-text");
        let l2 = ui::label(
            &format!("Stars: {total}/{}", self.pack.total_points()),
            "mvm-huge",
        );
        l2.add_css_class("blue-text");
        column.append(&l1);
        column.append(&l2);
        inner.add_overlay(&column);
        let reset = ui::push_button("Reset", "red");
        let weak = Rc::downgrade(self);
        reset.connect_clicked(move |_| {
            let Some(w) = weak.upgrade() else { return };
            let d = w.difficulty().index();
            w.progress.borrow_mut().difficulties[d] = Default::default();
            w.progress.borrow().save();
            w.close_modal();
            w.refresh_levels();
        });
        let okay = ui::push_button("Okay", "green");
        let weak = Rc::downgrade(self);
        okay.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.close_modal();
            }
        });
        let bottom = gtk::Box::new(
            gtk::Orientation::Horizontal,
            self.metrics.get().margins as i32,
        );
        bottom.set_valign(gtk::Align::End);
        bottom.add_css_class("mvm-margins");
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        bottom.append(&reset);
        bottom.append(&spacer);
        bottom.append(&okay);
        inner.add_overlay(&bottom);
        self.push_modal(outer.upcast_ref());
    }

    fn open_settings(self: &Rc<Self>) {
        let (outer, inner) = self.modal("settings", None, true);
        let m = self.metrics.get();
        let column = gtk::Box::new(gtk::Orientation::Vertical, m.margins as i32);
        column.add_css_class("mvm-margins");
        column.append(&ui::label("Settings", "mvm-title"));
        let grid = gtk::Grid::new();
        grid.set_column_spacing(m.margins as u32);
        grid.set_row_spacing((m.margins / 2.0) as u32);
        grid.set_halign(gtk::Align::Center);
        let s = self.settings.borrow().clone();
        let key = |text: &str| {
            let l = ui::label(text, "mvm-text");
            l.set_xalign(0.0);
            l
        };
        let sound = gtk::CheckButton::new();
        sound.set_active(s.sound);
        let music = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        music.set_value(s.music_volume as f64);
        music.set_hexpand(true);
        music.set_size_request(
            (m.height * 0.6).min(self.overlay.width() as f32 * 0.4) as i32,
            -1,
        );
        let effects = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
        effects.set_value(s.effects_volume as f64);
        let left = gtk::CheckButton::new();
        left.set_active(s.controls_left);
        let rows: [(&str, gtk::Widget); 4] = [
            ("sound enabled", sound.clone().upcast()),
            ("soundtrack volume", music.clone().upcast()),
            ("effects volume", effects.clone().upcast()),
            ("controls on the left", left.clone().upcast()),
        ];
        let narrow = self.overlay.width() < self.overlay.height();
        for (i, (text, control)) in rows.into_iter().enumerate() {
            let i = i as i32;
            if narrow {
                let l = key(&format!("{text}:"));
                l.set_xalign(0.5);
                if i > 0 {
                    l.set_margin_top(m.margins as i32);
                }
                control.set_halign(gtk::Align::Center);
                grid.attach(&l, 0, 2 * i, 1, 1);
                grid.attach(&control, 0, 2 * i + 1, 1, 1);
            } else {
                grid.attach(&key(text), 0, i, 1, 1);
                grid.attach(&control, 1, i, 1, 1);
            }
        }
        if narrow {
            let width = (self.overlay.width() as f32 * 0.6) as i32;
            music.set_size_request(width, -1);
            effects.set_size_request(width, -1);
        }
        column.append(&grid);
        inner.add_overlay(&column);

        let weak = Rc::downgrade(self);
        sound.connect_toggled(move |b| {
            if let Some(w) = weak.upgrade() {
                w.settings.borrow_mut().sound = b.is_active();
                w.settings.borrow().save();
                w.apply_audio();
            }
        });
        let weak = Rc::downgrade(self);
        music.connect_value_changed(move |sc| {
            if let Some(w) = weak.upgrade() {
                w.settings.borrow_mut().music_volume = sc.value() as u32;
                w.settings.borrow().save();
                w.apply_audio();
            }
        });
        let weak = Rc::downgrade(self);
        effects.connect_value_changed(move |sc| {
            if let Some(w) = weak.upgrade() {
                w.settings.borrow_mut().effects_volume = sc.value() as u32;
                w.settings.borrow().save();
                w.apply_audio();
            }
        });
        let weak = Rc::downgrade(self);
        left.connect_toggled(move |b| {
            if let Some(w) = weak.upgrade() {
                w.settings.borrow_mut().controls_left = b.is_active();
                w.settings.borrow().save();
                w.place_panel();
            }
        });
        let close = ui::push_button("Close", "grey");
        close.set_halign(gtk::Align::End);
        close.set_valign(gtk::Align::End);
        close.add_css_class("mvm-margins");
        let weak = Rc::downgrade(self);
        close.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.close_modal();
            }
        });
        inner.add_overlay(&close);
        self.push_modal(outer.upcast_ref());
    }

    fn open_info(self: &Rc<Self>) {
        let (outer, inner) = self.modal("info", None, true);
        let h = self.metrics.get().height;
        let portrait = self.overlay.width() < self.overlay.height();
        let grid = gtk::Grid::new();
        grid.set_row_spacing((h / 30.0) as u32);
        grid.set_column_spacing((h / 10.0) as u32);
        grid.set_halign(gtk::Align::Center);
        grid.set_valign(gtk::Align::Center);
        for (i, (icon, text, which)) in [
            ("ui/tower-info.png", "How to play", 0),
            ("ui/credits.png", "Credits", 1),
            ("ui/donate.png", "Donate", 3),
            ("ui/license.png", "License", 2),
        ]
        .into_iter()
        .enumerate()
        {
            let b = self.list_item(icon, text);
            let weak = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                let Some(w) = weak.upgrade() else { return };
                match which {
                    0 => w.open_tutorial(None),
                    1 => w.open_text("Credits", &w.credits()),
                    3 => gtk::UriLauncher::new("https://dunevent.net/donate").launch(
                        Some(&w.window),
                        gio::Cancellable::NONE,
                        |_| {},
                    ),
                    _ => w.open_text("License", LICENSE),
                }
            });
            let (col, row) = if portrait { (0, i) } else { (i % 2, i / 2) };
            grid.attach(&b, col as i32, row as i32, 1, 1);
        }
        inner.add_overlay(&grid);
        let close = ui::push_button("Close", "grey");
        close.set_halign(gtk::Align::End);
        close.set_valign(gtk::Align::End);
        close.add_css_class("mvm-margins");
        let weak = Rc::downgrade(self);
        close.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.close_modal();
            }
        });
        inner.add_overlay(&close);
        self.push_modal(outer.upcast_ref());
    }

    fn credits(&self) -> String {
        let copyright = self.pack.copyright.replace("<br>", "\n");
        format!(
            "<b>Game development</b>\n<b>Development:</b> Michael Zanetti\n<b>Design/Artwork:</b> Michał Prędotka\n\n<b>GTK version</b>\n© 2026 Machines vs Machines contributors\n\n<b>Level packs</b>\n<b>{}</b>\n{}",
            glib::markup_escape_text(&self.pack.name),
            glib::markup_escape_text(&copyright)
        )
    }

    fn open_text(self: &Rc<Self>, title: &str, markup: &str) {
        let (outer, inner) = self.modal("text", Some(title), true);
        let m = self.metrics.get();
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroll.set_margin_top((m.margins * 2.0 + m.font) as i32);
        scroll.set_margin_bottom((m.button + m.margins * 2.0) as i32);
        scroll.set_margin_start(m.margins as i32);
        scroll.set_margin_end(m.margins as i32);
        let l = gtk::Label::new(None);
        l.set_markup(markup);
        l.set_wrap(true);
        l.set_xalign(0.0);
        l.set_valign(gtk::Align::Start);
        l.add_css_class("mvm-text");
        scroll.set_child(Some(&l));
        inner.add_overlay(&scroll);
        let close = ui::push_button("Close", "grey");
        close.set_halign(gtk::Align::End);
        close.set_valign(gtk::Align::End);
        close.add_css_class("mvm-margins");
        let weak = Rc::downgrade(self);
        close.connect_clicked(move |_| {
            if let Some(w) = weak.upgrade() {
                w.close_modal();
            }
        });
        inner.add_overlay(&close);
        self.push_modal(outer.upcast_ref());
    }
}

const LICENSE: &str = "This program is free software: you can redistribute it and/or modify it under the terms of the GNU General Public License as published by the Free Software Foundation, version 3 of the License.\n\nThis program is distributed in the hope that it will be useful, but WITHOUT ANY WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the GNU General Public License for more details.\n\nYou should have received a copy of the GNU General Public License along with this program. If not, see https://www.gnu.org/licenses/.";
