//! Slow Start (Regigigas): Attack and Speed are halved while a five-turn counter runs. Needs the
//! Reg M-D export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::battle::log::Viewer;
use ninjask::dex::types::Stat;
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

fn battle(dex: &Arc<Dex>, ability: &str) -> Battle {
    let a = [
        mon("Regigigas", ability, &IDLE, "M"),
        mon("Pikachu", "static", &IDLE, "M"),
        mon("Slowbro", "oblivious", &IDLE, "M"),
        mon("Snorlax", "immunity", &IDLE, "M"),
    ]
    .join("]");
    let b = [
        mon("Clefable", "magicguard", &IDLE, "F"),
        mon("Pikachu", "static", &IDLE, "M"),
        mon("Slowbro", "oblivious", &IDLE, "M"),
        mon("Snorlax", "immunity", &IDLE, "M"),
    ]
    .join("]");
    let mut b = Battle::new(dex.clone(), [&a, &b], ["p1", "p2"], 3).unwrap();
    b.choose(0, "team 1234").unwrap();
    b.choose(1, "team 1234").unwrap();
    b
}

fn turn(b: &mut Battle) {
    b.choose(0, "move 1, move 1").unwrap();
    b.choose(1, "move 1, move 1").unwrap();
}

fn has(b: &Battle, line: &str) -> bool {
    b.log_lines(Viewer::Omniscient, 0).iter().any(|l| l == line)
}

#[test]
fn slow_start_halves_speed_for_five_turns() {
    let Some(dex) = dex() else { return };
    let mut slow = battle(&dex, "slowstart");
    let mut plain = battle(&dex, "");
    assert!(has(&slow, "|-start|p1a: Regigigas|ability: Slow Start"));
    let speed = |b: &Battle| b.get_stat((0, 0), Stat::Spe, true, true);
    assert_eq!(speed(&slow), speed(&plain) / 2);
    for n in 1..=4 {
        turn(&mut slow);
        turn(&mut plain);
        assert!(
            !has(&slow, "|-end|p1a: Regigigas|Slow Start"),
            "still running after turn {n}"
        );
        assert_eq!(speed(&slow), speed(&plain) / 2, "after turn {n}");
    }
    turn(&mut slow);
    assert!(has(&slow, "|-end|p1a: Regigigas|Slow Start"));
    assert_eq!(speed(&slow), speed(&plain));
}
