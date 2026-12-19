//! The Regulation M-D abilities that scale a stat or a move's power: Dragon's Maw, Transistor and
//! (Champions) Toxic Boost. Damage is compared with the same Pokémon without the ability, from the
//! same seed, so only the multiplier differs. Needs the Reg M-D export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::dex::types::Status;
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

/// The damage p1a's first move does to p2a (a Snorlax, whose HP the hit does not exhaust) in one
/// turn, with p1a as given.
fn damage(dex: &Arc<Dex>, species: &str, ability: &str, mv: &str, poisoned: bool) -> u32 {
    let a = [
        mon(species, ability, &[mv, "Protect"], "M"),
        mon("Pikachu", "static", &IDLE, "M"),
        mon("Slowbro", "oblivious", &IDLE, "M"),
        mon("Snorlax", "immunity", &IDLE, "M"),
    ]
    .join("]");
    let b = [
        mon("Snorlax", "immunity", &IDLE, "M"),
        mon("Pikachu", "static", &IDLE, "M"),
        mon("Clefable", "magicguard", &IDLE, "F"),
        mon("Slowbro", "oblivious", &IDLE, "M"),
    ]
    .join("]");
    let mut battle = Battle::new(dex.clone(), [&a, &b], ["p1", "p2"], 11).unwrap();
    battle.choose(0, "team 1234").unwrap();
    battle.choose(1, "team 1234").unwrap();
    if poisoned {
        battle.sides[0].mons[0].status = Status::Psn;
    }
    let target = &battle.sides[1].mons[0];
    let before = target.hp as u32;
    // A spread move has no target to choose.
    let first = if mv == "HyperVoice" {
        "move 1"
    } else {
        "move 1 1"
    };
    battle.choose(0, &format!("{first}, move 1")).unwrap();
    battle.choose(1, "move 1, move 1").unwrap();
    before - battle.sides[1].mons[0].hp as u32
}

/// `with` is `num / den` times `without`, within 5% (the multiplier is applied to a stat or to the
/// base power and the damage is rounded down after it).
fn assert_ratio(with: u32, without: u32, num: u32, den: u32) {
    assert!(without > 0, "the baseline does damage");
    let a = with as u64 * den as u64;
    let b = without as u64 * num as u64;
    assert!(a.abs_diff(b) * 20 <= b, "{with} vs {without} x {num}/{den}");
}

#[test]
fn dragons_maw_boosts_dragon_moves_by_half() {
    let Some(dex) = dex() else { return };
    let with = damage(&dex, "Regidrago", "dragonsmaw", "DragonClaw", false);
    let without = damage(&dex, "Regidrago", "", "DragonClaw", false);
    assert_ratio(with, without, 3, 2);
    // Not a Dragon move: no change.
    let with = damage(&dex, "Regidrago", "dragonsmaw", "BodySlam", false);
    let without = damage(&dex, "Regidrago", "", "BodySlam", false);
    assert_eq!(with, without);
}

#[test]
fn transistor_boosts_electric_moves_by_a_third_of_a_half() {
    let Some(dex) = dex() else { return };
    let with = damage(&dex, "Regieleki", "transistor", "Thunderbolt", false);
    let without = damage(&dex, "Regieleki", "", "Thunderbolt", false);
    assert_ratio(with, without, 5325, 4096);
    let with = damage(&dex, "Regieleki", "transistor", "BodySlam", false);
    let without = damage(&dex, "Regieleki", "", "BodySlam", false);
    assert_eq!(with, without);
}

#[test]
fn toxic_boost_doubles_physical_moves_while_poisoned() {
    let Some(dex) = dex() else { return };
    let with = damage(&dex, "Zangoose", "toxicboost", "BodySlam", true);
    let without = damage(&dex, "Zangoose", "", "BodySlam", true);
    assert_ratio(with, without, 2, 1);
    // Not poisoned, or a special move: no change.
    let with = damage(&dex, "Zangoose", "toxicboost", "BodySlam", false);
    let without = damage(&dex, "Zangoose", "", "BodySlam", false);
    assert_eq!(with, without);
    let with = damage(&dex, "Zangoose", "toxicboost", "HyperVoice", true);
    let without = damage(&dex, "Zangoose", "", "HyperVoice", true);
    assert_eq!(with, without);
}
