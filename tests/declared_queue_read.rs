//! The `queue_read` note of a `move_outcome` answer against the pinned probe's own note (Areneon's `observationOf`).
//!
//! `tests/fixtures/declared/outcome.jsonl` (the 551 history variants of the `probe-outcome/1` builder) and
//! `tests/fixtures/declared/queue_read.jsonl` (the same builder's queries with the asked Pokémon holding a Zoom Lens, whose accuracy
//! modifier reads the queue) carry, per case, `queue_read`: what the pinned probe observed of its own run (true when a before-move
//! or move-step handler or the engine touched the action queue after the branch was queued, false when not, null when the probe
//! leaves no note: it did not answer, or ended before the queue was set up). The layer's wire frame must say the same next to every
//! answer it gives, and the answer without the note must stay the bytes it was. Needs the format export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::declared::{wire, Prober, SetSpec};
use ninjask::Dex;
use serde_json::{json, Value};

struct Case {
    id: String,
    sets: Vec<SetSpec>,
    query: Value,
    expected: Value,
    queue_read: Value,
}

fn cases(file: &str) -> Vec<Case> {
    let path = format!(
        "{}/tests/fixtures/declared/{file}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(path)
        .expect("the case file")
        .lines()
        .map(|line| {
            let v: Value = serde_json::from_str(line).expect("a case is JSON");
            Case {
                id: v["id"].as_str().unwrap().to_string(),
                sets: serde_json::from_value(v["sets"].clone()).expect("the sets"),
                query: v["query"].clone(),
                expected: v["expected"].clone(),
                queue_read: v["queue_read"].clone(),
            }
        })
        .collect()
}

/// The frame's result for the case, as the process serves it.
fn served(p: &mut Prober, case: &Case) -> Value {
    for (i, set) in case.sets.iter().enumerate() {
        p.register_set(i as u32, set)
            .unwrap_or_else(|e| panic!("{}: {e}", case.id));
    }
    let frame = json!({"op": "batch", "queries": [case.query]});
    let out: Value =
        serde_json::from_slice(&wire::serve(p, frame.to_string().as_bytes())).expect("a response");
    out["results"][0].clone()
}

#[derive(Default, Debug)]
struct Tally {
    read: usize,
    not_read: usize,
    none: usize,
    abstained: usize,
}

fn check(file: &str, p: &mut Prober) -> (Tally, Vec<String>) {
    let mut tally = Tally::default();
    let mut wrong: Vec<String> = Vec::new();
    for case in cases(file) {
        let mut got = served(p, &case);
        if got["kind"] == "abstain" {
            // Where the probe refuses, the layer must not answer (the converse is the layer's routing: it may abstain on an answer).
            tally.abstained += 1;
            continue;
        }
        assert_ne!(case.expected["kind"], "abstain", "{}: {got}", case.id);
        let note = got.as_object_mut().unwrap().remove("queue_read");
        // The note never changes the answer's bytes.
        if got != case.expected {
            wrong.push(format!("{}: the answer moved: {got}", case.id));
            continue;
        }
        let same = match (&note, &case.queue_read) {
            (None, Value::Null) => true,
            (Some(a), b) => a == b,
            _ => false,
        };
        match &case.queue_read {
            Value::Bool(true) => tally.read += 1,
            Value::Bool(false) => tally.not_read += 1,
            _ => tally.none += 1,
        }
        if !same {
            let asked = case.query["asked"].as_u64().unwrap() as usize;
            wrong.push(format!(
                "{} move={} native={:?} probe={}",
                case.id, case.query["actions"][asked]["move"], note, case.queue_read
            ));
        }
    }
    (tally, wrong)
}

#[test]
fn every_answered_case_carries_the_probes_queue_read() {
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
    let mut all_wrong: Vec<String> = Vec::new();
    for file in ["outcome.jsonl", "queue_read.jsonl"] {
        let (tally, wrong) = check(file, &mut p);
        eprintln!("{file}: {tally:?}, {} differences", wrong.len());
        // Both notes are exercised (a handler's read, an ordinary move, a Mega, a switch target, an accuracy-step read are in the
        // corpus: `queue_read_covers_the_cases_the_ticket_names`).
        assert!(tally.read > 0 && tally.not_read > 0, "{file}: {tally:?}");
        // Exact: the layer abstaining on more of the probe's answers (or fewer) is a deliberate change that edits these.
        let abstained = if file == "outcome.jsonl" { 131 } else { 84 };
        assert_eq!(tally.abstained, abstained, "{file}: {tally:?}");
        all_wrong.extend(wrong);
    }
    assert!(
        all_wrong.is_empty(),
        "{} differences:\n{}",
        all_wrong.len(),
        all_wrong
            .iter()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The corpus holds each situation the note must separate, with the note the probe made.
#[test]
fn queue_read_covers_the_cases_the_ticket_names() {
    let mut seen: std::collections::BTreeSet<String> = Default::default();
    for file in ["outcome.jsonl", "queue_read.jsonl"] {
        for case in cases(file) {
            let Value::Bool(read) = case.queue_read else {
                continue;
            };
            let actions = case.query["actions"].as_array().unwrap();
            let asked = case.query["asked"].as_u64().unwrap() as usize;
            let mv = actions[asked]["move"].as_str().unwrap_or("");
            let mut kinds: Vec<&str> = Vec::new();
            if actions.iter().any(|a| a["mega"] == true) {
                kinds.push("mega");
            }
            if actions.iter().any(|a| a["move"].is_null()) {
                kinds.push("switch");
            }
            if case.id.starts_with("zoomlens:") {
                kinds.push("accuracy");
            }
            if mv == "suckerpunch" {
                kinds.push("handler");
            }
            if kinds.is_empty() {
                kinds.push("plain");
            }
            for kind in kinds {
                seen.insert(format!("{kind}:{read}"));
            }
        }
    }
    for want in [
        "plain:false",
        "mega:false",
        "mega:true",
        "switch:false",
        "switch:true",
        "handler:true",
        "accuracy:false",
        "accuracy:true",
    ] {
        assert!(seen.contains(want), "no case {want}: {seen:?}");
    }
}
