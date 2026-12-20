//! The items new to Regulation M-D: the engine simulates every one.
//! Needs the Regulation M-D export (`data/derived/format/`, see `common`); skipped without it.
//! The battles that use them are compared with Showdown in `tests/python/test_md_items.py`.

mod common;

use std::sync::Arc;

use ninjask::Dex;

const PORTED: [&str; 8] = [
    "choiceband",
    "choicespecs",
    "assaultvest",
    "flameorb",
    "toxicorb",
    "weaknesspolicy",
    "adrenalineorb",
    "mirrorherb",
];

const STONES: [(&str, &str); 4] = [
    ("heatranite", "Heatran"),
    ("latiasite", "Latias"),
    ("latiosite", "Latios"),
    ("tatsugirinite", "Tatsugiri"),
];

fn dex() -> Option<Arc<Dex>> {
    let json = common::format_export("gen9championsvgc2026regmd")?;
    Some(Arc::new(
        Dex::from_json(&json).expect("the format export loads"),
    ))
}

fn holder(species: &str, item: &str) -> String {
    format!("{species}||{item}|noability|protect|Adamant|||||50|")
}

fn problems(dex: &Dex, packed: &str) -> Vec<String> {
    ninjask::dex::support::team_problems(dex, packed).expect("the team parses")
}

#[test]
fn the_ported_items_are_supported() {
    let Some(dex) = dex() else { return };
    for item in PORTED {
        let found = problems(&dex, &holder("Garchomp", item));
        assert!(found.is_empty(), "{item}: {found:?}");
    }
}

#[test]
fn the_new_mega_stones_are_data_driven_items() {
    let Some(dex) = dex() else { return };
    for (item, species) in STONES {
        let found = problems(&dex, &holder(species, item));
        let own = format!("item {item}");
        assert!(
            !found.iter().any(|p| p.contains(&own)),
            "{item} is reported unsupported: {found:?}"
        );
    }
}

#[test]
fn no_item_of_the_format_is_reported_unsupported() {
    let Some(dex) = dex() else { return };
    for item in &dex.items {
        let found = problems(&dex, &holder("Garchomp", &item.id));
        let own = format!("item {}", item.id);
        assert!(
            !found.iter().any(|p| p.contains(&own)),
            "{} is reported unsupported: {found:?}",
            item.id
        );
    }
}
