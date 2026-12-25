//! A move that is stopped before the damage loop, against the pinned probe, on the Regulation M-D export.
//!
//! Two answers of the layer differed from the probe's (Areneon #1598): Mega Kangaskhan's Fake Out in Psychic Terrain (the terrain stops the
//! move, so Parental Bond's second hit is never seen and the move deals 0), and a crash move that fails while its user holds a Focus Band
//! (the crash damage asks the band, which draws, so the probe answers `random_effect`).
//!
//! `tests/fixtures/declared/cases_blocked_moves.jsonl` holds each case with its controls in the layer's own form and the answer the pinned
//! probe gave it, recorded from Areneon's mechanics probe, not written by hand. Needs the format export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::declared::{Prober, Query, SetSpec};
use ninjask::Dex;
use serde_json::Value;

/// Each case of a fixture file whose answer is not the pinned probe's, and the number of cases; `None` without the format export.
fn compare(file: &str) -> Option<(usize, Vec<String>)> {
    let Some(json) = common::format_export("gen9championsvgc2026regmd") else {
        assert!(
            std::env::var_os("NINJASK_REQUIRE_EXPORT").is_none(),
            "NINJASK_REQUIRE_EXPORT is set but there is no format export"
        );
        return None;
    };
    let mut p = Prober::new(Arc::new(
        Dex::from_json(&json).expect("the format export loads"),
    ));
    let path = format!(
        "{}/tests/fixtures/declared/{file}",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).expect("the case file");
    let mut wrong: Vec<String> = Vec::new();
    let mut cases = 0;
    for line in text.lines() {
        let case: Value = serde_json::from_str(line).expect("a case is JSON");
        let id = case["id"].as_str().unwrap();
        let sets: Vec<SetSpec> = serde_json::from_value(case["sets"].clone()).expect("the sets");
        let query: Query = serde_json::from_value(case["query"].clone()).expect("the query");
        for (i, set) in sets.iter().enumerate() {
            p.register_set(i as u32, set)
                .unwrap_or_else(|e| panic!("{id}: {e}"));
        }
        let got = serde_json::to_value(p.answer(&query)).unwrap();
        // The knock-out counts need the blockers of Areneon's config, which this test does not declare.
        let told = |v: &Value| {
            let mut v = v.clone();
            if let Some(answer) = v.get_mut("answer").and_then(Value::as_object_mut) {
                answer.remove("ko");
            }
            v
        };
        if told(&got) != told(&case["expected"]) {
            wrong.push(format!("{id}: native={got} probe={}", case["expected"]));
        }
        cases += 1;
    }
    Some((cases, wrong))
}

#[test]
fn a_stopped_move_is_answered_as_the_probe_answers_it() {
    let Some((cases, wrong)) = compare("cases_blocked_moves.jsonl") else {
        return;
    };
    assert_eq!(cases, 13, "the fixture changed size");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What happens as a move starts, before `getDamage`: a stop comes before the damage's event sorts (two equal screens draw only for a
/// move that hits), and a freeze that the move thaws is gone before Guts reads the user's status. Each with its controls.
#[test]
fn a_move_starts_as_the_probe_starts_it() {
    let Some((cases, wrong)) = compare("cases_move_start.jsonl") else {
        return;
    };
    assert_eq!(cases, 16, "the fixture changed size");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The move step the layer shares with the battle: a user that blew itself up has no Unaware or Fairy Aura left, a Mold Breaker user's priority
/// move meets a Levitate target as grounded, and a move left without power asks no modifier. Each with its controls.
#[test]
fn a_move_step_is_the_battles_own() {
    let Some((cases, wrong)) = compare("cases_shared_step.jsonl") else {
        return;
    };
    assert_eq!(cases, 44, "the fixture changed size");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A move's own ModifyMove handler runs before its user's ability: Long Reach takes away the contact that a physical Shell Side Arm has just
/// gained, so Fluffy and Aura Guard do not halve it. With Tough Claws, the control, they do.
#[test]
fn a_moves_own_handler_runs_before_its_users_ability() {
    let Some((cases, wrong)) = compare("cases_modify_move.jsonl") else {
        return;
    };
    assert_eq!(cases, 12, "the fixture changed size");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
