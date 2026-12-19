//! The `damage` queries of Areneon's search-fidelity battle b189 (Regulation M-D) against the pinned probe.
//!
//! `tests/fixtures/declared/cases_sun_damage.jsonl` holds every distinct `damage` query a feature builder issues over that
//! battle, in the layer's own form, with the answer the pinned probe gave it (recorded from Areneon's mechanics probe, not written
//! by hand). Needs the format export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::declared::{KoBlockers, Prober, Query, SetSpec};
use ninjask::Dex;
use serde_json::Value;

fn prober() -> Option<Prober> {
    let json = common::format_export("gen9championsvgc2026regmd")?;
    let mut p = Prober::new(Arc::new(
        Dex::from_json(&json).expect("the format export loads"),
    ));
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/declared/blockers_regmd.json"
    );
    let b: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("the blockers")).unwrap();
    let list = |k: &str| -> std::collections::HashSet<String> {
        b[k].as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect()
    };
    p.set_ko_blockers(KoBlockers {
        items: list("items"),
        abilities: list("abilities"),
    });
    Some(p)
}

#[test]
fn every_damage_query_of_b189_equals_the_probe() {
    let Some(mut p) = prober() else { return };
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/declared/cases_sun_damage.jsonl"
    );
    let text = std::fs::read_to_string(path).expect("the case file");
    let mut differ = Vec::new();
    let mut n = 0;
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
        n += 1;
        if got != case["expected"] {
            differ.push(format!(
                "{id}\n  query:    {}\n  expected: {}\n  got:      {got}",
                case["query"], case["expected"]
            ));
        }
    }
    assert!(
        differ.is_empty(),
        "{} of {n} queries differ:\n{}",
        differ.len(),
        differ.join("\n")
    );
}
