//! The `move_outcome` query: whether the asked action's move works, and with what chance, given the other actions queued this
//! turn (one opposing-action branch), as Areneon's reference probe answers it (`mechanics-outcome.ts`).
//!
//! The reference runs the engine's own steps on a scenario battle with a random source that answers every `randomChance`
//! with success and records each `(n, d)`: the asked action's `BeforeMove` event first (whatever blocks the move there makes
//! it not work; its chances are explored path by path, each answer a branch), then the move step up to its accuracy step. The
//! precondition chance is the product of the chances drawn before the accuracy step, the hit chance the accuracy chance of the
//! asked target. This layer runs the same engine steps on its own scenario battle: [`Battle::before_move`] under a scripted
//! source ([`crate::rng::Script`]), then [`Battle::use_move`] with `probe_run` set, which stops at the accuracy step.
//!
//! Anything the layer does not model is an abstention (see the gates below) and the caller routes the query to the reference.

use crate::battle::MonRef;
use crate::dex::types::*;
use crate::rng::Script;
use crate::state::{Action, ActionKind};

use super::outcome::{Abstain, Answer, Outcome, Reason};
use super::spec::{Action as QueryAction, Combatant, FieldState, History, TargetRef};
use super::speed::{Declared, Resolved, Stop};
use super::Prober;

const SWITCH_ORDER: u32 = 103;
const MOVE_ORDER: u32 = 200;
const MILLION: u128 = 1_000_000;

/// The most before-move paths the layer explores; more is `random_effect`.
const MAX_LEAVES: usize = 16;

/// One chance the before-move event drew and the answer this path gave it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Chance {
    numerator: u32,
    denominator: u32,
    answer: bool,
}

/// What a `move_outcome` query's runs did to the action queue (the reference's `OutcomeObservation`): `read` when any run's
/// before-move event or move step accessed it after the branch's other actions were queued, `partial` when some run ended before
/// that (its reads are unknown).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct QueueWatch {
    pub(super) read: bool,
    pub(super) partial: bool,
    armed: bool,
}

/// What the move step reads after the event passed.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Tail {
    /// The move never reaches its accuracy step.
    Fails,
    /// The chances drawn before the accuracy step and the asked target's accuracy chance in ppm.
    Reached { pre: Vec<(u32, u32)>, hit: u32 },
}

struct Leaf {
    chances: Vec<Chance>,
    pass: bool,
    tail: Option<Tail>,
}

fn random_effect(position: usize) -> Outcome {
    Outcome::Unsupported {
        reason: Reason::RandomEffect,
        position: Some(position as u32),
    }
}

fn fails() -> Outcome {
    Outcome::Computed {
        answer: Answer::MoveOutcome {
            precondition: "fails",
            precondition_ppm: 0,
            hit_ppm: 0,
        },
    }
}

fn overflow() -> Stop {
    Stop::Abstain(Abstain::new(
        "native:overflow",
        "a chance does not fit the layer's integers",
    ))
}

fn mul(a: u128, b: u128) -> Result<u128, Stop> {
    a.checked_mul(b).ok_or_else(overflow)
}

/// The product of a list of chances in parts per million, rounded down, as the reference's `chancePpm`.
fn chance_ppm(draws: &[(u32, u32)]) -> Result<u32, Stop> {
    let (mut n, mut d) = (1u128, 1u128);
    for &(num, den) in draws {
        n = mul(n, u128::from(num.min(den)))?;
        d = mul(d, u128::from(den))?;
    }
    u32::try_from(mul(n, MILLION)? / d).map_err(|_| overflow())
}

/// `comparePriority` of two actions of one query (order, then priority, then Speed): negative when `a` goes first.
fn compare(a: &Resolved, b: &Resolved) -> i64 {
    let order = |x: &Resolved| {
        if x.move_id.is_some() {
            MOVE_ORDER
        } else {
            SWITCH_ORDER
        }
    };
    let d = i64::from(order(a)) - i64::from(order(b));
    if d != 0 {
        return d;
    }
    let d = i64::from(b.priority) - i64::from(a.priority);
    if d != 0 {
        return d;
    }
    i64::from(b.speed) - i64::from(a.speed)
}

impl Prober {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn move_outcome(
        &mut self,
        sides: &[Vec<Combatant>; 2],
        actions: &[QueryAction],
        asked: usize,
        target: TargetRef,
        state: &FieldState,
        history: Option<&History>,
    ) -> Outcome {
        self.watch = QueueWatch::default();
        let outcome = self.outcome_inner(sides, actions, asked, target, state, history);
        // A run that ended before the queue was set up leaves no note (the reference registers none: its reads are unknown).
        self.queue_read = (!self.watch.partial).then_some(self.watch.read);
        match outcome {
            Ok(outcome) => outcome,
            Err(Stop::Draw(position)) => Outcome::Unsupported {
                reason: Reason::RandomEffect,
                position: Some(position),
            },
            Err(Stop::Abstain(abstain)) => abstain.into(),
            Err(Stop::Done(outcome)) => *outcome,
        }
    }

    fn outcome_inner(
        &mut self,
        sides: &[Vec<Combatant>; 2],
        actions: &[QueryAction],
        asked: usize,
        target: TargetRef,
        state: &FieldState,
        history: Option<&History>,
    ) -> Result<Outcome, Stop> {
        let mut leaves: Vec<Leaf> = Vec::new();
        let mut todo: Vec<Vec<bool>> = vec![Vec::new()];
        while let Some(script) = todo.pop() {
            if leaves.len() >= MAX_LEAVES {
                return Ok(random_effect(asked));
            }
            self.watch.armed = false;
            let leaf = match self.attempt(sides, actions, asked, target, state, history, &script) {
                Ok(leaf) => leaf,
                Err(stop) => {
                    self.watch.partial |= !self.watch.armed;
                    return Err(stop);
                }
            };
            // Every draw the path answered by default is a branch: the other answer is another path.
            for at in script.len()..leaf.chances.len() {
                let mut next: Vec<bool> = leaf.chances[..at].iter().map(|c| c.answer).collect();
                next.push(!leaf.chances[at].answer);
                todo.push(next);
            }
            leaves.push(leaf);
        }
        combine(&leaves, asked)
    }

    /// One path: a fresh scenario with the declared state and history, the branch queued, the asked action's `BeforeMove` event
    /// with `script` answering its chances in order (a missing answer is `true`), then, if it passed, the move step to its
    /// accuracy step.
    #[allow(clippy::too_many_arguments)]
    fn attempt(
        &mut self,
        sides: &[Vec<Combatant>; 2],
        actions: &[QueryAction],
        asked: usize,
        target: TargetRef,
        state: &FieldState,
        history: Option<&History>,
        script: &[bool],
    ) -> Result<Leaf, Stop> {
        let Declared {
            mut b, resolved, ..
        } = self.declare_actions(sides, actions, state, history)?;
        let abstain = |entity: &str, why: &'static str| Stop::Abstain(Abstain::new(entity, why));
        let Some(me) = resolved.get(asked) else {
            return Err(abstain("query:asked", "the asked action is not an action"));
        };
        let Some(move_id) = me.move_id else {
            return Err(abstain("query:asked", "the asked action is not a move"));
        };
        let user: MonRef = me.r;
        if target.side > 1 || target.position >= sides[target.side].len() {
            return Err(abstain(
                "query:target",
                "the asked target is not a declared Pokemon",
            ));
        }
        let tgt: MonRef = (target.side, target.position);
        if b.mon(tgt).hp == 0 {
            return Err(abstain(
                "query:target",
                "the asked target is not a Pokemon in play",
            ));
        }
        let mdata = self.dex.mv(move_id);
        // The target types whose accuracy step this layer reads: a single target (or the user).
        if !matches!(
            mdata.target,
            Target::Normal | Target::AdjacentFoe | Target::Any | Target::SelfTarget
        ) {
            return Err(abstain(
                &format!("move:{}", mdata.id),
                "a target type the layer does not model",
            ));
        }
        // The engine's own order decides what stays queued after the asked action: the actions that act later. A tie would be
        // shuffled by the engine.
        let mut order: Vec<&Resolved> = resolved.iter().collect();
        order.sort_by(|a, c| compare(a, c).cmp(&0));
        let mut queued: Vec<&Resolved> = Vec::new();
        for item in order {
            if item.index == asked {
                continue;
            }
            match compare(item, me) {
                0 => return Err(Stop::Done(Box::new(random_effect(item.index)))),
                d if d > 0 => queued.push(item),
                _ => {}
            }
        }
        for item in queued {
            let (side, mon) = item.r;
            let kind = match item.move_id {
                Some(id) => {
                    let Some(slot) = b.mon(item.r).moves.iter().position(|s| s.id == id) else {
                        return Err(abstain(
                            &format!("move:{}", self.dex.mv(id).id),
                            "a queued move is not a move of its Pokemon",
                        ));
                    };
                    ActionKind::Move {
                        side,
                        mon,
                        slot,
                        target: 1,
                        id,
                        self_target: false,
                    }
                }
                None => ActionKind::Switch {
                    side,
                    mon,
                    target: 0,
                    insta: false,
                    from: None,
                },
            };
            let order = if item.move_id.is_some() {
                MOVE_ORDER
            } else {
                SWITCH_ORDER
            };
            b.queue.push_back(Action {
                kind,
                order,
                priority: item.priority,
                speed: item.speed,
                frac: 0,
            });
        }

        // From here on every access to the queue is noted (`ActionQueue`), as the reference's proxy on `battle.queue` notes it.
        b.queue.watch();
        self.watch.armed = true;

        // `runMove` counts the action first (Fake Out and First Impression read it, and so do before-move handlers).
        b.mon_mut(user).active_move_actions += 1;
        b.active_move.cur_move = Some(move_id);
        b.active_move.cur_user = Some(user);

        // The before-move event: whatever blocks the move here makes it not work. Its chances are answered by the script.
        b.rng.set_script(Script::new(script.to_vec()));
        let mut pass = b.before_move(user, Some(move_id)).is_ok();
        if pass {
            // Destiny Bond's own `onBeforeMove` (a volatile any other move removes), then the move's `beforeMoveCallback`.
            if self.dex.move_kind[move_id as usize] != crate::kinds::MoveKind::DestinyBond {
                b.mon_mut(user).vol.destiny_bond = false;
            }
            if b.focus_punch_before_move_callback(user, move_id) {
                pass = false;
            }
        }
        self.watch.read |= b.queue.take_read();
        let event = b.rng.take_script().unwrap_or_default();
        if event.exotic > 0 || event.fractional > 0 {
            return Err(abstain(
                "native:draw",
                "the before-move event draws something that is not a chance",
            ));
        }
        let chances: Vec<Chance> = event
            .chances
            .iter()
            .map(|&(numerator, denominator, answer)| Chance {
                numerator,
                denominator,
                answer,
            })
            .collect();
        if !pass {
            return Ok(Leaf {
                chances,
                pass: false,
                tail: None,
            });
        }
        // A draw that is no chance (a self-hit's damage roll) is harmless on a path that is blocked, `random_effect` on one that passes.
        if event.random > 0 {
            return Err(Stop::Done(Box::new(random_effect(asked))));
        }

        // The move step, to its accuracy step.
        b.rng.set_script(Script::new(Vec::new()));
        b.probe_run = Some(Box::default());
        let loc = b.loc_of(user, tgt);
        let _ = b.use_move(user, move_id, Some(tgt), loc, false, false);
        self.watch.read |= b.queue.unwatch();
        let step = b.rng.take_script().unwrap_or_default();
        let run = b.probe_run.take().unwrap_or_default();
        if step.others() > 0 {
            return Err(Stop::Done(Box::new(random_effect(asked))));
        }
        let Some(reached) = run.reached else {
            return Ok(Leaf {
                chances,
                pass: true,
                tail: Some(Tail::Fails),
            });
        };
        // The engine aims a move of its own side at the user whatever target the query names.
        let window = reached
            .windows
            .iter()
            .find(|w| w.0 == tgt)
            .or_else(|| reached.windows.iter().find(|w| w.0 == user));
        let hit = match window {
            Some((_, draws, true)) => chance_ppm(draws)?,
            _ => 0,
        };
        Ok(Leaf {
            chances,
            pass: true,
            tail: Some(Tail::Reached {
                pre: reached.pre,
                hit,
            }),
        })
    }
}

/// The answer of the explored paths: the chance the event passes (exact), times the chances the move step drew before its
/// accuracy step, and the accuracy chance.
fn combine(leaves: &[Leaf], asked: usize) -> Result<Outcome, Stop> {
    // A path with probability 0 (a draw answered against a chance of 0 or 1) is no path: it takes no part in the sum or in the
    // equal-tails check.
    let chance_of = |leaf: &Leaf| -> Result<(u128, u128), Stop> {
        let (mut n, mut d) = (1u128, 1u128);
        for c in &leaf.chances {
            let yes = u128::from(c.numerator.min(c.denominator));
            let den = u128::from(c.denominator);
            n = mul(n, if c.answer { yes } else { den - yes })?;
            d = mul(d, den)?;
        }
        Ok((n, d))
    };
    let mut passing: Vec<(&Leaf, u128, u128)> = Vec::new();
    for leaf in leaves.iter().filter(|l| l.pass) {
        let (n, d) = chance_of(leaf)?;
        if n > 0 {
            passing.push((leaf, n, d));
        }
    }
    let Some((first, _, _)) = passing.first() else {
        return Ok(fails());
    };
    let tail = first.tail.clone();
    if passing.iter().any(|(leaf, _, _)| leaf.tail != tail) {
        return Ok(random_effect(asked));
    }
    let (pre, hit) = match tail {
        Some(Tail::Reached { pre, hit }) => (pre, hit),
        _ => return Ok(fails()),
    };
    let (mut numerator, mut denominator) = (0u128, 1u128);
    for (_, n, d) in &passing {
        numerator = mul(numerator, *d)?
            .checked_add(mul(*n, denominator)?)
            .ok_or_else(overflow)?;
        denominator = mul(denominator, *d)?;
    }
    for &(pn, pd) in &pre {
        numerator = mul(numerator, u128::from(pn.min(pd)))?;
        denominator = mul(denominator, u128::from(pd))?;
    }
    // A chance below one part per million stays a chance of 1 ppm: 0 would read as a failed precondition, which only a move that
    // never reaches its accuracy step is.
    let ppm = if numerator == denominator {
        MILLION
    } else {
        (mul(numerator, MILLION)? / denominator).max(1)
    };
    let ppm = u32::try_from(ppm).map_err(|_| overflow())?;
    Ok(Outcome::Computed {
        answer: Answer::MoveOutcome {
            precondition: if u128::from(ppm) == MILLION {
                "passes"
            } else {
                "chance"
            },
            precondition_ppm: ppm,
            hit_ppm: hit,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(chances: &[(u32, u32, bool)], pass: bool, tail: Option<Tail>) -> Leaf {
        Leaf {
            chances: chances
                .iter()
                .map(|&(numerator, denominator, answer)| Chance {
                    numerator,
                    denominator,
                    answer,
                })
                .collect(),
            pass,
            tail,
        }
    }

    fn answer(outcome: Outcome) -> (String, u32, u32) {
        match outcome {
            Outcome::Computed {
                answer:
                    Answer::MoveOutcome {
                        precondition,
                        precondition_ppm,
                        hit_ppm,
                    },
            } => (precondition.to_string(), precondition_ppm, hit_ppm),
            other => panic!("{other:?}"),
        }
    }

    fn reached(pre: &[(u32, u32)], hit: u32) -> Option<Tail> {
        Some(Tail::Reached {
            pre: pre.to_vec(),
            hit,
        })
    }

    #[test]
    fn a_path_that_never_passes_fails() {
        let leaves = [leaf(&[(1, 8, true)], false, None)];
        assert_eq!(
            answer(combine(&leaves, 0).ok().unwrap()),
            ("fails".into(), 0, 0)
        );
    }

    #[test]
    fn paralysis_leaves_seven_eighths_of_the_move_step_chance() {
        // Full paralysis 1/8 (answered true: blocked), else (answered false) the move step draws a stall chance 1/3, accuracy 90%.
        let leaves = [
            leaf(&[(1, 8, true)], false, None),
            leaf(&[(1, 8, false)], true, reached(&[(1, 3)], 900_000)),
        ];
        // 7/8 * 1/3 = 291666.66.. ppm.
        assert_eq!(
            answer(combine(&leaves, 0).ok().unwrap()),
            ("chance".into(), 291_666, 900_000)
        );
    }

    #[test]
    fn a_certain_pass_is_passes_and_a_tiny_chance_stays_one_ppm() {
        let leaves = [leaf(&[], true, reached(&[], 1_000_000))];
        assert_eq!(
            answer(combine(&leaves, 0).ok().unwrap()),
            ("passes".into(), 1_000_000, 1_000_000)
        );
        let leaves = [leaf(&[], true, reached(&[(1, 3_000_000)], 500_000))];
        assert_eq!(
            answer(combine(&leaves, 0).ok().unwrap()),
            ("chance".into(), 1, 500_000)
        );
    }

    #[test]
    fn paths_with_other_tails_and_zero_chance_paths() {
        // Two passing paths that read different tails are a random effect; a path of probability 0 takes no part.
        let leaves = [
            leaf(&[(1, 2, true)], true, reached(&[], 1_000_000)),
            leaf(&[(1, 2, false)], true, Some(Tail::Fails)),
        ];
        assert!(matches!(
            combine(&leaves, 3).ok().unwrap(),
            Outcome::Unsupported {
                reason: Reason::RandomEffect,
                position: Some(3)
            }
        ));
        let leaves = [
            leaf(&[(0, 4, true)], true, Some(Tail::Fails)),
            leaf(&[(0, 4, false)], true, reached(&[], 1_000_000)),
        ];
        assert_eq!(
            answer(combine(&leaves, 0).ok().unwrap()),
            ("passes".into(), 1_000_000, 1_000_000)
        );
    }

    #[test]
    fn the_accuracy_chance_is_the_product_of_its_draws_rounded_down() {
        assert_eq!(chance_ppm(&[]).ok().unwrap(), 1_000_000);
        assert_eq!(chance_ppm(&[(90, 100)]).ok().unwrap(), 900_000);
        assert_eq!(chance_ppm(&[(1, 3), (1, 3)]).ok().unwrap(), 111_111);
        // A numerator above the denominator is a sure draw.
        assert_eq!(chance_ppm(&[(120, 100)]).ok().unwrap(), 1_000_000);
    }
}
