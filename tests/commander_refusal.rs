//! Commander (a Tatsugiri that hides inside its Dondozo) is not simulated, so a battle with a
//! Commander Pokémon is refused with a typed message instead of being played as a different game
//! (the caller plays it on Showdown). Needs the Regulation M-D export (`data/derived/format/`,
//! see `common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::{Battle, Dex};

const TATSUGIRI: &str = "Tatsugiri||sitrusberry|commander|muddywater,protect|Timid||||||50|";
const STORM_DRAIN_TATSUGIRI: &str =
    "Tatsugiri||sitrusberry|stormdrain|muddywater,protect|Timid||||||50|";
const DONDOZO: &str = "Dondozo||sitrusberry|unaware|orderup,protect|Adamant||||||50|";

fn setup() -> Option<(Arc<Dex>, String)> {
    let json = common::format_export("gen9championsvgc2026regmd")?;
    let dex = Arc::new(Dex::from_json(&json).expect("the format export loads"));
    let root = env!("CARGO_MANIFEST_DIR");
    let other = std::fs::read_to_string(format!("{root}/tests/fixtures/regmc_teams.txt"))
        .ok()?
        .lines()
        .find(|l| !l.trim().is_empty())?
        .to_string();
    Some((dex, other))
}

fn start(dex: &Arc<Dex>, a: &str, b: &str) -> Result<Battle, String> {
    Battle::new(dex.clone(), [a, b], ["p1", "p2"], 1)
}

#[test]
fn a_team_with_a_commander_pokemon_is_refused_on_either_side() {
    let Some((dex, other)) = setup() else { return };
    let team = format!("{DONDOZO}]{TATSUGIRI}");
    for (a, b) in [(&team, &other), (&other, &team)] {
        let Err(err) = start(&dex, a, b) else {
            panic!("a Commander team is refused");
        };
        assert!(err.contains("unsupported ability commander"), "{err}");
        assert!(err.contains("Tatsugiri"), "{err}");
    }
}

#[test]
fn dondozo_and_a_tatsugiri_without_commander_are_not_refused() {
    let Some((dex, other)) = setup() else { return };
    assert!(start(&dex, DONDOZO, &other).is_ok());
    assert!(start(&dex, &format!("{DONDOZO}]{STORM_DRAIN_TATSUGIRI}"), &other).is_ok());
}

#[test]
fn the_support_report_names_the_unported_commander() {
    let Some((dex, _)) = setup() else { return };
    let problems = ninjask::dex::support::team_problems(&dex, TATSUGIRI).unwrap();
    assert!(
        problems.iter().any(|p| p.contains("commander")),
        "{problems:?}"
    );
}
