//! Color Change (Kecleon): a damaging move's type, when the holder lacks it, becomes its type. Needs
//! the Reg M-D export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::battle::log::Viewer;
use ninjask::{Battle, Dex};

fn dex() -> Option<Arc<Dex>> {
    let Some(json) = common::format_export("gen9championsvgc2026regmd") else {
        assert!(
            std::env::var_os("NINJASK_REQUIRE_EXPORT").is_none(),
            "NINJASK_REQUIRE_EXPORT is set but there is no format export"
        );
        return None;
    };
    Some(Arc::new(
        Dex::from_json(&json).expect("the format export loads"),
    ))
}

fn mon(species: &str, ability: &str, moves: &[&str], gender: &str) -> String {
    format!(
        "{species}|||{ability}|{}|Hardy||{gender}|||50|",
        moves.join(",")
    )
}

const IDLE: [&str; 4] = ["Teatime", "BodySlam", "Protect", "Detect"];

/// One turn in which p2a's `mv` hits Kecleon (p1a); the log of the battle so far.
fn hit_by(dex: &Arc<Dex>, mv: &str) -> Vec<String> {
    let a = [
        mon("Kecleon", "colorchange", &IDLE, "M"),
        mon("Pikachu", "static", &IDLE, "M"),
        mon("Slowbro", "oblivious", &IDLE, "M"),
        mon("Snorlax", "immunity", &IDLE, "M"),
    ]
    .join("]");
    let b = [
        mon("Clefable", "magicguard", &[mv, "Protect"], "F"),
        mon("Pikachu", "static", &IDLE, "M"),
        mon("Slowbro", "oblivious", &IDLE, "M"),
        mon("Snorlax", "immunity", &IDLE, "M"),
    ]
    .join("]");
    let mut battle = Battle::new(dex.clone(), [&a, &b], ["p1", "p2"], 9).unwrap();
    battle.choose(0, "team 1234").unwrap();
    battle.choose(1, "team 1234").unwrap();
    battle.choose(0, "move 1, move 1").unwrap();
    battle.choose(1, "move 1 1, move 1").unwrap();
    battle.log_lines(Viewer::Omniscient, 0)
}

#[test]
fn a_hit_of_another_type_changes_the_holders_type() {
    let Some(dex) = dex() else { return };
    let log = hit_by(&dex, "Moonblast");
    let line = "|-start|p1a: Kecleon|typechange|Fairy|[from] ability: Color Change";
    assert!(log.iter().any(|l| l == line), "{log:?}");
}

#[test]
fn a_hit_of_the_holders_own_type_changes_nothing() {
    let Some(dex) = dex() else { return };
    let log = hit_by(&dex, "BodySlam");
    assert!(log.iter().all(|l| !l.contains("typechange")), "{log:?}");
}
