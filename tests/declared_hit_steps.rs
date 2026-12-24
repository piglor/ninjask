//! A damage query with and without `hit_steps`, against the pinned probe, on the Regulation M-D export.
//!
//! The hit loop runs two steps before its damage: the move's own `onTryHit` (Brick Break, Psychic Fangs and Raging Bull end the screens) and
//! `TryPrimaryHit` (a gem's boost). With `hit_steps` the damage is the one after them, as a battle deals it; without it, the one on the
//! declared state as it stands.
//!
//! `tests/fixtures/declared/cases_hit_steps.jsonl` holds each case as a pair, `<id>` and `<id>:steps`, with the answers the pinned probe gave
//! them, recorded from Areneon's mechanics probe, not written by hand. Needs the format export (`common`); skipped without it.

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use ninjask::declared::{Prober, Query, SetSpec};
use ninjask::Dex;
use serde_json::{json, Value};

fn prober() -> Option<Prober> {
    let Some(json) = common::format_export("gen9championsvgc2026regmd") else {
        assert!(
            std::env::var_os("NINJASK_REQUIRE_EXPORT").is_none(),
            "NINJASK_REQUIRE_EXPORT is set but there is no format export"
        );
        return None;
    };
    Some(Prober::new(Arc::new(
        Dex::from_json(&json).expect("the format export loads"),
    )))
}

fn cases() -> Vec<Value> {
    include_str!("fixtures/declared/cases_hit_steps.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).expect("a case is JSON"))
        .collect()
}

#[test]
fn the_damage_with_and_without_the_steps_is_the_probes() {
    let Some(mut p) = prober() else { return };
    let mut wrong = Vec::new();
    let mut native = BTreeMap::new();
    for case in cases() {
        let id = case["id"].as_str().unwrap().to_owned();
        let sets: Vec<SetSpec> = serde_json::from_value(case["sets"].clone()).expect("the sets");
        let query: Query = serde_json::from_value(case["query"].clone()).expect("the query");
        for (i, set) in sets.iter().enumerate() {
            p.register_set(i as u32, set)
                .unwrap_or_else(|e| panic!("{id}: {e}"));
        }
        let got = serde_json::to_value(p.answer(&query)).unwrap();
        if got != case["expected"] {
            wrong.push(format!("{id}: native={got} probe={}", case["expected"]));
        }
        native.insert(id, got);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let changed = native
        .iter()
        .filter(|(id, got)| {
            native
                .get(&format!("{id}:steps"))
                .is_some_and(|w| w != *got)
        })
        .count();
    let same = native.len() / 2 - changed;
    assert_eq!(
        (changed, same),
        (18, 18),
        "the answers the steps change, and the ones they leave"
    );
}

/// The member is a damage query's alone: a frame that gives it to another kind is refused, not read without it.
#[test]
fn another_kind_of_query_has_no_such_member() {
    let side = json!([]);
    let off =
        json!({"aurora_veil": false, "light_screen": false, "reflect": false, "tailwind": false});
    let state = json!({"weather": null, "terrain": null, "trick_room": false, "sides": [off, off]});
    for query in [
        json!({"kind": "stats", "set": 0, "hit_steps": true}),
        json!({"kind": "speed_order", "sides": [side, side], "actions": [], "state": state, "hit_steps": true}),
        json!({"kind": "move_outcome", "sides": [side, side], "actions": [], "asked": 0, "target": {"side": 1, "position": 0}, "state": state, "hit_steps": true}),
    ] {
        let refused = serde_json::from_value::<Query>(query.clone()).expect_err("refused");
        assert!(
            refused.to_string().contains("hit_steps"),
            "{query}: {refused}"
        );
    }
}
