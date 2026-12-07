mod assets;
mod audio;
mod board;
mod canvas;
mod storage;
mod ui;
mod window;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::cell::RefCell;
use std::rc::Rc;

pub const APP_ID: &str = "net.dunevent.MachinesVsMachines";

fn main() -> glib::ExitCode {
    gio::resources_register_include!("mvm.gresource").expect("failed to register resources");
    glib::set_application_name("Machines vs Machines");
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .resource_base_path("/net/dunevent/MachinesVsMachines")
        .build();
    let main_window: Rc<RefCell<Option<Rc<window::Window>>>> = Rc::default();
    let holder = main_window.clone();
    app.connect_startup(|_| {
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceLight);
        let css = gtk::CssProvider::new();
        css.load_from_resource("/net/dunevent/MachinesVsMachines/style.css");
        gtk::style_context_add_provider_for_display(
            &gdk::Display::default().unwrap(),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });
    app.connect_activate(move |app| {
        if let Some(w) = holder.borrow().as_ref() {
            w.window.present();
            return;
        }
        let w = window::Window::new(app);
        w.present();
        *holder.borrow_mut() = Some(w);
    });
    let quit = gio::SimpleAction::new("quit", None);
    let weak_app = app.downgrade();
    quit.connect_activate(move |_, _| {
        if let Some(app) = weak_app.upgrade() {
            for w in app.windows() {
                w.close();
            }
        }
    });
    app.add_action(&quit);
    for (action, accels) in [
        ("app.quit", &["<Control>q"][..]),
        ("win.fullscreen", &["F11"]),
        ("window.close", &["<Control>w"]),
    ] {
        app.set_accels_for_action(action, accels);
    }
    app.run()
}
