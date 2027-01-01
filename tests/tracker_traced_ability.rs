//! Trace shows two abilities: the copied one on the Pokémon that traced it, and the same one on the
//! Pokémon it was copied from. Needs the format export (`data/derived/format/`, see `common`);
//! skipped without it.

mod common;

use std::sync::Arc;

use ninjask::tracker::Tracker;
use ninjask::Dex;

const LOG: &[&str] = &[
    "|player|p1|Player 1|",
    "|player|p2|Player 2|",
    "|gametype|doubles",
    "|switch|p1a: Gardevoir|Gardevoir, L50, F|147/147",
    "|switch|p1b: Grafaiai|Grafaiai, L50, M|142/142",
    "|switch|p2a: Terrakion|Terrakion, L50|100/100",
    "|switch|p2b: Mamoswine|Mamoswine, L50, M|100/100",
    "|-ability|p1a: Gardevoir|Thick Fat|Trace|[from] ability: Trace|[of] p2b: Mamoswine",
];

#[test]
fn trace_shows_the_ability_of_the_pokemon_it_copied() {
    let Some(json) = common::format_export("gen9championsvgc2026regmd") else {
        return;
    };
    let dex = Arc::new(Dex::from_json(&json).expect("the format export loads"));
    let mut t = Tracker::new(dex.clone(), 0);
    for l in LOG {
        t.feed(l);
    }
    let thick_fat = dex.ability_id("Thick Fat");
    assert!(thick_fat.is_some());
    let seen = |side: usize, name: &str| {
        let m = t.sides[side].mons.iter().find(|m| &*m.name == name);
        let m = m.unwrap();
        (m.ability, m.base_ability)
    };
    assert_eq!(
        seen(0, "Gardevoir"),
        (thick_fat, dex.ability_id("Trace")),
        "the one that traced goes back to Trace"
    );
    assert_eq!(seen(1, "Mamoswine"), (thick_fat, None));
    assert_eq!(seen(1, "Terrakion"), (None, None), "no other is shown");
}
