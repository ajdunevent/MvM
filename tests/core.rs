use machines_vs_machines::core::game::{Difficulty, Event, Game, Status};
use machines_vs_machines::core::pack::Pack;
use std::path::Path;
use std::rc::Rc;

fn pack() -> Rc<Pack> {
    Rc::new(Pack::load(Path::new("data/game")).unwrap())
}

fn unlocked(p: &Pack) -> Vec<Vec<bool>> {
    p.towers
        .iter()
        .map(|t| t.configs.iter().map(|_| false).collect())
        .collect()
}

#[test]
fn pack_loads() {
    let p = pack();
    assert_eq!(p.levels.len(), 30);
    assert_eq!(p.towers.len(), 9);
    assert!(p.enemies.len() >= 20);
    for l in &p.levels {
        assert_eq!((l.columns, l.rows), (10, 5));
        assert!(!l.waves.is_empty());
    }
}

#[test]
fn undefended_level_is_lost() {
    let p = pack();
    let mut g = Game::new(p.clone(), 0, Difficulty::Medium, unlocked(&p));
    for _ in 0..25 * 600 {
        g.tick();
        if g.status != Status::Running {
            break;
        }
    }
    assert_eq!(g.status, Status::Lost);
    assert_eq!(g.lives, 0);
}

#[test]
fn defended_level_is_won() {
    let p = pack();
    let mut g = Game::new(p.clone(), 0, Difficulty::Easy, unlocked(&p));
    let mut spots: Vec<usize> = (0..50).filter(|&f| g.tower_allowed(f)).collect();
    let near = |f: usize| {
        let (x, y) = g.field_xy(f);
        g.level
            .path
            .iter()
            .filter(|&&q| {
                let (a, b) = g.field_xy(q);
                (a - x).powi(2) + (b - y).powi(2) < 2.3
            })
            .count()
    };
    spots.sort_by_key(|&f| std::cmp::Reverse(near(f)));
    let mut kills = 0;
    for _ in 0..25 * 900 {
        for &f in &spots {
            if g.towers[f].is_none() {
                g.build(f, 0);
            }
        }
        g.tick();
        kills += g
            .events
            .drain(..)
            .filter(|e| matches!(e, Event::Explosion(..)))
            .count();
        if g.status != Status::Running {
            break;
        }
    }
    assert_eq!(g.status, Status::Won, "lives {} kills {kills}", g.lives);
    assert!(g.earned_points() > 0);
}
