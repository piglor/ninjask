//! The moves Regulation M-D brings back are simulated: each has a ported handler, or is generic.
//! Needs the Regulation M-D export (`data/derived/format/`, see `common`); skipped without it.
//! The behaviour itself is compared with Showdown by `scripts/check_reference.py` (CI job
//! `md-moves`); Order Up's boost branch needs Commander, whose teams are refused.

mod common;

use std::sync::Arc;

use ninjask::dex::support::{move_support, team_problems};
use ninjask::dex::types::Support;
use ninjask::{Battle, Dex};

/// Ported with a handler of their own.
const IMPLEMENTED: [&str; 8] = [
    "magmastorm",
    "thundercage",
    "crushgrip",
    "conversion",
    "conversion2",
    "doodle",
    "orderup",
    "dragonenergy",
];
/// Showdown attaches no code to them: data fields the engine models.
const GENERIC: [&str; 2] = ["lusterpurge", "mistball"];

const DONDOZO: &str = "Dondozo||sitrusberry|unaware|orderup,protect|Adamant||||||50|";
const TATSUGIRI: &str = "Tatsugiri||sitrusberry|commander|muddywater,protect|Timid||||||50|";

fn setup() -> Option<Arc<Dex>> {
    let json = common::format_export("gen9championsvgc2026regmd")?;
    Some(Arc::new(
        Dex::from_json(&json).expect("the format export loads"),
    ))
}

#[test]
fn the_new_moves_are_simulated() {
    let Some(dex) = setup() else { return };
    for id in IMPLEMENTED {
        let m = dex
            .move_id(id)
            .unwrap_or_else(|| panic!("{id} is in the format"));
        assert_eq!(move_support(&dex, dex.mv(m)), Support::Implemented, "{id}");
    }
    for id in GENERIC {
        let m = dex
            .move_id(id)
            .unwrap_or_else(|| panic!("{id} is in the format"));
        assert_eq!(move_support(&dex, dex.mv(m)), Support::Generic, "{id}");
    }
}

#[test]
fn order_up_without_a_commanding_tatsugiri_is_supported_and_a_commander_is_refused() {
    let Some(dex) = setup() else { return };
    assert_eq!(team_problems(&dex, DONDOZO), Ok(Vec::new()));
    // The boost branch (`pokemon.volatiles['commanded']`) is unreachable: Commander never starts.
    let other = std::fs::read_to_string(format!(
        "{}/tests/fixtures/regmc_teams.txt",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("the fixture teams");
    let other = other
        .lines()
        .find(|l| !l.trim().is_empty())
        .expect("a team");
    let team = format!("{DONDOZO}]{TATSUGIRI}");
    let Err(err) = Battle::new(dex.clone(), [team.as_str(), other], ["p1", "p2"], 1) else {
        panic!("a Commander team is refused");
    };
    assert!(err.contains("commander"), "{err}");
}
