//! The typed refusal of a team the engine does not play (`refuse_unported`): what it matches, how a
//! caller tells it from other start errors, and that Commander, now simulated, is not refused.
//! Needs the Regulation M-D export (`data/derived/format/`, see `common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::dex::team::{
    is_unported_refusal, parse_packed, refuse_abilities, refuse_unported, UNPORTED_REFUSAL_PREFIX,
};
use ninjask::{Battle, Dex};

const TATSUGIRI: &str = "Tatsugiri||sitrusberry|commander|muddywater,protect|Timid||||||50|";
const STORM_DRAIN_TATSUGIRI: &str =
    "Tatsugiri||sitrusberry|stormdrain|muddywater,protect|Timid||||||50|";
const DONDOZO: &str = "Dondozo||sitrusberry|unaware|orderup,protect|Adamant||||||50|";
const MEGA_TATSUGIRI: &str =
    "Tatsugiri||tatsugirinite|stormdrain|muddywater,protect|Timid||||||50|";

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

#[test]
fn a_commander_team_is_played_not_refused() {
    let Some((dex, other)) = setup() else { return };
    let team = format!("{DONDOZO}]{TATSUGIRI}");
    for (a, b) in [(&team, &other), (&other, &team)] {
        assert!(Battle::new(dex.clone(), [a, b], ["p1", "p2"], 1).is_ok());
    }
    let commander = parse_packed(&dex, &team).unwrap();
    assert_eq!(refuse_unported(&dex, &commander), Ok(()));
    let problems = ninjask::dex::support::team_problems(&dex, TATSUGIRI).unwrap();
    assert!(
        !problems.iter().any(|p| p.contains("commander")),
        "{problems:?}"
    );
}

#[test]
fn the_machinery_refuses_an_ability_by_id_and_names_the_species() {
    let Some((dex, _)) = setup() else { return };
    let team = parse_packed(&dex, &format!("{DONDOZO}]{TATSUGIRI}")).unwrap();
    let Err(err) = refuse_abilities(&dex, &team, &["commander"]) else {
        panic!("the ability is refused");
    };
    assert!(err.contains("unsupported ability commander"), "{err}");
    assert!(err.contains("Tatsugiri"), "{err}");
    assert!(err.starts_with(UNPORTED_REFUSAL_PREFIX), "{err}");
    assert!(is_unported_refusal(&err));
    assert!(!is_unported_refusal("unknown species"));
    // Another ability, one no set has, and an id the format lacks refuse nothing.
    assert_eq!(
        refuse_abilities(&dex, &team, &["intimidate", "no-such"]),
        Ok(())
    );
    let plain = parse_packed(&dex, &format!("{DONDOZO}]{STORM_DRAIN_TATSUGIRI}")).unwrap();
    assert_eq!(refuse_abilities(&dex, &plain, &["commander"]), Ok(()));
}

#[test]
fn the_machinery_sees_an_ability_a_mega_stone_brings() {
    let Some((dex, _)) = setup() else { return };
    let team = parse_packed(&dex, MEGA_TATSUGIRI).unwrap();
    // The Mega Tatsugiri's ability (Special Order) is refused as a stand-in: the lookup is by what the
    // Mega Evolved set has.
    let mega = ninjask::dex::team::mega_ability(&dex, &team[0]).expect("a Mega ability");
    let id: String = dex
        .ability(mega)
        .name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_lowercase();
    assert!(refuse_abilities(&dex, &team, &[id.as_str()]).is_err());
}

#[test]
fn a_missing_export_fails_when_it_is_required() {
    // `format_export` skips without an export, and fails under NINJASK_REQUIRE_EXPORT.
    let result = std::panic::catch_unwind(|| common::format_export("no-such-format-id"));
    match std::env::var_os("NINJASK_REQUIRE_EXPORT") {
        Some(_) => assert!(result.is_err()),
        None => assert!(matches!(result, Ok(None))),
    }
}
