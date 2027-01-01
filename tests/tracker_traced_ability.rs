//! Trace shows two abilities: the copied one on the Pokémon that traced it, and the same one on the
//! Pokémon it was copied from. Needs the format export (`data/derived/format/`, see `common`);
//! skipped without it.

mod common;

use std::sync::Arc;

use ninjask::dex::types::AbilityId;
use ninjask::tracker::Tracker;
use ninjask::Dex;

const START: &[&str] = &[
    "|player|p1|Player 1|",
    "|player|p2|Player 2|",
    "|gametype|doubles",
    "|switch|p1a: Gardevoir|Gardevoir, L50, F|147/147",
    "|switch|p1b: Grafaiai|Grafaiai, L50, M|142/142",
    "|switch|p2a: Terrakion|Terrakion, L50|100/100",
    "|switch|p2b: Mamoswine|Mamoswine, L50, M|100/100",
];
const TRACED: &str =
    "|-ability|p1a: Gardevoir|Thick Fat|Trace|[from] ability: Trace|[of] p2b: Mamoswine";

/// A Pokémon's ability, and the one it goes back to.
type Seen = (Option<AbilityId>, Option<AbilityId>);

fn seen(dex: &Arc<Dex>, seat: usize, lines: &[&str]) -> impl Fn(usize, &str) -> Seen {
    let mut t = Tracker::new(dex.clone(), seat);
    for l in START.iter().chain(lines) {
        t.feed(l);
    }
    move |side, name| {
        let m = t.sides[side].mons.iter().find(|m| &*m.name == name);
        let m = m.unwrap();
        (m.ability, m.base_ability)
    }
}

/// Once as the player whose Pokémon traced, once as the player whose own Pokémon was copied.
#[test]
fn trace_shows_the_ability_of_the_pokemon_it_copied() {
    let Some(json) = common::format_export("gen9championsvgc2026regmd") else {
        return;
    };
    let dex = Arc::new(Dex::from_json(&json).expect("the format export loads"));
    let (thick_fat, trace) = (dex.ability_id("Thick Fat"), dex.ability_id("Trace"));
    assert!(thick_fat.is_some() && trace.is_some());
    for seat in 0..2 {
        let after = seen(&dex, seat, &[TRACED]);
        assert_eq!(after(0, "Gardevoir"), (thick_fat, trace), "seat {seat}");
        assert_eq!(after(1, "Mamoswine"), (thick_fat, None), "seat {seat}");
        assert_eq!(after(1, "Terrakion"), (None, None), "seat {seat}");
    }
}

/// What is known already stays: the copied Pokémon's ability had come from another, and it still
/// goes back to its own.
#[test]
fn a_trace_changes_nothing_known_of_the_pokemon_it_copied() {
    let Some(json) = common::format_export("gen9championsvgc2026regmd") else {
        return;
    };
    let dex = Arc::new(Dex::from_json(&json).expect("the format export loads"));
    let given = "|-ability|p2b: Mamoswine|Thick Fat|Oblivious|[from] move: Skill Swap";
    for seat in 0..2 {
        let before = seen(&dex, seat, &[given]);
        let after = seen(&dex, seat, &[given, TRACED]);
        assert_eq!(
            before(1, "Mamoswine"),
            (dex.ability_id("Thick Fat"), dex.ability_id("Oblivious"))
        );
        assert_eq!(after(1, "Mamoswine"), before(1, "Mamoswine"), "seat {seat}");
    }
}
