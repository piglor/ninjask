//! The ability in force a damage query declares (one received or suppressed in battle), against the pinned probe, on the Regulation M-D
//! export.
//!
//! `tests/fixtures/declared/cases_declared_ability.jsonl` holds each case in the layer's own form and the answer the pinned probe gave it,
//! recorded from Areneon's mechanics probe, not written by hand: abilities gained and suppressed on either side, on a Mega Evolution, and
//! abilities that do something on entering, which a declared one must not do; and Magic Guard against the crash damage of a failed move,
//! which no legal set of the regulation shows (its user would hold a Focus Band). Needs the format export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::declared::{Prober, Query, SetSpec};
use ninjask::Dex;
use serde_json::{json, Value};

/// The answer to `query`, without the knock-out counts, which need the blockers of Areneon's config.
fn answer(p: &mut Prober, query: Value) -> Value {
    let query: Query = serde_json::from_value(query).expect("the query");
    without_ko(serde_json::to_value(p.answer(&query)).unwrap())
}

fn without_ko(mut answer: Value) -> Value {
    if let Some(answer) = answer.get_mut("answer").and_then(Value::as_object_mut) {
        answer.remove("ko");
    }
    answer
}

#[test]
fn a_declared_ability_is_in_force_as_the_probe_has_it() {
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
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/declared/cases_declared_ability.jsonl"
    );
    let text = std::fs::read_to_string(path).expect("the case file");
    let cases: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).expect("a case is JSON"))
        .collect();
    assert_eq!(cases.len(), 29, "the fixture changed size");
    let mut wrong: Vec<String> = Vec::new();
    for case in &cases {
        register(&mut p, case);
        let got = answer(&mut p, case["query"].clone());
        if got != without_ko(case["expected"].clone()) {
            wrong.push(format!(
                "{}: native={got} probe={}",
                case["id"], case["expected"]
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    // The kept start of a pair of sets holds no declared ability: the query after one that declares it is answered without it.
    let case = &cases[0];
    register(&mut p, case);
    let mut plain = case["query"].clone();
    plain["defender"].as_object_mut().unwrap().remove("ability");
    let before = answer(&mut p, plain.clone());
    let declared = answer(&mut p, case["query"].clone());
    assert_ne!(before, declared);
    assert_eq!(answer(&mut p, plain.clone()), before);

    // What the layer does not answer: an ability the engine does not have, and a status the ability in force refuses.
    let mut unknown = case["query"].clone();
    unknown["defender"]["ability"] = json!("nosuchability");
    let mut blocked = plain;
    blocked["defender"]["ability"] = json!("limber");
    blocked["defender"]["status"] = json!("par");
    for (query, entity) in [
        (unknown, "ability:nosuchability"),
        (blocked, "state:status:par"),
    ] {
        assert_eq!(answer(&mut p, query)["entity"], entity);
    }

    // Only a damage query declares one.
    let mut fighter = case["query"]["attacker"].clone();
    fighter["ability"] = json!("levitate");
    let order = json!({
        "kind": "speed_order",
        "sides": [[fighter], [case["query"]["defender"]]],
        "actions": [{"side": 0, "position": 0, "move": null, "mega": false}],
        "state": case["query"]["state"],
    });
    assert_eq!(answer(&mut p, order)["entity"], "query:ability");
}

fn register(p: &mut Prober, case: &Value) {
    let sets: Vec<SetSpec> = serde_json::from_value(case["sets"].clone()).expect("the sets");
    for (i, set) in sets.iter().enumerate() {
        p.register_set(i as u32, set)
            .unwrap_or_else(|e| panic!("{}: {e}", case["id"]));
    }
}
