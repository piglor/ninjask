//! Battle Bond (Greninja-Bond): after its holder KOs a target with a move it raises Attack, Special
//! Attack and Speed by one, once per battle. Needs the Regulation M-D export (`data/derived/format/`,
//! see `common`); skipped without it. The play itself is compared with Showdown by
//! `tests/python/test_md_battlebond.py`.

mod common;

use std::sync::Arc;

use ninjask::battle::log::Viewer;
use ninjask::{Battle, Dex};

const GRENINJA: &str = "Greninja-Bond||choiceband|battlebond|aerialace,protect|Adamant||M|||50|";
const BENCH: &str = "Snorlax||sitrusberry|thickfat|protect,recover|Careful||M|||50|]\
                     Clefable||sitrusberry|magicguard|protect,recover|Bold||F|||50|]\
                     Umbreon||sitrusberry|synchronize|protect,recover|Calm||M|||50|";
const FOE_A: &str = "Whimsicott|||prankster|teatime,detect|Hardy||M|||50|";
const FOE_B: &str = "Venusaur|||chlorophyll|teatime,detect|Hardy||M|||50|";
const SPARE: &str = "Umbreon|||synchronize|teatime,detect|Calm||M|||50|";

const BOND: &str = "|-ability|p1a: Greninja|Battle Bond|boost";
const ACTIVATE: &str = "|-activate|p1a: Greninja|ability: Battle Bond";

fn start() -> Option<Battle> {
    let json = common::format_export("gen9championsvgc2026regmd")?;
    let dex = Arc::new(Dex::from_json(&json).expect("the format export loads"));
    let t1 = format!("{GRENINJA}]{BENCH}");
    let t2 = format!("{FOE_A}]{FOE_B}]{SPARE}]{SPARE}");
    let mut b = Battle::new(dex, [t1.as_str(), t2.as_str()], ["p1", "p2"], 7)
        .expect("a Battle Bond team plays");
    b.choose(0, "team 1234").unwrap();
    b.choose(1, "team 1234").unwrap();
    Some(b)
}

fn lines(b: &Battle) -> Vec<String> {
    b.log_lines(Viewer::Omniscient, 0)
}

#[test]
fn a_ko_with_a_move_boosts_atk_spa_spe_in_showdowns_order() {
    let Some(mut b) = start() else { return };
    for _ in 0..2 {
        b.choose(0, "move 1 1, move 1").unwrap();
        b.choose(1, "move 1, move 1").unwrap();
    }
    let log = lines(&b);
    let faint = log
        .iter()
        .position(|l| l == "|faint|p2a: Whimsicott")
        .expect("the foe faints");
    assert_eq!(
        log[faint + 1..faint + 6],
        [
            BOND,
            "|-boost|p1a: Greninja|atk|1",
            "|-boost|p1a: Greninja|spa|1",
            "|-boost|p1a: Greninja|spe|1",
            ACTIVATE
        ],
        "{log:#?}"
    );
}

#[test]
fn it_triggers_once_per_battle() {
    let Some(mut b) = start() else { return };
    for _ in 0..2 {
        b.choose(0, "move 1 1, move 1").unwrap();
        b.choose(1, "move 1, move 1").unwrap();
    }
    b.choose(1, "switch 3, pass").unwrap();
    for _ in 0..2 {
        b.choose(0, "move 1 2, move 1").unwrap();
        b.choose(1, "move 1, move 1").unwrap();
    }
    let log = lines(&b);
    assert_eq!(
        log.iter().filter(|l| *l == "|faint|p2b: Venusaur").count(),
        1,
        "{log:#?}"
    );
    assert_eq!(log.iter().filter(|l| *l == ACTIVATE).count(), 1, "{log:#?}");
}
