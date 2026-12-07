use gtk::glib;
use gtk::graphene;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use std::cell::RefCell;

type DrawFn = Box<dyn Fn(&Canvas, &gtk::Snapshot, f32, f32)>;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Canvas {
        pub draw: RefCell<Option<DrawFn>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Canvas {
        const NAME: &'static str = "MvmCanvas";
        type Type = super::Canvas;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Canvas {}

    impl WidgetImpl for Canvas {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let (w, h) = (obj.width() as f32, obj.height() as f32);
            if let Some(f) = self.draw.borrow().as_ref() {
                f(&obj, snapshot, w, h);
            }
        }
    }
}

glib::wrapper! {
    pub struct Canvas(ObjectSubclass<imp::Canvas>) @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Canvas {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Canvas {
    pub fn new(draw: impl Fn(&Canvas, &gtk::Snapshot, f32, f32) + 'static) -> Canvas {
        let c = Canvas::default();
        c.imp().draw.replace(Some(Box::new(draw)));
        c
    }

    pub fn imp_set_draw(&self, draw: impl Fn(&Canvas, &gtk::Snapshot, f32, f32) + 'static) {
        self.imp().draw.replace(Some(Box::new(draw)));
        self.queue_draw();
    }
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> graphene::Rect {
    graphene::Rect::new(x, y, w, h)
}

pub fn rgba(hex: u32, alpha: f32) -> gtk::gdk::RGBA {
    gtk::gdk::RGBA::new(
        ((hex >> 16) & 255) as f32 / 255.0,
        ((hex >> 8) & 255) as f32 / 255.0,
        (hex & 255) as f32 / 255.0,
        alpha,
    )
}

pub fn frame(
    s: &gtk::Snapshot,
    tex: &gtk::gdk::Texture,
    base: u32,
    col: u32,
    row: u32,
    dest: &graphene::Rect,
) {
    let base = base as f32;
    let cols = (tex.width() as f32 / base).floor().max(1.0) as u32;
    let rows = (tex.height() as f32 / base).floor().max(1.0) as u32;
    let (col, row) = (col % cols, row.min(rows - 1));
    let k = dest.width() / base;
    s.push_clip(dest);
    s.append_texture(
        tex,
        &rect(
            dest.x() - col as f32 * base * k,
            dest.y() - row as f32 * base * k,
            tex.width() as f32 * k,
            tex.height() as f32 * k,
        ),
    );
    s.pop();
}

pub fn texture(s: &gtk::Snapshot, tex: &gtk::gdk::Texture, dest: &graphene::Rect) {
    s.append_texture(tex, dest);
}

pub fn layout(
    widget: &impl IsA<gtk::Widget>,
    text: &str,
    px: f32,
    bold: bool,
) -> gtk::pango::Layout {
    let l = widget.create_pango_layout(Some(text));
    let mut fd = gtk::pango::FontDescription::new();
    fd.set_absolute_size(px as f64 * gtk::pango::SCALE as f64);
    if bold {
        fd.set_weight(gtk::pango::Weight::Bold);
    }
    l.set_font_description(Some(&fd));
    l
}

pub fn text_size(l: &gtk::pango::Layout) -> (f32, f32) {
    let (_, r) = l.pixel_extents();
    (r.width() as f32, r.height() as f32)
}

pub fn rounded(s: &gtk::Snapshot, r: &graphene::Rect, radius: f32, color: &gtk::gdk::RGBA) {
    let rr = gtk::gsk::RoundedRect::from_rect(*r, radius);
    s.push_rounded_clip(&rr);
    s.append_color(color, r);
    s.pop();
}

pub fn price_tag(
    widget: &impl IsA<gtk::Widget>,
    s: &gtk::Snapshot,
    right: f32,
    bottom: f32,
    h: f32,
    max_w: f32,
    text: &str,
) {
    let l = layout(widget, text, h * 0.62, true);
    let (tw, th) = text_size(&l);
    let w = (tw + h * 0.6).max(h).min(max_w);
    let r = rect(right - w, bottom - h, w, h);
    rounded(s, &r, h / 2.0, &rgba(0x000000, 0.53));
    s.save();
    s.translate(&graphene::Point::new(
        r.x() + (w - tw) / 2.0,
        r.y() + (h - th) / 2.0,
    ));
    s.append_layout(&l, &rgba(0xffffff, 1.0));
    s.restore();
}
