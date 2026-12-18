//! The moves Regulation M-D brings back are simulated: each has a ported handler, or is generic.
//! Needs the Regulation M-D export (`data/derived/format/`, see `common`); skipped without it.
//! The behaviour itself is compared with Showdown by `scripts/check_reference.py` (CI job
//! `md-moves`, and `md-commander` for Order Up's boost).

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
fn order_up_and_a_commander_team_are_supported() {
    let Some(dex) = setup() else { return };
    assert_eq!(team_problems(&dex, DONDOZO), Ok(Vec::new()));
    assert_eq!(team_problems(&dex, TATSUGIRI), Ok(Vec::new()));
}
