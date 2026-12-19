//! A turn that forces more than 100 switch requests is a tie, as in Showdown (`makeRequest`): a
//! forced switch that repeats without end would otherwise never let the turn finish. Needs the
//! Regulation M-D export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::battle::log::Viewer;
use ninjask::{Battle, Dex};

const U_TURNER: &str = "Incineroar||sitrusberry|intimidate|uturn,protect|Adamant||||||50|]\
                        Clefable||sitrusberry|magicguard|protect,recover|Bold||||||50|]\
                        Snorlax||sitrusberry|thickfat|protect,recover|Careful||||||50|";
const IDLE: &str = "Snorlax||sitrusberry|thickfat|protect,recover|Careful||||||50|]\
                    Clefable||sitrusberry|magicguard|protect,recover|Bold||||||50|]\
                    Umbreon||sitrusberry|synchronize|protect,recover|Calm||||||50|";

fn start() -> Option<Battle> {
    let json = common::format_export("gen9championsvgc2026regmd")?;
    let dex = Arc::new(Dex::from_json(&json).expect("the format export loads"));
    let mut b = Battle::new(dex, [U_TURNER, IDLE], ["p1", "p2"], 3).expect("the teams parse");
    b.choose(0, "team 1234").unwrap();
    b.choose(1, "team 1234").unwrap();
    Some(b)
}

#[test]
fn the_hundred_and_first_switch_request_of_a_turn_is_a_tie() {
    let Some(mut b) = start() else { return };
    b.switch_requests_this_turn = 100;
    b.choose(0, "move 1 1, move 1").unwrap();
    b.choose(1, "move 2, move 2").unwrap();
    let log = b.log_lines(Viewer::Omniscient, 0);
    assert!(b.ended && b.winner.is_none(), "{log:#?}");
    let message =
        "|message|More than 100 switches were forced this turn. The battle cannot progress!";
    assert!(log.iter().any(|l| l == message), "{log:#?}");
    assert_eq!(log.last().map(String::as_str), Some("|tie"), "{log:#?}");
}

#[test]
fn a_switch_request_within_the_limit_is_asked_and_the_count_restarts_each_turn() {
    let Some(mut b) = start() else { return };
    b.switch_requests_this_turn = 99;
    b.choose(0, "move 1 1, move 1").unwrap();
    b.choose(1, "move 2, move 2").unwrap();
    assert!(!b.ended);
    assert_eq!(b.switch_requests_this_turn, 100);
}
