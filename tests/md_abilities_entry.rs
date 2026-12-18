//! The Regulation M-D abilities that act when their holder switches in: Special Order, Download and
//! Costar. Needs the Reg M-D export (`common`); skipped without it.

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

fn team(lead: [String; 2]) -> String {
    let mut all = lead.to_vec();
    all.push(mon("Slowbro", "oblivious", &IDLE, "M"));
    all.push(mon("Snorlax", "immunity", &IDLE, "M"));
    all.join("]")
}

/// The log of the start of a battle between these two teams.
fn start(dex: &Arc<Dex>, a: &str, b: &str) -> Vec<String> {
    let mut battle = Battle::new(dex.clone(), [a, b], ["p1", "p2"], 5).unwrap();
    battle.choose(0, "team 1234").unwrap();
    battle.choose(1, "team 1234").unwrap();
    battle.log_lines(Viewer::Omniscient, 0)
}

fn at(log: &[String], line: &str) -> Option<usize> {
    log.iter().position(|l| l == line)
}

fn idle_pair(a: (&str, &str), b: (&str, &str)) -> String {
    team([mon(a.0, a.1, &IDLE, "M"), mon(b.0, b.1, &IDLE, "M")])
}

#[test]
fn special_order_raises_special_attack_on_switching_in() {
    let Some(dex) = dex() else { return };
    let a = idle_pair(("Garchomp", "specialorder"), ("Pikachu", "static"));
    let b = idle_pair(("Clefable", "magicguard"), ("Pikachu", "static"));
    let log = start(&dex, &a, &b);
    assert!(at(&log, "|-boost|p1a: Garchomp|spa|1").is_some(), "{log:?}");
    let announced = at(&log, "|-ability|p1a: Garchomp|Special Order|boost");
    assert!(announced.is_some(), "{log:?}");
    assert!(log.iter().all(|l| !l.starts_with("|-boost|p1b")), "{log:?}");
}

#[test]
fn download_raises_attack_or_special_attack_by_the_foes_defenses() {
    let Some(dex) = dex() else { return };
    // Foes with the lower Defense (Clefable, Pikachu): Attack.
    let a = idle_pair(("Porygon-Z", "download"), ("Slowbro", "oblivious"));
    let soft = idle_pair(("Clefable", "magicguard"), ("Pikachu", "static"));
    let log = start(&dex, &a, &soft);
    assert!(
        at(&log, "|-boost|p1a: Porygon-Z|atk|1").is_some(),
        "{log:?}"
    );
    assert!(at(&log, "|-ability|p1a: Porygon-Z|Download|boost").is_some());
    // Foes with the higher Defense (two Garchomp): Special Attack.
    let hard = idle_pair(("Garchomp", "roughskin"), ("Garchomp", "roughskin"));
    let log = start(&dex, &a, &hard);
    assert!(
        at(&log, "|-boost|p1a: Porygon-Z|spa|1").is_some(),
        "{log:?}"
    );
}

#[test]
fn costar_copies_the_allys_stat_stages_after_it_has_switched_in() {
    let Some(dex) = dex() else { return };
    let a = idle_pair(("Flamigo", "costar"), ("Garchomp", "specialorder"));
    let b = idle_pair(("Clefable", "magicguard"), ("Pikachu", "static"));
    let log = start(&dex, &a, &b);
    let boost = at(&log, "|-boost|p1b: Garchomp|spa|1").expect("the ally's boost");
    let copy = at(
        &log,
        "|-copyboost|p1a: Flamigo|p1b: Garchomp|[from] ability: Costar",
    )
    .expect("the copy");
    assert!(boost < copy, "Costar goes last: {log:?}");
}

#[test]
fn costar_copies_a_plain_ally_too() {
    let Some(dex) = dex() else { return };
    let a = idle_pair(("Flamigo", "costar"), ("Pikachu", "static"));
    let b = idle_pair(("Clefable", "magicguard"), ("Pikachu", "static"));
    let log = start(&dex, &a, &b);
    let line = "|-copyboost|p1a: Flamigo|p1b: Pikachu|[from] ability: Costar";
    assert!(at(&log, line).is_some(), "{log:?}");
}
