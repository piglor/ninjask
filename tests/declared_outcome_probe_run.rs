//! A probe run reads the asked move as the pinned probe builds it (Areneon #1656, under #1539).
//!
//! `tests/fixtures/declared/outcome_probe_run.jsonl` holds the 14 `move_outcome` queries of the train-v1 native-probe campaign (fork 0f453037,
//! Showdown 27c735b6, Areneon run 49025940883) that the layer answered differently from the pinned probe, in the form of `outcome.jsonl` with
//! the probe's `queue_read` note beside the answer. The data is synthetic Reg M-C.
//!
//! - `prankster-terrain` (10): a Mega Banette (Prankster) asks Encore or Swagger of a grounded target in Psychic Terrain. The probe builds the
//!   asked move fresh at its dex priority (0), so the terrain lets it through; the layer added Prankster's +1 and answered `fails`.
//! - `zoomlens-toxic` (4): Toxic from a Poison type with a Zoom Lens holder. `hitStepAccuracy` runs `ModifyAccuracy` (Zoom Lens reads the
//!   queue) before the Toxic bypass; the layer returned at the bypass and noted no queue read.
//!
//! Battle play is not a probe run: `getActionSpeed` writes the boosted priority into the move, so Prankster still counts for Psychic
//! Terrain and Quick Guard there (the last two tests). Needs the format export (`common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::battle::log::Viewer;
use ninjask::declared::{wire, Prober, SetSpec};
use ninjask::state::Terrain;
use ninjask::{Battle, Dex};
use serde_json::{json, Value};

fn dex() -> Option<Arc<Dex>> {
    let json = common::format_export("gen9championsvgc2026regmc")?;
    Some(Arc::new(
        Dex::from_json(&json).expect("the format export loads"),
    ))
}

#[test]
fn the_layer_equals_the_probe_in_answer_and_queue_read() {
    equals_the_probe("outcome_probe_run.jsonl", 14);
}

/// Armor Tail and Queenly Majesty test `move.priority > 0.1` of the asked move (`onFoeTryMove`, `data/abilities.ts`), which the probe
/// builds fresh: a Prankster Encore passes them there (`run_try_move` added Prankster's +1). The queries are `prankster-terrain:0`
/// with Psychic Terrain off and the target's side held by the ability's holder; the control is the same query without Prankster (it
/// passed before the fix). Dazzling is the same `PriorityBlock` kind but is not in the Reg M-C dex, so neither a probe query nor a
/// battle can hold it. A Quick Guard cannot be set up in a probe run (the query has no
/// side condition for it), so only the battle-mode guard pins that edge.
#[test]
fn a_priority_blocking_ability_does_not_see_pranksters_boost_in_a_probe_run() {
    equals_the_probe("outcome_probe_run_priority_block.jsonl", 4);
}

fn equals_the_probe(file: &str, count: usize) {
    let Some(dex) = dex() else {
        assert!(
            std::env::var_os("NINJASK_REQUIRE_EXPORT").is_none(),
            "NINJASK_REQUIRE_EXPORT is set but there is no format export"
        );
        return;
    };
    let mut p = Prober::new(dex);
    let path = format!(
        "{}/tests/fixtures/declared/{file}",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).expect("the case file");
    let mut wrong: Vec<String> = Vec::new();
    let mut n = 0;
    for line in text.lines() {
        let v: Value = serde_json::from_str(line).expect("a case is JSON");
        let id = v["id"].as_str().unwrap().to_string();
        let sets: Vec<SetSpec> = serde_json::from_value(v["sets"].clone()).expect("the sets");
        for (i, set) in sets.iter().enumerate() {
            p.register_set(i as u32, set)
                .unwrap_or_else(|e| panic!("{id}: {e}"));
        }
        let frame = json!({"op": "batch", "queries": [v["query"].clone()]});
        let out: Value = serde_json::from_slice(&wire::serve(&mut p, frame.to_string().as_bytes()))
            .expect("a response");
        let mut got = out["results"][0].clone();
        let note = got.as_object_mut().unwrap().remove("queue_read");
        if got != v["expected"] {
            wrong.push(format!("{id}: answer native={got} probe={}", v["expected"]));
        }
        if note.as_ref() != Some(&v["queue_read"]) {
            wrong.push(format!(
                "{id}: queue_read native={note:?} probe={}",
                v["queue_read"]
            ));
        }
        n += 1;
    }
    assert_eq!(n, count, "the fixture changed size");
    assert!(
        wrong.is_empty(),
        "{} differences:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

fn mon(species: &str, ability: &str, moves: &[&str], gender: &str) -> String {
    format!(
        "{species}|||{ability}|{}|Hardy||{gender}|||50|",
        moves.join(",")
    )
}

const IDLE: [&str; 4] = ["Teatime", "BodySlam", "Protect", "Detect"];

fn team(mons: &[String]) -> String {
    let mut all: Vec<String> = mons.to_vec();
    all.push(mon("Slowbro", "oblivious", &IDLE, "M"));
    all.push(mon("Pikachu", "static", &IDLE, "M"));
    all.join("]")
}

/// Turn one of a battle in which p1a uses Encore (a Status move) on p2a, p2b doing `p2b_move` (its first move).
fn encore_turn(
    dex: &Arc<Dex>,
    user_ability: &str,
    p2a_ability: &str,
    p2b_move: &str,
    terrain: bool,
) -> Vec<String> {
    let a = team(&[
        mon(
            "Whimsicott",
            user_ability,
            &["Encore", "BodySlam", "Protect", "Detect"],
            "M",
        ),
        mon("Clefable", "magicguard", &IDLE, "F"),
    ]);
    let b = team(&[
        mon("Snorlax", p2a_ability, &IDLE, "M"),
        mon("Clefable", "magicguard", &[p2b_move, "BodySlam"], "F"),
    ]);
    let mut battle = Battle::new(dex.clone(), [&a, &b], ["p1", "p2"], 7).unwrap();
    battle.choose(0, "team 1234").unwrap();
    battle.choose(1, "team 1234").unwrap();
    if terrain {
        battle.field.terrain = Some(Terrain::Psychic);
        battle.field.terrain_turns = 5;
    }
    battle.choose(0, "move 1 1, move 1").unwrap();
    battle.choose(1, "move 1, move 1").unwrap();
    battle.log_lines(Viewer::Omniscient, 0)
}

fn has(log: &[String], needle: &str) -> bool {
    log.iter().any(|l| l.contains(needle))
}

/// Battle play: Prankster's +1 makes Encore a priority move, and Psychic Terrain stops it on a grounded target.
#[test]
fn battle_play_still_blocks_a_prankster_encore_under_psychic_terrain() {
    let Some(dex) = dex() else {
        return;
    };
    let log = encore_turn(&dex, "prankster", "thickfat", "Teatime", true);
    assert!(
        has(&log, "|-activate|p2a: Snorlax|move: Psychic Terrain"),
        "{log:#?}"
    );
    // The controls: no Prankster (Encore stays at priority 0), and no terrain.
    let log = encore_turn(&dex, "chlorophyll", "thickfat", "Teatime", true);
    assert!(!has(&log, "move: Psychic Terrain"), "{log:#?}");
    let log = encore_turn(&dex, "prankster", "thickfat", "Teatime", false);
    assert!(!has(&log, "move: Psychic Terrain"), "{log:#?}");
}

/// Battle play: a Prankster Encore at the Pokémon next to a Quick Guard user is stopped by Quick Guard.
#[test]
fn battle_play_still_blocks_a_prankster_encore_with_quick_guard() {
    let Some(dex) = dex() else {
        return;
    };
    let log = encore_turn(&dex, "prankster", "thickfat", "QuickGuard", false);
    assert!(
        has(&log, "|-activate|p2a: Snorlax|move: Quick Guard"),
        "{log:#?}"
    );
    let log = encore_turn(&dex, "chlorophyll", "thickfat", "QuickGuard", false);
    assert!(
        !has(&log, "|-activate|p2a: Snorlax|move: Quick Guard"),
        "{log:#?}"
    );
}

/// Battle play: Armor Tail and Queenly Majesty stop a Prankster Encore (priority 1 once boosted) aimed at their side. Dazzling, the
/// same `PriorityBlock` kind, is not in the Reg M-C dex, so neither a battle nor a probe query can hold it.
#[test]
fn battle_play_still_blocks_a_prankster_encore_against_a_priority_blocking_ability() {
    let Some(dex) = dex() else {
        return;
    };
    for (ability, name) in [
        ("armortail", "Armor Tail"),
        ("queenlymajesty", "Queenly Majesty"),
    ] {
        let needle = format!("ability: {name}");
        let log = encore_turn(&dex, "prankster", ability, "Teatime", false);
        assert!(has(&log, &needle), "{name}: {log:#?}");
        // The control: no Prankster, Encore stays at priority 0.
        let log = encore_turn(&dex, "chlorophyll", ability, "Teatime", false);
        assert!(!has(&log, &needle), "{name} control: {log:#?}");
    }
}
