//! The damage layer against the engine's own battle path: for every damage query of the recorded cases, each roll with and without a crit deals
//! in the move step what the layer answers. Needs the format export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::declared::{Prober, Query, SetSpec};
use ninjask::Dex;
use serde_json::Value;

const FILES: [&str; 7] = [
    "cases_blocked_moves.jsonl",
    "cases_declared_ability.jsonl",
    "cases_expanding_force.jsonl",
    "cases_hit_steps.jsonl",
    "cases_modify_move.jsonl",
    "cases_move_start.jsonl",
    "cases_shared_step.jsonl",
];

#[test]
fn the_battle_deals_what_the_layer_answers() {
    let Some(json) = common::format_export("gen9championsvgc2026regmd") else {
        assert!(
            std::env::var_os("NINJASK_REQUIRE_EXPORT").is_none(),
            "NINJASK_REQUIRE_EXPORT is set but there is no format export"
        );
        return;
    };
    let mut p = Prober::new(Arc::new(
        Dex::from_json(&json).expect("the format export loads"),
    ));
    let (mut compared, mut wrong) = (0, Vec::new());
    for file in FILES {
        let path = format!(
            "{}/tests/fixtures/declared/{file}",
            env!("CARGO_MANIFEST_DIR")
        );
        for line in std::fs::read_to_string(path)
            .expect("the case file")
            .lines()
        {
            let case: Value = serde_json::from_str(line).expect("a case is JSON");
            let sets: Vec<SetSpec> =
                serde_json::from_value(case["sets"].clone()).expect("the sets");
            let query: Query = serde_json::from_value(case["query"].clone()).expect("the query");
            for (i, set) in sets.iter().enumerate() {
                p.register_set(i as u32, set).expect("a known set");
            }
            match p.check(&query) {
                None => {}
                Some(Ok(())) => compared += 1,
                Some(Err(difference)) => wrong.push(format!("{}: {difference}", case["id"])),
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(compared >= 30, "only {compared} queries compared");
}
