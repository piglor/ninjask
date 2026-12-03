//! `move_outcome` of the declared-state layer against the pinned probe.
//!
//! `tests/fixtures/declared/outcome.jsonl` holds one line per history variant of a `move_outcome` query Areneon's `probe-outcome/1`
//! builder issues (made by `native-outcome-cases.ts`), with the answer the pinned probe gave that variant, or `abstain` where the
//! probe throws. The layer must equal the probe wherever it answers; where it abstains the query is routed to the probe (counted,
//! never a difference). Needs the format export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::declared::{Prober, Query, SetSpec};
use ninjask::Dex;
use serde_json::Value;

struct Case {
    id: String,
    sets: Vec<SetSpec>,
    query: Query,
    raw: Value,
    expected: Value,
}

fn cases() -> Vec<Case> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/declared/outcome.jsonl"
    );
    std::fs::read_to_string(path)
        .expect("the case file")
        .lines()
        .map(|line| {
            let v: Value = serde_json::from_str(line).expect("a case is JSON");
            Case {
                id: v["id"].as_str().unwrap().to_string(),
                sets: serde_json::from_value(v["sets"].clone()).expect("the sets"),
                query: serde_json::from_value(v["query"].clone()).expect("the query"),
                raw: v["query"].clone(),
                expected: v["expected"].clone(),
            }
        })
        .collect()
}

fn answer(p: &mut Prober, case: &Case) -> Value {
    for (i, set) in case.sets.iter().enumerate() {
        p.register_set(i as u32, set)
            .unwrap_or_else(|e| panic!("{}: {e}", case.id));
    }
    serde_json::to_value(p.answer(&case.query)).unwrap()
}

#[test]
fn every_answered_case_equals_the_probe() {
    let Some(json) = common::format_export("gen9championsvgc2026regmc") else {
        // Skipped only where the export is legitimately absent; CI sets NINJASK_REQUIRE_EXPORT and then a missing export fails.
        assert!(
            std::env::var_os("NINJASK_REQUIRE_EXPORT").is_none(),
            "NINJASK_REQUIRE_EXPORT is set but there is no format export"
        );
        return;
    };
    let mut p = Prober::new(Arc::new(
        Dex::from_json(&json).expect("the format export loads"),
    ));
    let cases = cases();
    assert_eq!(cases.len(), 551, "the fixture changed size");
    assert!(cases.len() > 400, "{} cases", cases.len());
    let (mut equal, mut abstained) = (0usize, 0usize);
    let mut wrong: Vec<String> = Vec::new();
    let mut by_entity: std::collections::BTreeMap<String, usize> = Default::default();
    for case in &cases {
        let got = answer(&mut p, case);
        if got["kind"] == "abstain" {
            abstained += 1;
            *by_entity
                .entry(got["entity"].as_str().unwrap_or("?").to_string())
                .or_default() += 1;
            continue;
        }
        // The probe refuses (it throws): the layer must not answer.
        assert_ne!(case.expected["kind"], "abstain", "{}: {got}", case.id);
        if got != case.expected {
            let desc = &case.raw;
            let asked = desc["asked"].as_u64().unwrap_or(0) as usize;
            let mv = desc["actions"][asked]["move"].clone();
            let short = |v: &Value| {
                let a = &v["answer"];
                format!(
                    "{} {} {} {}",
                    v["kind"], a["precondition"], a["precondition_ppm"], a["hit_ppm"]
                )
            };
            wrong.push(format!(
                "{} move={} native=[{}] probe=[{}] hist={}",
                case.id,
                mv,
                short(&got),
                short(&case.expected),
                desc["history"] != Value::Null
            ));
            continue;
        }
        equal += 1;
    }
    eprintln!("answered {equal}, abstained {abstained}: {by_entity:?}");
    assert!(
        wrong.is_empty(),
        "{} differences of {}:\n{}",
        wrong.len(),
        equal + wrong.len(),
        wrong
            .iter()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    // Exact counts: answering less or abstaining more is a regression (or a deliberate fixture change that edits these).
    assert_eq!(equal, 420, "answered and equal: {by_entity:?}");
    assert_eq!(abstained, 131, "abstained: {by_entity:?}");
}
