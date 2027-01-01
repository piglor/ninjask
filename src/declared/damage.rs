//! The `damage` query: two 16-roll vectors, the crit rule, the defender's HP and the KO counts.

use crate::battle::{Battle, MonRef, ProbeHit, ProbeMode, ProbeRun};
use crate::calc::CritRule;
use crate::dex::types::*;
use crate::dex::Move;

use super::outcome::{Abstain, Answer, CritChance, Ko, Outcome, Reason};
use super::scenario::{
    declare_ability, declare_field, declare_hp, declare_status, evolve, restore_stages_and_item,
};
use super::spec::{Combatant, FieldState};
use super::Prober;

const ATTACKER: MonRef = (0, 0);
const DEFENDER: MonRef = (1, 0);

/// The field in which a declared status is given.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StatusIn {
    /// What the abilities of the Pokémon declared so far have set, as the reference probe has it. It can refuse the status
    /// (sleep in the Electric Terrain of a Mega Evolution), and then does so by which Pokémon is declared first.
    FieldOfAbilities,
    /// None: the status was seen, so nothing that is up now kept it away. The declared field comes after it.
    NoField,
}

/// Who uses a move on whom.
type Way = (MonRef, MonRef);
/// The declared attacker on the defender, and the other way round.
const WAYS: [Way; 2] = [(ATTACKER, DEFENDER), (DEFENDER, ATTACKER)];

/// What the declared state gives the damage step: a battle ready for the move, or an answer the query already has.
enum Declared {
    Ready(Box<Battle>, MoveId),
    Answered(Outcome),
}

/// The two Pokémon as the declaration left them, before a move: an item or ability can have changed the HP meanwhile.
#[derive(Clone, Copy)]
pub(crate) struct Standing {
    pub(crate) attacker_hp: u16,
    pub(crate) defender_hp: u16,
    pub(crate) defender_max: u16,
    /// Something the defender has may save it from a hit that takes all its HP.
    pub(crate) ko_blocked: bool,
}

/// What one run of the move step gave.
struct StepRun {
    /// The defender reached the steps that can remove it.
    at_steps: bool,
    hit: Option<ProbeHit>,
    /// Something was drawn before the hit loop, or in the whole step of a move that never came to it.
    steps_drew: bool,
    /// Something was drawn in the whole step, the defender's roll and crit aside (a reading run; a dealing one draws for what follows its hit).
    drew: bool,
}

fn unsupported(reason: Reason) -> Outcome {
    Outcome::Unsupported {
        reason,
        position: None,
    }
}

/// The two vectors and the crit rule of a hit, as an answer states them: a crit the target prevents is the hit without one.
fn vectors(hit: &ProbeHit) -> ([u32; 16], [u32; 16], CritChance) {
    let rolls = hit.rolls;
    match hit.crit_rule {
        CritRule::Never => (rolls.normal, rolls.normal, CritChance::Never),
        CritRule::Always => (rolls.normal, rolls.crit, CritChance::Always),
        CritRule::Chance(numerator, denominator) => (
            rolls.normal,
            rolls.crit,
            CritChance::Chance {
                numerator,
                denominator,
            },
        ),
    }
}

impl Prober {
    pub(super) fn damage(
        &mut self,
        a: &Combatant,
        d: &Combatant,
        mv: &str,
        state: &FieldState,
        hit_steps: bool,
    ) -> Outcome {
        match self.damage_inner(a, d, mv, state, hit_steps) {
            Ok(outcome) => outcome,
            Err(abstain) => abstain.into(),
        }
    }

    fn damage_inner(
        &mut self,
        a: &Combatant,
        d: &Combatant,
        mv: &str,
        state: &FieldState,
        hit_steps: bool,
    ) -> Result<Outcome, Abstain> {
        Ok(match self.declared(a, d, mv, state)? {
            Declared::Ready(b, move_id) => self.read(*b, move_id, hit_steps),
            Declared::Answered(outcome) => outcome,
        })
    }

    /// The 16 rolls without a crit of each of `moves[0]`, used by `a` on `d`, and of `moves[1]`, used by `d` on `a`, in one declared
    /// state, with the steps of the hit loop: what as many `damage` queries with `hit_steps` answer, the state declared once. `None`
    /// is a move without a number; an error is the state's, and so every move's.
    pub(crate) fn rolls_of_moves(
        &mut self,
        a: &Combatant,
        d: &Combatant,
        state: &FieldState,
        moves: [&[MoveId]; 2],
        out: &mut [[Option<[u32; 16]>; 4]; 2],
    ) -> Result<[Standing; 2], Abstain> {
        let b = self.declared_state(a, d, state, StatusIn::NoField)?;
        let standing = WAYS.map(|(src, tgt)| Standing {
            attacker_hp: b.mon(src).hp,
            defender_hp: b.mon(tgt).hp,
            defender_max: b.mon(tgt).maxhp,
            ko_blocked: self.ko_blocked(&b, tgt),
        });
        let in_scope = |id: MoveId| !out_of_scope(self.dex.mv(id));
        let mut left = moves
            .iter()
            .flat_map(|moves| moves.iter())
            .filter(|&&id| in_scope(id))
            .count();
        let mut b = Some(b);
        for ((way, moves), out) in WAYS.into_iter().zip(moves).zip(out) {
            for (&id, out) in moves.iter().zip(out) {
                if !in_scope(id) {
                    continue;
                }
                // Every move starts from the declared state; the last one may use it up.
                left -= 1;
                let Some(b) = (if left == 0 { b.take() } else { b.clone() }) else {
                    break;
                };
                if let Ok(Declared::Ready(mut b, id)) = self.declared_move(b, way, id) {
                    *out = read_hit(&mut b, way, id, true)
                        .ok()
                        .map(|hit| hit.map_or([0; 16], |hit| hit.rolls.normal));
                }
            }
        }
        Ok(standing)
    }

    /// Whether the engine puts the state of `a` and `d` in force, without a move.
    pub(crate) fn takes_state(
        &mut self,
        a: &Combatant,
        d: &Combatant,
        state: &FieldState,
        status: StatusIn,
    ) -> Result<(), Abstain> {
        self.declared_state(a, d, state, status).map(drop)
    }

    /// The answer of the move step of `b`, which is ready for the attacker's `move_id`.
    fn read(&self, mut b: Battle, move_id: MoveId, hit_steps: bool) -> Outcome {
        // The defender as the declaration left it, before the move.
        let (hp, max) = {
            let m = b.mon(DEFENDER);
            (m.hp as u32, m.maxhp as u32)
        };
        let blocked_ko = self.ko_blocked(&b, DEFENDER);
        let hit = match read_hit(&mut b, WAYS[0], move_id, hit_steps) {
            Ok(hit) => hit,
            Err(reason) => return unsupported(reason),
        };
        // A step before the hit (an immunity, the terrain) removed the defender: the move deals nothing.
        let (no_crit, crit, crit_chance) = hit
            .as_ref()
            .map_or(([0; 16], [0; 16], CritChance::Never), vectors);
        let ko = if blocked_ko {
            Ko::Unsupported {
                reason: "ko_state_change",
            }
        } else {
            Ko::Counts {
                ohko_no_crit: count_kos(&no_crit, hp),
                ohko_crit: count_kos(&crit, hp),
                thko_no_crit: count_pair_kos(&no_crit, hp),
            }
        };
        Outcome::Computed {
            answer: Answer::Damage {
                no_crit,
                crit,
                crit_chance,
                hp_current: hp,
                hp_max: max,
                ko,
            },
        }
    }

    /// Whether something `target` has may save it from a hit that takes all its HP.
    fn ko_blocked(&self, b: &Battle, target: MonRef) -> bool {
        let m = b.mon(target);
        let item = m.item.map(|i| self.dex.item(i).id.as_str()).unwrap_or("");
        self.blockers.items.contains(item)
            || self
                .blockers
                .abilities
                .contains(self.dex.ability(m.ability).id.as_str())
    }

    /// The scenario battle in the declared state, or the answer of a move outside the contract's scope.
    fn declared(
        &mut self,
        a: &Combatant,
        d: &Combatant,
        mv: &str,
        state: &FieldState,
    ) -> Result<Declared, Abstain> {
        self.registered(a.set)?;
        self.registered(d.set)?;
        // The move: an engine move under exactly that id (the reference refuses any other id).
        let move_id = self
            .dex
            .move_id(mv)
            .filter(|&id| self.dex.mv(id).id == mv)
            .ok_or_else(|| Abstain::new(format!("move:{mv}"), "the move is not an engine move"))?;
        let b = self.declared_state(a, d, state, StatusIn::FieldOfAbilities)?;
        self.declared_move(b, WAYS[0], move_id)
    }

    /// The scenario battle in the declared state, before any move.
    fn declared_state(
        &mut self,
        a: &Combatant,
        d: &Combatant,
        state: &FieldState,
        status_in: StatusIn,
    ) -> Result<Battle, Abstain> {
        let (ra, rd) = (self.registered(a.set)?, self.registered(d.set)?);
        let (item_a, item_d) = (ra.item, rd.item);
        let mut b = self.started_pair(a.set, d.set)?;
        b.rng.trace = Some(Vec::new());

        // The declared state, in the reference's order: each combatant (Evolution, ability, HP, status, stages), then the field,
        // then the stages and items again (an Evolution's ability can change either).
        for (r, c) in [(ATTACKER, a), (DEFENDER, d)] {
            if c.mega {
                evolve(&mut b, r)?;
            }
            declare_ability(&mut b, r, c)?;
            declare_hp(&mut b, r, c)?;
            if let Some(status) = &c.status {
                if status_in == StatusIn::NoField {
                    b.clear_weather();
                    b.clear_terrain();
                }
                declare_status(&mut b, r, status)?;
            }
            for (i, s) in c.boosts.as_array().iter().enumerate() {
                b.mon_mut(r).boosts[i] = *s;
            }
        }
        declare_field(&mut b, state, ATTACKER, true)?;
        restore_stages_and_item(&mut b, ATTACKER, a, item_a);
        restore_stages_and_item(&mut b, DEFENDER, d, item_d);

        Ok(b)
    }

    /// `b`, a battle in the declared state, ready for `src` to use `move_id` on `tgt`, or the answer of a move outside the contract's scope.
    fn declared_move(
        &self,
        mut b: Battle,
        (src, tgt): Way,
        move_id: MoveId,
    ) -> Result<Declared, Abstain> {
        let mdata = self.dex.mv(move_id);
        if out_of_scope(mdata) {
            return Ok(Declared::Answered(unsupported(Reason::QueryKind)));
        }
        self.target_gate(move_id)?;
        self.instant_charge_gate(&b, src, move_id)?;
        // A target the move's own ModifyMove changes (Expanding Force in Psychic Terrain) is drawn again by the engine, right after
        // ModifyMove and before TryMove. The reference's random source answers that draw with no Pokémon, so the move fails with no
        // target and never reaches the damage loop: `unsupported` (`query_kind`), whatever draws or stops come after.
        let target_type = b
            .modify_move_target_type(src, mdata, Some(tgt))
            .unwrap_or_else(|| b.move_target_type(src, mdata));
        if target_type != mdata.target {
            let before = b.rng_draws();
            let target = b.get_random_target(src, target_type);
            if target.is_none() || b.rng_draws() != before {
                return Ok(Declared::Answered(unsupported(Reason::QueryKind)));
            }
        }
        Ok(Declared::Ready(Box::new(b), move_id))
    }

    /// The check of a damage answer inside the engine: for every roll, without and with a crit, the battle deals what the answer says, on the
    /// same declared state. `None` for a query the layer does not answer by the move step; else what differs, if anything does.
    pub(super) fn check_damage(
        &mut self,
        a: &Combatant,
        d: &Combatant,
        mv: &str,
        state: &FieldState,
        hit_steps: bool,
    ) -> Option<Result<(), String>> {
        let Ok(Declared::Ready(b, move_id)) = self.declared(a, d, mv, state) else {
            return None;
        };
        let read = run_step(
            &mut b.clone(),
            WAYS[0],
            move_id,
            ProbeMode::Read(DEFENDER),
            hit_steps,
        );
        if read.hit.as_ref().is_some_and(|hit| hit.multi) {
            return None;
        }
        for crit in [false, true] {
            for roll in 0..16 {
                let mode = ProbeMode::Deal(DEFENDER, roll, crit);
                let dealt = run_step(&mut b.clone(), WAYS[0], move_id, mode, hit_steps);
                // With a draw the query has no number (Fickle Beam's power is one): then only the draw is compared.
                let expected = read.hit.as_ref().map(|hit| {
                    let (no_crit, with_crit, _) = vectors(hit);
                    let rolls = if crit { with_crit } else { no_crit };
                    (hit.drew, (!hit.drew).then_some(rolls[roll as usize]))
                });
                let got = dealt
                    .hit
                    .as_ref()
                    .map(|hit| (hit.drew, (!hit.drew).then_some(hit.dealt)));
                if (read.at_steps, read.steps_drew, expected)
                    != (dealt.at_steps, dealt.steps_drew, got)
                {
                    return Some(Err(format!(
                        "roll {roll} crit {crit}: (at the steps, drew before the hit, (drew, damage)) read {:?}, battle {:?}",
                        (read.at_steps, read.steps_drew, expected),
                        (dealt.at_steps, dealt.steps_drew, got)
                    )));
                }
            }
        }
        Some(Ok(()))
    }

    /// The target types whose hit the layer models: the ones that reach the defender in the reference's scenario.
    fn target_gate(&self, id: MoveId) -> Result<(), Abstain> {
        use Target::*;
        let mv = self.dex.mv(id);
        match mv.target {
            Normal | AdjacentFoe | Any | AllAdjacentFoes | AllAdjacent | RandomNormal => Ok(()),
            _ => Err(Abstain::new(
                format!("move:{}", mv.id),
                "a target type the layer does not model",
            )),
        }
    }
}

/// Outside the contract's scope: a move that deals no damage of its own, multi-hit and fixed damage.
fn out_of_scope(mv: &Move) -> bool {
    mv.category == Category::Status
        || mv.multihit.is_some()
        || mv.fixed_damage.is_some()
        || mv.ohko.is_some()
        || mv.callbacks.iter().any(|c| c == "damageCallback")
}

/// The hit of `move_id` in the declared state `b`, which it uses up; none when a step before it removed the target.
fn read_hit(
    b: &mut Battle,
    way: Way,
    move_id: MoveId,
    hit_steps: bool,
) -> Result<Option<ProbeHit>, Reason> {
    let step = run_step(b, way, move_id, ProbeMode::Read(way.1), hit_steps);
    // The move never reached the defender's steps, or it hits more than once: its damage is not this query's answer.
    if !step.at_steps || step.hit.as_ref().is_some_and(|hit| hit.multi) {
        return Err(Reason::QueryKind);
    }
    if step.drew {
        return Err(Reason::RandomEffect);
    }
    Ok(step.hit)
}

/// The battle's own move step on the declared state `b`, with the defender's damage read (or dealt) in it.
fn run_step(
    b: &mut Battle,
    (src, tgt): Way,
    move_id: MoveId,
    mode: ProbeMode,
    hit_steps: bool,
) -> StepRun {
    // The draws of the declaration are not the move's.
    b.rng.trace = Some(Vec::new());
    b.probe_sorts = true;
    b.calc_draws = 0;
    b.probe_run = Some(Box::new(ProbeRun {
        mode,
        hit_steps,
        ..ProbeRun::default()
    }));
    let loc = b.loc_of(src, tgt);
    let _ = b.use_move(src, move_id, Some(tgt), loc, false, false);
    let run = b.probe_run.take().unwrap_or_default();
    let drew = b.rng_draws() > 0 || b.calc_draws > 0;
    StepRun {
        steps_drew: run.steps_drew.unwrap_or(drew),
        drew,
        at_steps: run.at_steps,
        hit: run.hit,
    }
}

/// Rolls of a 16-roll vector whose damage is at least `hp`.
fn count_kos(rolls: &[u32; 16], hp: u32) -> u32 {
    rolls.iter().filter(|&&d| d >= hp).count() as u32
}

/// Ordered pairs of two independent rolls of one vector whose summed damage is at least `hp` (256 pairs).
fn count_pair_kos(rolls: &[u32; 16], hp: u32) -> u32 {
    let mut n = 0;
    for first in rolls {
        for second in rolls {
            if first + second >= hp {
                n += 1;
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ko_counts_are_integers_over_the_rolls() {
        // 16 rolls 100, 99, ... 85: against 90 HP the rolls of 90 and more are the first eleven.
        let mut rolls = [0u32; 16];
        for (i, r) in rolls.iter_mut().enumerate() {
            *r = 100 - i as u32;
        }
        assert_eq!(count_kos(&rolls, 90), 11);
        assert_eq!(count_kos(&rolls, 101), 0);
        assert_eq!(count_kos(&rolls, 85), 16);
        // Two independent rolls: pairs whose sum reaches 180 are the pairs (a, b) with a + b >= 180, a, b in 85..=100.
        let expected = (85..=100u32)
            .flat_map(|a| (85..=100u32).map(move |b| (a, b)))
            .filter(|&(a, b)| a + b >= 180)
            .count() as u32;
        assert_eq!(count_pair_kos(&rolls, 180), expected);
        assert_eq!(count_pair_kos(&rolls, 170), 256);
        assert_eq!(count_pair_kos(&rolls, 201), 0);
    }
}
