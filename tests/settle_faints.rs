//! `Battle::settle_faints`: the engine's own faint step and turn rollover for a scenario's fallen Pokémon (Showdown
//! `faint()`, `faintMessages()`, `endTurn()`). Needs the Regulation M-D export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::battle::log::Viewer;
use ninjask::{Battle, Dex};

const TEAM_A: &str = "Incineroar||sitrusberry|intimidate|uturn,protect|Adamant||||||50|]\
                      Clefable||sitrusberry|magicguard|protect,recover|Bold||||||50|]\
                      Snorlax||sitrusberry|thickfat|protect,recover|Careful||||||50|]\
                      Umbreon||sitrusberry|synchronize|protect,recover|Calm||||||50|";
const TEAM_B: &str = "Snorlax||sitrusberry|thickfat|protect,recover|Careful||||||50|]\
                      Clefable||sitrusberry|magicguard|protect,recover|Bold||||||50|]\
                      Umbreon||sitrusberry|synchronize|protect,recover|Calm||||||50|]\
                      Incineroar||sitrusberry|intimidate|uturn,protect|Adamant||||||50|";

fn start() -> Option<Battle> {
    let json = common::format_export("gen9championsvgc2026regmd")?;
    let dex = Arc::new(Dex::from_json(&json).expect("the format export loads"));
    let mut b = Battle::new(dex, [TEAM_A, TEAM_B], ["p1", "p2"], 3).expect("the teams parse");
    b.choose(0, "team 1234").unwrap();
    b.choose(1, "team 1234").unwrap();
    Some(b)
}

#[test]
fn a_named_pokemon_faints_through_the_engines_step_and_the_turn_rolls_over() {
    let Some(mut b) = start() else { return };
    let turn = b.turn;
    b.settle_faints(0, &[0]).unwrap();
    let log = b.log_lines(Viewer::Omniscient, 0);
    assert!(
        b.sides[0].mons[0].fainted && b.sides[0].mons[0].hp == 0,
        "{log:#?}"
    );
    assert!(log.iter().any(|l| l.starts_with("|faint|p1a")), "{log:#?}");
    assert!(!b.ended);
    assert_eq!(b.turn, turn + 1);
    let request = b.request_json(0).expect("a move request");
    assert!(request["active"].is_array(), "{request}");
    assert_eq!(request["side"]["pokemon"][0]["condition"], "0 fnt");
}

#[test]
fn a_pokemon_that_is_down_already_is_left_alone_and_an_empty_list_only_rolls_the_turn() {
    let Some(mut b) = start() else { return };
    b.settle_faints(0, &[1]).unwrap();
    let after_first = b.log_lines(Viewer::Omniscient, 0).len();
    let turn = b.turn;
    b.settle_faints(0, &[1]).unwrap();
    let log = b.log_lines(Viewer::Omniscient, 0);
    assert_eq!(
        log.iter().filter(|l| l.starts_with("|faint|")).count(),
        1,
        "{log:#?}"
    );
    assert!(log.len() >= after_first);
    assert_eq!(b.turn, turn + 1);
    let turn = b.turn;
    b.settle_faints(1, &[]).unwrap();
    assert_eq!(b.turn, turn + 1);
}

#[test]
fn a_whole_team_down_ends_the_battle_and_no_turn_rolls() {
    let Some(mut b) = start() else { return };
    let turn = b.turn;
    b.settle_faints(0, &[0, 1, 2, 3]).unwrap();
    assert!(b.ended, "{:#?}", b.log_lines(Viewer::Omniscient, 0));
    assert_eq!(b.winner_name(), Some("p2"));
    assert_eq!(b.turn, turn);
}

#[test]
fn an_index_outside_the_team_is_an_error_and_changes_nothing() {
    let Some(mut b) = start() else { return };
    let (turn, lines) = (b.turn, b.log_lines(Viewer::Omniscient, 0).len());
    assert!(b.settle_faints(0, &[0, 9]).is_err());
    assert!(b.settle_faints(2, &[0]).is_err());
    assert_eq!(b.turn, turn);
    assert!(!b.sides[0].mons[0].fainted);
    assert_eq!(b.log_lines(Viewer::Omniscient, 0).len(), lines);
}
