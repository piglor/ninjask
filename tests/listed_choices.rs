//! `Battle::choose_listed` answers as `Battle::choose` does for the same
//! choice written out, over whole games: accepted or refused, what a refusal
//! reveals, whether the choice can be taken back, and the turn that runs.

use std::sync::Arc;

use ninjask::battle::log::Viewer;
use ninjask::battle::{Battle, Team};
use ninjask::dex::team::parse_packed;
use ninjask::rng::{Rng, Seed};
use ninjask::state::{RequestState, SlotChoice};
use ninjask::Dex;

fn fixture(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/areneon")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn same(a: &Battle, b: &Battle, what: &str) {
    assert_eq!(a.state_key(), b.state_key(), "{what}");
    for viewer in [Viewer::Side(0), Viewer::Side(1), Viewer::Omniscient] {
        assert_eq!(a.log_lines(viewer, 0), b.log_lines(viewer, 0), "{what}");
    }
    for s in 0..2 {
        assert_eq!(a.chosen_text(s), b.chosen_text(s), "{what}");
        assert_eq!(a.request_json(s), b.request_json(s), "{what}");
    }
}

#[test]
fn a_listed_choice_is_answered_as_its_text_is() {
    let dex =
        Arc::new(Dex::from_json(&fixture("dex-gen9championsvgc2026regmc-a2eddd7d.json")).unwrap());
    let teams: Vec<Team> = fixture("teams.txt")
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| Team::new(&dex, &parse_packed(&dex, l).unwrap()))
        .collect();
    let (mut decisions, mut refusals) = (0, 0);
    for game in 0..150usize {
        let pair = [
            &teams[(7 * game) % teams.len()],
            &teams[(3 * game + 1) % teams.len()],
        ];
        let rng = Seed::Fast(game as u64 + 1).rng().unwrap();
        let mut battle = Battle::from_teams_rng(dex.clone(), pair, ["p1", "p2"], rng);
        let mut policy = Rng::new(game as u64 + 77);
        for s in 0..2 {
            battle.choose(s, "default").unwrap();
        }
        while !battle.ended && battle.turn < 60 {
            for s in 0..2 {
                // A refused choice leaves the decision open.
                while !battle.ended
                    && battle.request != RequestState::TeamPreview
                    && battle.side_needs_choice(s)
                {
                    let mut listed: Vec<Vec<SlotChoice>> = Vec::new();
                    battle.for_each_player_choice(s, &mut |c| listed.push(c.to_vec()));
                    let choice = &listed[policy.random(listed.len() as u32) as usize];
                    let text = battle.choice_string(choice);
                    let mut written = battle.clone();
                    let (a, b) = (battle.choose_listed(s, choice), written.choose(s, &text));
                    let what = format!("game {game}, side {s}, {text}");
                    assert_eq!(a, b, "{what}");
                    same(&battle, &written, &what);
                    let (mut x, mut y) = (battle.clone(), written);
                    assert_eq!(x.undo_choice(s), y.undo_choice(s), "{what}");
                    same(&x, &y, &what);
                    decisions += 1;
                    refusals += usize::from(a.is_err());
                }
            }
        }
    }
    assert!(decisions > 3000, "{decisions} decisions");
    assert!(refusals > 0, "no choice was refused");
}
