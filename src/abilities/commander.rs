//! Commander (Showdown `abilities.ts` `commander`, and the `commanding` and `commanded` conditions in
//! `conditions.ts`): a Tatsugiri whose ally is an active Dondozo hides inside it.

use crate::battle::{Battle, MonRef};
use crate::dex::events::Event;
use crate::dex::types::*;
use crate::kinds::{AbilityKind, EffectRef};
use crate::state::*;

/// The base species the handler tests by name.
const COMMANDER_SPECIES: &str = "Tatsugiri";
const COMMANDED_SPECIES: &str = "Dondozo";

/// The stats `commanded`'s start raises by two, in the order it lists them
/// (atk, spa, spe, def, spd).
const COMMANDED_BOOSTS: [u8; 7] = [
    Boost::Atk as u8,
    Boost::Spa as u8,
    Boost::Spe as u8,
    Boost::Def as u8,
    Boost::Spd as u8,
    Boost::Accuracy as u8,
    Boost::Evasion as u8,
];

impl Battle {
    /// `commander.onUpdate`, which `onStart` and `onAnySwitchIn` call as well.
    pub(crate) fn commander_on_update(&mut self, r: MonRef) {
        if self.sides[r.0].n_active != 2 {
            return;
        }
        // Not between a switch-in and the `runSwitch` that follows it.
        if matches!(
            self.queue.front().map(|a| a.kind),
            Some(ActionKind::RunSwitch { .. })
        ) {
            return;
        }
        let ally = self.allies_of(r).first().copied();
        if self.mon(r).switch_flag || ally.is_some_and(|a| self.mon(a).switch_flag) {
            return;
        }
        let base_is = |b: &Battle, x: MonRef, name: &str| {
            b.dex.species(b.mon(x).base_species).base_species == name
        };
        let pair = ally.filter(|&a| {
            base_is(self, r, COMMANDER_SPECIES) && base_is(self, a, COMMANDED_SPECIES)
        });
        let Some(ally) = pair else {
            // Any edge case: the volatile goes.
            if self.mon(r).vol.commanding {
                self.remove_commanding(r);
            }
            return;
        };
        if !self.mon(r).vol.commanding {
            // If Dondozo already was commanded this fails.
            if self.mon(ally).vol.commanded.is_some() {
                return;
            }
            // Cancel all actions this turn for the Tatsugiri.
            self.cancel_actions_of(r);
            let (ri, ai) = (self.ident(r), self.ident(ally));
            log_line!(self, "|-activate|{ri}|ability: Commander|[of] {ai}");
            self.add_commanding(r);
            self.add_commanded(ally, r);
        } else if self.mon(ally).fainted {
            self.remove_commanding(r);
        }
    }

    /// `queue.cancelAction(pokemon)`: its queued actions, but not a `runSwitch`.
    pub(crate) fn cancel_actions_of(&mut self, r: MonRef) {
        self.queue.retain(|a| match a.kind {
            ActionKind::Move { side, mon, .. }
            | ActionKind::MegaEvo { side, mon }
            | ActionKind::PriorityCharge { side, mon, .. }
            | ActionKind::BeforeTurnMove { side, mon, .. }
            | ActionKind::Switch { side, mon, .. }
            | ActionKind::Revive { side, mon, .. } => (side, mon) != r,
            _ => true,
        });
    }

    /// `removeVolatile('commanding')`: nothing happens to a Pokémon without HP.
    fn remove_commanding(&mut self, r: MonRef) {
        if self.mon(r).hp > 0 {
            self.mon_mut(r).vol.commanding = false;
        }
    }

    /// `addVolatile('commanding')`: the status immunity and `TryAddVolatile` events, no start.
    fn add_commanding(&mut self, r: MonRef) {
        if self.mon(r).hp == 0 || self.mon(r).fainted {
            return;
        }
        self.event_sort(Event::Immunity, r, None, &[]);
        self.try_add_volatile_sort(r);
        self.mon_mut(r).vol.commanding = true;
    }

    /// `ally.addVolatile('commanded', tatsugiri)`; its start boosts every stat but accuracy and
    /// evasion by two.
    fn add_commanded(&mut self, r: MonRef, tatsugiri: MonRef) {
        if self.mon(r).hp == 0 || self.mon(r).fainted {
            return;
        }
        self.event_sort(Event::Immunity, r, None, &[]);
        self.try_add_volatile_sort(r);
        self.mon_mut(r).vol.commanded = Some(tatsugiri);
        let mut vals = [0i8; 7];
        for i in [Boost::Atk, Boost::Def, Boost::Spa, Boost::Spd, Boost::Spe] {
            vals[i as usize] = 2;
        }
        let boosts = MoveBoosts {
            vals,
            order: COMMANDED_BOOSTS,
        };
        self.boost_listed(r, &boosts, Some(tatsugiri), EffectRef::Other, false, false);
    }

    /// Whether `r` hides inside its Dondozo.
    pub(crate) fn is_commanding(&self, r: MonRef) -> bool {
        self.mon(r).vol.commanding
    }

    /// Whether `r` is a Dondozo holding a Tatsugiri.
    pub(crate) fn is_commanded(&self, r: MonRef) -> bool {
        self.mon(r).vol.commanded.is_some()
    }

    /// The `commanding` or `commanded` volatile traps (`onTrapPokemon`, priority -11).
    pub(crate) fn commander_traps(&self, r: MonRef) -> bool {
        self.is_commanding(r) || self.is_commanded(r)
    }

    /// Order Up's `onAfterMoveSecondarySelf` (Champions): a Dondozo with a Tatsugiri that is still on
    /// the field raises the stat of the Tatsugiri's forme by one.
    pub(crate) fn order_up_after_move(&mut self, r: MonRef, move_id: MoveId) {
        let Some(tatsugiri) = self.mon(r).vol.commanded else {
            return;
        };
        if !self.mon(tatsugiri).is_active || self.mon(tatsugiri).fainted {
            return;
        }
        let species = self.dex.species(self.mon(tatsugiri).base_species);
        if species.base_species != COMMANDER_SPECIES {
            return;
        }
        let stat = match species.forme.as_str() {
            "Droopy" => Boost::Def,
            "Stretchy" => Boost::Spe,
            _ => Boost::Atk,
        };
        let mut b = [0i8; 7];
        b[stat as usize] = 1;
        self.boost(r, &b, Some(r), EffectRef::Move(move_id), false, false);
    }

    /// Commander's `onAnySwitchIn` handler of `h`'s ability.
    pub(crate) fn commander_on_any_switch_in(&mut self, h: MonRef) {
        if self.mon(h).fainted
            || !self.mon(h).is_active
            || !self.has_ability(h, AbilityKind::Commander)
        {
            return;
        }
        self.commander_on_update(h);
    }
}
