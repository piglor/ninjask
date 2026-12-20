//! The typed refusal of a team that holds an item the engine does not simulate: every way to start a
//! battle from teams refuses it with the prefix that marks a refusal (`is_unported_refusal`), like the
//! refusal of an ability. Every item of Regulation M-D is simulated, so the machinery is tested on a
//! copy of its dex that marks Mirror Herb unsupported (it was the last one ported). Needs the
//! Regulation M-D export (`data/derived/format/`, see `common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::batch::Batch;
use ninjask::dex::team::{
    is_unported_refusal, parse_packed, refuse_abilities, refuse_unported, refuse_unsupported_items,
    UNPORTED_REFUSAL_PREFIX,
};
use ninjask::kinds::ItemKind;
use ninjask::rng::Rng;
use ninjask::{Battle, Dex};

const HOLDER: &str = "Garchomp||mirrorherb|noability|protect|Adamant||||||50|";
const PLAIN: &str = "Garchomp||sitrusberry|noability|protect|Adamant||||||50|";
const OTHER: &str = "Dondozo||sitrusberry|unaware|protect|Adamant||||||50|";

/// The Regulation M-D dex as exported.
fn md_dex() -> Option<Dex> {
    let json = common::format_export("gen9championsvgc2026regmd")?;
    Some(Dex::from_json(&json).expect("the format export loads"))
}

/// The Regulation M-D dex with Mirror Herb marked unsupported, as an item the engine does not simulate.
fn dex() -> Option<Arc<Dex>> {
    let mut dex = md_dex()?;
    let herb = dex
        .item_id("mirrorherb")
        .expect("Mirror Herb is in Regulation M-D");
    dex.item_kind[herb as usize] = ItemKind::Unsupported;
    Some(Arc::new(dex))
}

fn assert_refused(err: &str) {
    assert!(is_unported_refusal(err), "{err}");
    assert!(err.contains("unsupported item mirrorherb"), "{err}");
    assert!(err.contains("Garchomp"), "{err}");
}

fn sets(dex: &Dex, packed: &str) -> Vec<ninjask::dex::team::MonSet> {
    parse_packed(dex, packed).unwrap()
}

#[test]
fn a_mirror_herb_team_is_refused_on_either_side_by_every_start() {
    let Some(dex) = dex() else { return };
    assert_refused(&refuse_unported(&dex, &sets(&dex, HOLDER)).unwrap_err());
    assert_eq!(refuse_unported(&dex, &sets(&dex, PLAIN)), Ok(()));
    for (a, b) in [(HOLDER, OTHER), (OTHER, HOLDER)] {
        let err = Battle::new(dex.clone(), [a, b], ["p1", "p2"], 1).err();
        assert_refused(&err.unwrap());
        let (sa, sb) = (sets(&dex, a), sets(&dex, b));
        let err = Battle::from_sets(dex.clone(), [&sa, &sb], ["p1", "p2"], 1).err();
        assert_refused(&err.unwrap());
        let err = Battle::from_sets_rng(dex.clone(), [&sa, &sb], ["p1", "p2"], Rng::new(1)).err();
        assert_refused(&err.unwrap());
        let mut batch = Batch::new(dex.clone(), 1);
        assert_refused(&batch.reset(0, [a, b], 1).unwrap_err());
        // A refused team is not kept: the next reset is refused again, and a plain pair still plays.
        assert_refused(&batch.reset(0, [a, b], 2).unwrap_err());
        assert!(batch.reset(0, [PLAIN, OTHER], 3).is_ok());
    }
    assert!(Battle::new(dex, [PLAIN, OTHER], ["p1", "p2"], 1).is_ok());
}

/// The ids of the items the dex marks unsupported.
fn unsupported_items(dex: &Dex) -> Vec<String> {
    (0..dex.items.len())
        .filter(|&i| matches!(dex.item_kind[i], ItemKind::Unsupported))
        .map(|i| dex.items[i].id.clone())
        .collect()
}

/// A team of two with a Garchomp that holds `item`.
fn holding(item: &str) -> String {
    format!("{OTHER}]Garchomp||{item}|noability|protect|Adamant||||||50|")
}

#[test]
fn every_unsupported_item_of_the_dex_is_refused_and_no_other() {
    let Some(dex) = dex() else { return };
    let unsupported = unsupported_items(&dex);
    assert!(unsupported.iter().any(|id| id == "mirrorherb"));
    for item in &dex.items {
        let packed = holding(&item.id);
        let refused = refuse_unsupported_items(&dex, &sets(&dex, &packed));
        if unsupported.contains(&item.id) {
            let err = refused.unwrap_err();
            assert!(is_unported_refusal(&err), "{err}");
            let named = format!("unsupported item {} (Garchomp)", item.id);
            assert!(err.contains(&named), "{err}");
            let started = Battle::new(dex.clone(), [PLAIN, &packed], ["p1", "p2"], 1);
            assert!(started.is_err(), "{}", item.id);
        } else {
            assert_eq!(refused, Ok(()), "{}", item.id);
        }
    }
}

/// The items the owner chose to route to Showdown. Any other unsupported item of the format is a hole
/// in the engine: a team that holds it is refused too, but it should be ported or chosen here. None:
/// Mirror Herb, the last one, is simulated.
const ROUTED_ITEMS: [&str; 0] = [];

#[test]
fn no_item_of_the_format_is_unsupported_apart_from_the_routed_ones() {
    let Some(dex) = md_dex() else { return };
    let others: Vec<String> = unsupported_items(&dex)
        .into_iter()
        .filter(|id| !ROUTED_ITEMS.contains(&id.as_str()))
        .collect();
    assert!(
        others.is_empty(),
        "unsupported items not chosen to route: {others:?}"
    );
}

#[test]
fn a_mirror_herb_team_starts_on_the_exported_dex() {
    let Some(dex) = md_dex() else { return };
    let dex = Arc::new(dex);
    assert_eq!(refuse_unported(&dex, &sets(&dex, HOLDER)), Ok(()));
    for (a, b) in [(HOLDER, OTHER), (OTHER, HOLDER)] {
        assert!(Battle::new(dex.clone(), [a, b], ["p1", "p2"], 1).is_ok());
        let mut batch = Batch::new(dex.clone(), 1);
        assert!(batch.reset(0, [a, b], 1).is_ok());
    }
}

#[test]
fn the_machinery_tells_an_ability_refusal_from_an_item_refusal_by_the_text() {
    let Some(dex) = dex() else { return };
    let team = sets(&dex, &format!("{OTHER}]{HOLDER}"));
    let err = refuse_unsupported_items(&dex, &team).unwrap_err();
    assert_refused(&err);
    assert!(err.starts_with(UNPORTED_REFUSAL_PREFIX), "{err}");
    let plain = sets(&dex, &format!("{OTHER}]{PLAIN}"));
    assert_eq!(refuse_unsupported_items(&dex, &plain), Ok(()));
    let ability = refuse_abilities(&dex, &team, &["unaware"]).unwrap_err();
    assert!(ability.contains("unsupported ability unaware"), "{ability}");
    assert!(is_unported_refusal(&ability));
    assert!(!is_unported_refusal("unknown item mirrorherb"));
}
