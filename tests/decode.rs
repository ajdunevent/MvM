use rodio::{Decoder, Source};
use std::fs::File;
use std::path::Path;

fn visit(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            visit(&p, found);
        } else if p.extension().is_some_and(|x| x == "wav" || x == "ogg") {
            found.push(p);
        }
    }
}

#[test]
fn sounds_decode() {
    let mut found = Vec::new();
    visit(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("data/game"),
        &mut found,
    );
    assert!(!found.is_empty());
    for p in found {
        let d = Decoder::try_from(File::open(&p).unwrap()).unwrap_or_else(|e| panic!("{p:?}: {e}"));
        let (c, r) = (d.channels(), d.sample_rate());
        let n = d.take(r.get() as usize * c.get() as usize / 10).count();
        assert!(n > 0, "{p:?}");
    }
}
