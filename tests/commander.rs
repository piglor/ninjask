//! Commander (a Tatsugiri that hides inside its Dondozo): a team with it plays, the request flags the
//! commanding Pokémon, its slot is passed, and the two volatiles show in the projection. Needs the
//! Regulation M-D export (`data/derived/format/`, see `common`); skipped without it. The play itself is
//! compared with Showdown by `tests/python/test_md_commander.py` and `scripts/check_reference.py`.

mod common;

use std::sync::Arc;

use ninjask::battle::log::Viewer;
use ninjask::{Battle, Dex};

const TATSUGIRI: &str = "Tatsugiri||sitrusberry|commander|muddywater,protect|Timid|||M||50|";
const DONDOZO: &str = "Dondozo||sitrusberry|unaware|orderup,protect|Adamant|||M||50|";
const IDLE: &str = "Snorlax||sitrusberry|thickfat|protect,recover|Careful|||M||50|]\
                    Clefable||sitrusberry|magicguard|protect,recover|Bold|||F||50|]\
                    Umbreon||sitrusberry|synchronize|protect,recover|Calm|||M||50|]\
                    Slowbro||sitrusberry|oblivious|protect,recover|Calm|||M||50|";

fn start() -> Option<Battle> {
    let json = common::format_export("gen9championsvgc2026regmd")?;
    let dex = Arc::new(Dex::from_json(&json).expect("the format export loads"));
    let team = format!("{TATSUGIRI}]{DONDOZO}]{IDLE}");
    let mut b =
        Battle::new(dex, [team.as_str(), IDLE], ["p1", "p2"], 5).expect("a Commander team plays");
    b.choose(0, "team 1234").unwrap();
    b.choose(1, "team 1234").unwrap();
    Some(b)
}

#[test]
fn the_leads_start_the_command_and_the_request_flags_it() {
    let Some(b) = start() else { return };
    let log = b.log_lines(Viewer::Omniscient, 0);
    let activation = "|-activate|p1a: Tatsugiri|ability: Commander|[of] p1b: Dondozo";
    assert!(log.iter().any(|l| l == activation), "{log:#?}");
    let request = b.request_json(0).expect("a request");
    let flags: Vec<bool> = (0..2)
        .map(|i| {
            request["side"]["pokemon"][i]["commanding"]
                .as_bool()
                .unwrap()
        })
        .collect();
    assert_eq!(flags, [true, false], "{request}");
}

#[test]
fn the_commanding_slot_passes_and_the_choice_may_name_only_the_other_slot() {
    let Some(mut b) = start() else { return };
    assert!(
        b.choose(0, "move 1 1, move 1 1").is_err(),
        "a part too many"
    );
    assert!(b.choose(0, "move 1 1").is_ok());
}

#[test]
fn the_projection_names_both_volatiles() {
    let Some(b) = start() else { return };
    let state = b.projection();
    let mons = &state["sides"][0]["pokemon"];
    assert!(
        mons[0]["volatiles"].get("commanding").is_some(),
        "{}",
        mons[0]
    );
    assert!(
        mons[1]["volatiles"].get("commanded").is_some(),
        "{}",
        mons[1]
    );
}
