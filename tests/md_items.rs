//! The items new to Regulation M-D: which the engine simulates, which it reports unsupported.
//! Needs the Regulation M-D export (`data/derived/format/`, see `common`); skipped without it.
//! The battles that use them are compared with Showdown in `tests/python/test_md_items.py`.

mod common;

use std::sync::Arc;

use ninjask::Dex;

const PORTED: [&str; 7] = [
    "choiceband",
    "choicespecs",
    "assaultvest",
    "flameorb",
    "toxicorb",
    "weaknesspolicy",
    "adrenalineorb",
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
    format!("{species}||{item}|noability|protect,tackle|Adamant|||||50|")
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
fn mirror_herb_is_reported_unsupported() {
    let Some(dex) = dex() else { return };
    let found = problems(&dex, &holder("Garchomp", "mirrorherb"));
    assert!(
        found.iter().any(|p| p.contains("item mirrorherb")),
        "{found:?}"
    );
}
