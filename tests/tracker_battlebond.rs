//! Battle Bond's once-per-battle flag in the tracker: the public `-activate` line sets it on the
//! Pokémon, own side or foe, and the tracker's projection carries it. Needs the format export
//! (`data/derived/format/`, see `common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::tracker::Tracker;
use ninjask::world::{Assumptions, World};
use ninjask::Dex;

const LOG: &[&str] = &[
    "|player|p1|Player 1|",
    "|player|p2|Player 2|",
    "|gametype|doubles",
    "|switch|p1a: Greninja|Greninja, L50, M|100/100",
    "|switch|p1b: Snorlax|Snorlax, L50, M|100/100",
    "|switch|p2a: Greninja|Greninja, L50, M|100/100",
    "|switch|p2b: Whimsicott|Whimsicott, L50, M|100/100",
    "|turn|1",
    "|move|p1a: Greninja|Aerial Ace|p2b: Whimsicott",
    "|-damage|p2b: Whimsicott|0 fnt",
    "|faint|p2b: Whimsicott",
    "|-ability|p1a: Greninja|Battle Bond|boost",
    "|-boost|p1a: Greninja|atk|1",
    "|-boost|p1a: Greninja|spa|1",
    "|-boost|p1a: Greninja|spe|1",
    "|-activate|p1a: Greninja|ability: Battle Bond",
    "|move|p2a: Greninja|Aerial Ace|p1b: Snorlax",
    "|-damage|p1b: Snorlax|0 fnt",
    "|faint|p1b: Snorlax",
    "|-ability|p2a: Greninja|Battle Bond|boost",
    "|-boost|p2a: Greninja|atk|1",
    "|-boost|p2a: Greninja|spa|1",
    "|-boost|p2a: Greninja|spe|1",
    "|-activate|p2a: Greninja|ability: Battle Bond",
];

#[test]
fn the_activation_line_marks_the_holder_and_the_projection_carries_it() {
    let Some(json) = common::format_export("gen9championsvgc2026regmd") else {
        return;
    };
    let dex = Arc::new(Dex::from_json(&json).expect("the format export loads"));
    let mut t = Tracker::new(dex, 0);
    for l in LOG {
        t.feed(l);
    }
    for s in 0..2 {
        let m = t.sides[s]
            .mons
            .iter()
            .find(|m| &*m.name == "Greninja")
            .unwrap();
        assert!(m.bond_triggered, "side {s}");
    }
    let state = t.to_json();
    let flags: Vec<bool> = (0..2)
        .map(|s| {
            let mons = state["sides"][s]["pokemon"].as_array().unwrap();
            let g = mons.iter().find(|m| m["name"] == "Greninja").unwrap();
            g["bondTriggered"].as_bool().unwrap_or(false)
        })
        .collect();
    assert_eq!(flags, [true, true], "{state}");
}

#[test]
fn a_benched_greninja_bond_that_triggered_is_rebuilt_spent() {
    let Some(json) = common::format_export("gen9championsvgc2026regmd") else {
        return;
    };
    let dex = Arc::new(Dex::from_json(&json).expect("the format export loads"));
    let mut t = Tracker::new(dex, 0);
    for l in LOG {
        t.feed(l);
    }
    for l in [
        "|upkeep",
        "|turn|2",
        "|switch|p2a: Umbreon|Umbreon, L50, M|100/100",
    ] {
        t.feed(l);
    }
    let b = World::from_view(&t, &Assumptions::default()).expect("the view builds a world");
    let m = b.sides[1]
        .mons
        .iter()
        .find(|m| &*m.name == "Greninja")
        .expect("the foe's Greninja is in the world");
    assert!(!m.is_active, "it is benched");
    assert!(m.bond_triggered);
}
