use gtk::gdk;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub struct Assets {
    pub dir: PathBuf,
    textures: RefCell<HashMap<String, gdk::Texture>>,
}

fn locate() -> PathBuf {
    if let Some(d) = std::env::var_os("MVM_DATA_DIR") {
        return PathBuf::from(d);
    }
    let installed = Path::new("/app/share/machines-vs-machines");
    if installed.exists() {
        return installed.to_path_buf();
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).join("data/game")
}

impl Assets {
    pub fn new() -> Assets {
        Assets {
            dir: locate(),
            textures: RefCell::default(),
        }
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }

    pub fn texture(&self, rel: &str) -> gdk::Texture {
        if let Some(t) = self.textures.borrow().get(rel) {
            return t.clone();
        }
        let t = gdk::Texture::from_filename(self.path(rel)).unwrap_or_else(|_| {
            let bytes = gtk::glib::Bytes::from_static(&[0, 0, 0, 0]);
            gdk::MemoryTexture::new(1, 1, gdk::MemoryFormat::R8g8b8a8, &bytes, 4).into()
        });
        self.textures
            .borrow_mut()
            .insert(rel.to_string(), t.clone());
        t
    }
}
