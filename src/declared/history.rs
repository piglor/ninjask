//! The declared history of a `move_outcome` query: the facts of Areneon's `mechanics-history` that this layer declares on the
//! scenario battle, each through the engine's own field (`declareHistory`). A fact it does not declare (a volatile, a pending slot
//! condition, an attacker) is an abstention, never read without it.
//!
//! The caller resolves the unknown facts (two ends rule): the history here has one value for every fact.

use crate::battle::Battle;
use crate::dex::types::*;
use crate::dex::Dex;

use super::outcome::Abstain;
use super::spec::{Facts, History};

fn abstain(entity: &str, why: &'static str) -> Abstain {
    Abstain::new(entity, why)
}

/// A counter that must fit the engine's field.
fn small<T: TryFrom<u32>>(n: u32, entity: &str) -> Result<T, Abstain> {
    T::try_from(n).map_err(|_| abstain(entity, "the declared count is out of the engine's range"))
}

/// An engine move under exactly that id (the reference refuses any other).
fn move_of(dex: &Dex, id: &str) -> Result<MoveId, Abstain> {
    dex.move_id(id)
        .filter(|&m| dex.mv(m).id == id)
        .ok_or_else(|| abstain(&format!("move:{id}"), "the move is not an engine move"))
}

/// Declare `history` on `b`. Absolute: every declared value is written, nothing else is touched.
pub(super) fn apply_history(dex: &Dex, b: &mut Battle, history: &History) -> Result<(), Abstain> {
    if let Some(turn) = history.turn {
        b.turn = turn;
    }
    if history.sides.len() > 2 {
        return Err(abstain(
            "history:sides",
            "a history names more than two sides",
        ));
    }
    for (index, entry) in history.sides.iter().enumerate() {
        if let Some(n) = entry.total_fainted {
            b.sides[index].total_fainted = small(n, "history:total_fainted")?;
        }
        if entry.pending_slots.as_ref().is_some_and(|l| !l.is_empty()) {
            return Err(abstain(
                "history:pending_slots",
                "a pending slot condition is not declared",
            ));
        }
    }
    match &history.field_last_move {
        None => {}
        Some(None) => b.turn_state.last_move = None,
        Some(Some(id)) => b.turn_state.last_move = Some(move_of(dex, id)?),
    }
    for c in &history.combatants {
        if c.side > 1 || c.position >= b.sides[c.side].mons.len() {
            return Err(abstain(
                "history:combatant",
                "the history names a Pokemon the scenario does not have",
            ));
        }
        declare_facts(dex, b, (c.side, c.position), &c.facts)?;
    }
    Ok(())
}

fn declare_facts(
    dex: &Dex,
    b: &mut Battle,
    r: crate::battle::MonRef,
    f: &Facts,
) -> Result<(), Abstain> {
    // The facts this layer does not declare, before anything is written.
    if f.volatiles.as_ref().is_some_and(|v| !v.is_empty()) {
        return Err(abstain(
            "history:volatiles",
            "a declared volatile is not declared",
        ));
    }
    if f.attacked_by.as_ref().is_some_and(|v| !v.is_empty()) {
        return Err(abstain(
            "history:attacked_by",
            "a declared attacker is not declared",
        ));
    }
    let last_item = match &f.last_item {
        None => None,
        Some(None) => Some(None),
        Some(Some(id)) => Some(Some(
            dex.item_id(id)
                .filter(|&i| dex.item(i).id == *id)
                .ok_or_else(|| abstain(&format!("item:{id}"), "the item is not an engine item"))?,
        )),
    };
    let last_move = match &f.last_move {
        None => None,
        Some(None) => Some(None),
        Some(Some(id)) => Some(Some(move_of(dex, id)?)),
    };
    let used: Option<Vec<MoveId>> = match &f.moves_used {
        None => None,
        Some(ids) => {
            let mut out = Vec::with_capacity(ids.len());
            for id in ids {
                let m = move_of(dex, id)?;
                if !b.mon(r).moves.iter().any(|slot| slot.id == m) {
                    return Err(abstain(
                        &format!("move:{id}"),
                        "a declared used move is not a move of the Pokemon",
                    ));
                }
                out.push(m);
            }
            Some(out)
        }
    };
    let move_actions: Option<u16> = f
        .move_actions
        .map(|n| small(n, "history:move_actions"))
        .transpose()?;
    let times_attacked: Option<u16> = f
        .times_attacked
        .map(|n| small(n, "history:times_attacked"))
        .transpose()?;
    let stall: Option<u16> = f
        .stall_counter
        .map(|n| small(n, "history:stall_counter"))
        .transpose()?;

    let m = b.mon_mut(r);
    if let Some(n) = move_actions {
        m.active_move_actions = n;
    }
    // The stall condition at the engine's own counter, with one turn of it left; 0 is no condition.
    if let Some(counter) = stall {
        m.vol.stall_counter = counter;
        m.vol.stall_duration = if counter == 0 { 0 } else { 1 };
    }
    if let Some(n) = times_attacked {
        m.times_attacked = n;
    }
    if let Some(hurt) = f.hurt_this_turn {
        m.hurt_this_turn = if hurt { Some(1) } else { None };
    }
    if f.attacked_by.is_some() {
        m.attacked_by.clear();
    }
    // The engine's `moveLastTurnResult` is false for a failed action and true otherwise.
    if let Some(failed) = f.last_move_failed {
        m.move_last_turn_result = Some(!failed);
    }
    if let Some(v) = f.stats_raised_this_turn {
        m.stats_raised_this_turn = v;
    }
    if let Some(v) = f.stats_lowered_this_turn {
        m.stats_lowered_this_turn = v;
    }
    if let Some(v) = f.ate_berry {
        m.ate_berry = v;
    }
    if let Some(item) = last_item {
        m.last_item = item;
    }
    if let Some(used) = used {
        for slot in m.moves.iter_mut() {
            slot.used = used.contains(&slot.id);
        }
    }
    if let Some(last) = last_move {
        m.last_move = last;
        // `lastMoveUsed` is not declared: the type of the last move stands in for it (as in the projection).
        m.last_move_used_type = last.map(|id| dex.mv(id).type_);
    }
    Ok(())
}
