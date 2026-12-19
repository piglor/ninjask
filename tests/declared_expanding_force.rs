//! Expanding Force's `damage` query in Psychic Terrain against the pinned probe, on the Regulation M-D export.
//!
//! A grounded user in Psychic Terrain turns Expanding Force into `allAdjacentFoes` in ModifyMove, so the engine draws a new target
//! (`getRandomTarget`). The probe's random source answers that draw with no Pokémon: the move fails with no target, never reaches the
//! damage loop, and the probe answers `unsupported` (`query_kind`), not `random_effect`. The control of each query is the same query
//! with no terrain, which is an answer.
//!
//! `tests/fixtures/declared/cases_expanding_force.jsonl` holds the queries in the layer's own form (the three positions of Areneon's
//! random regression corpus where the layer answered `random_effect`, and their controls) with the answer the pinned probe gave each,
//! recorded from Areneon's mechanics probe, not written by hand. Needs the format export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::declared::{Prober, Query, SetSpec};
use ninjask::Dex;
use serde_json::Value;

fn prober() -> Option<Prober> {
    let json = common::format_export("gen9championsvgc2026regmd")?;
    Some(Prober::new(Arc::new(
        Dex::from_json(&json).expect("the format export loads"),
    )))
}

#[test]
fn expanding_force_in_psychic_terrain_is_query_kind_and_without_terrain_is_an_answer() {
    let Some(mut p) = prober() else { return };
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/declared/cases_expanding_force.jsonl"
    );
    let text = std::fs::read_to_string(path).expect("the case file");
    let (mut terrain, mut control) = (0, 0);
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
        assert_eq!(got, case["expected"], "{id}");
        if case["expected"]["kind"] == "unsupported" {
            assert_eq!(case["expected"]["reason"], "query_kind", "{id}");
            terrain += 1;
        } else {
            control += 1;
        }
    }
    assert_eq!((terrain, control), (3, 3));
}
