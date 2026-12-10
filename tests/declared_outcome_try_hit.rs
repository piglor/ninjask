//! A move's own onTryHit is not part of the answer.
//!
//! `tests/fixtures/declared/outcome_try_hit.jsonl` holds `move_outcome` queries of Areneon's `probe-outcome/1` builder that the layer
//! answered differently from the pinned probe (Areneon #1539, #1612), in the form of `outcome.jsonl`: each with the answer the pinned
//! probe gave. Healing Wish's onTryHit (a Pokémon to switch in) runs in `spreadMoveHit`, after the accuracy step the pinned probe stops at; a side with no bench still passes there. Revival Blessing's onTryHit (a fainted teammate to revive) runs there too; a side with none still passes the probe (Areneon #1638). Needs the format export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::declared::{Prober, Query, SetSpec};
use ninjask::Dex;
use serde_json::Value;

#[test]
fn the_layer_equals_the_probe() {
    let Some(json) = common::format_export("gen9championsvgc2026regmc") else {
        assert!(
            std::env::var_os("NINJASK_REQUIRE_EXPORT").is_none(),
            "NINJASK_REQUIRE_EXPORT is set but there is no format export"
        );
        return;
    };
    let mut p = Prober::new(Arc::new(
        Dex::from_json(&json).expect("the format export loads"),
    ));
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/declared/outcome_try_hit.jsonl"
    );
    let text = std::fs::read_to_string(path).expect("the case file");
    let mut wrong: Vec<String> = Vec::new();
    let mut n = 0;
    for line in text.lines() {
        let v: Value = serde_json::from_str(line).expect("a case is JSON");
        let id = v["id"].as_str().unwrap().to_string();
        let sets: Vec<SetSpec> = serde_json::from_value(v["sets"].clone()).expect("the sets");
        let query: Query = serde_json::from_value(v["query"].clone()).expect("the query");
        for (i, set) in sets.iter().enumerate() {
            p.register_set(i as u32, set)
                .unwrap_or_else(|e| panic!("{id}: {e}"));
        }
        let got = serde_json::to_value(p.answer(&query)).unwrap();
        if got != v["expected"] {
            wrong.push(format!("{id}: native={got} probe={}", v["expected"]));
        }
        n += 1;
    }
    assert_eq!(n, 7, "the fixture changed size");
    assert!(
        wrong.is_empty(),
        "{} differences:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
