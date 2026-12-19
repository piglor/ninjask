//! The typed refusal of a team that holds an item the engine does not simulate (Mirror Herb): every way
//! to start a battle from teams refuses it with the prefix that marks a refusal (`is_unported_refusal`),
//! like the refusal of an ability. Needs the Regulation M-D export (`data/derived/format/`, see
//! `common`); skipped without it.

mod common;

use std::sync::Arc;

use ninjask::batch::Batch;
use ninjask::dex::team::{
    is_unported_refusal, parse_packed, refuse_abilities, refuse_items, refuse_unported,
    UNPORTED_REFUSAL_PREFIX,
};
use ninjask::rng::Rng;
use ninjask::{Battle, Dex};

const HOLDER: &str = "Garchomp||mirrorherb|noability|protect|Adamant||||||50|";
const PLAIN: &str = "Garchomp||sitrusberry|noability|protect|Adamant||||||50|";
const OTHER: &str = "Dondozo||sitrusberry|unaware|protect|Adamant||||||50|";

fn dex() -> Option<Arc<Dex>> {
    let json = common::format_export("gen9championsvgc2026regmd")?;
    Some(Arc::new(
        Dex::from_json(&json).expect("the format export loads"),
    ))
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

#[test]
fn the_machinery_refuses_an_item_by_id_and_names_the_species() {
    let Some(dex) = dex() else { return };
    let team = sets(&dex, &format!("{OTHER}]{HOLDER}"));
    let err = refuse_items(&dex, &team, &["mirrorherb"]).unwrap_err();
    assert_refused(&err);
    assert!(err.starts_with(UNPORTED_REFUSAL_PREFIX), "{err}");
    // Another item, one no set holds, and an id the format lacks refuse nothing.
    assert_eq!(refuse_items(&dex, &team, &["leftovers", "no-such"]), Ok(()));
    assert_eq!(refuse_items(&dex, &team, &[]), Ok(()));
    let plain = sets(&dex, &format!("{OTHER}]{PLAIN}"));
    assert_eq!(refuse_items(&dex, &plain, &["mirrorherb"]), Ok(()));
    // An ability refusal and an item refusal are told apart by the text, not by the prefix.
    let ability = refuse_abilities(&dex, &team, &["unaware"]).unwrap_err();
    assert!(ability.contains("unsupported ability unaware"), "{ability}");
    assert!(is_unported_refusal(&ability));
    assert!(!is_unported_refusal("unknown item mirrorherb"));
}
