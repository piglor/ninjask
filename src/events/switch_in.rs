//! `SwitchIn`, `Start`, `End` and `SwitchOut` events of abilities, and the
//! switch-in priority of their handlers.

use crate::battle::Small;
use crate::battle::{Battle, MonRef};
use crate::dex::types::*;
use crate::kinds::{AbilityKind, AbsorbEffect, EffectRef};

impl Battle {
    /// Priority of an ability's switch-in (`onStart`) handler, if it has one.
    pub(crate) fn ability_switch_in_priority(&self, r: MonRef) -> Option<i32> {
        switch_in_priority_of_ability(self.ability_kind(r))
    }
}

/// The priority the engine gives an ability it acts on at switch-in (`None` for one it does not):
/// the sort takes its list and priorities from the dex (`Event::SwitchIn`), and a test holds this
/// to it.
pub(crate) fn switch_in_priority_of_ability(kind: AbilityKind) -> Option<i32> {
    {
        match kind {
            AbilityKind::Intimidate
            | AbilityKind::SetWeather(_)
            | AbilityKind::SetTerrain(_)
            | AbilityKind::Aura(_)
            | AbilityKind::Pressure
            | AbilityKind::Trace
            | AbilityKind::Imposter => Some(0),
            AbilityKind::Unnerve => Some(1),
            AbilityKind::Hospitality => Some(-2),
            AbilityKind::MoldBreaker | AbilityKind::ZeroToHero => Some(0),
            AbilityKind::SuppressWeather
            | AbilityKind::CuriousMedicine
            | AbilityKind::Gluttony
            | AbilityKind::ScreenCleaner => Some(0),
            AbilityKind::Forecast => Some(-2),
            AbilityKind::Frisk
            | AbilityKind::Anticipation
            | AbilityKind::Forewarn
            | AbilityKind::SuperSweetSyrup => Some(0),
            // Klutz's onStart (the item's End) goes before every item's.
            AbilityKind::Klutz => Some(1),
            AbilityKind::Mimicry => Some(-1),
            AbilityKind::SupremeOverlord => Some(0),
            AbilityKind::SpecialOrder | AbilityKind::Download | AbilityKind::SlowStart => Some(0),
            // Costar's `onSwitchInPriority`.
            AbilityKind::Costar => Some(-2),
            _ => None,
        }
    }
}

impl Battle {
    /// An ability's `onStart` (run as `onSwitchIn` in Gen 5+, and after Mega Evolution).
    pub(crate) fn run_start(&mut self, r: MonRef) {
        // singleEvent('Start') skips a suppressed ability (Gastro Acid).
        if self.ignoring_ability(r) {
            return;
        }
        let ability = self.mon(r).ability;
        let dex = self.dex.clone();
        let name = dex.ability(ability).name.as_str();
        let ident = self.ident(r);
        match self.dex.ability_kind[ability as usize] {
            AbilityKind::Intimidate => {
                let targets = self.foes_of(r);
                if !targets.is_empty() {
                    log_line!(self, "|-ability|{ident}|Intimidate|boost");
                }
                for t in targets {
                    // A substitute makes the foe immune.
                    if self.mon(t).vol.substitute_halves > 0 {
                        let ti = self.ident(t);
                        log_line!(self, "|-immune|{ti}");
                        continue;
                    }
                    let mut b = [0i8; 7];
                    b[Boost::Atk as usize] = -1;
                    self.boost(t, &b, Some(r), EffectRef::Ability(ability), true, false);
                }
            }
            AbilityKind::SetWeather(w) => {
                self.set_weather(w, r, Some(name));
            }
            AbilityKind::SetTerrain(t) => {
                self.set_terrain(t, r, Some(name));
            }
            AbilityKind::Aura(_) => {
                // Fairy Aura and Dark Aura's onStart return early while a
                // move that ignores abilities is active (Roar from a Mold
                // Breaker user drags the holder in), breakable or not.
                if !self.suppressing_ability(r) {
                    log_line!(self, "|-ability|{ident}|{name}");
                }
            }
            AbilityKind::Pressure => {
                log_line!(self, "|-ability|{ident}|{name}");
            }
            AbilityKind::Unnerve => {
                if self.mon(r).ability_state.unnerved != Some(true) {
                    log_line!(self, "|-ability|{ident}|{name}");
                    self.mon_mut(r).ability_state.unnerved = Some(true);
                }
            }
            AbilityKind::Trace => {
                // Seek an ability to copy, unless an adjacent foe has No Ability.
                // `foe.ability === 'noability'`: the raw id, so a foe under
                // Gastro Acid doesn't count.
                let blocked = self
                    .foes_of(r)
                    .into_iter()
                    .any(|f| self.dex.ability(self.mon(f).ability).id == "noability");
                self.mon_mut(r).ability_state.seek = Some(!blocked);
                if !blocked {
                    self.trace_update(r);
                }
            }
            AbilityKind::Hospitality => {
                for ally in self.allies_of(r) {
                    let amount = (self.mon(ally).maxhp as u32 / 4).max(1);
                    self.heal(
                        ally,
                        amount,
                        &format!("|[from] ability: Hospitality|[of] {ident}"),
                    );
                }
            }
            // The rest go by the effective ability (`ability_kind`: none
            // while suppressed, e.g. a breakable one under Mold Breaker).
            _ => match self.ability_kind(r) {
                AbilityKind::MoldBreaker => {
                    let ident = self.ident(r);
                    log_line!(self, "|-ability|{ident}|Mold Breaker");
                }
                AbilityKind::ZeroToHero => {
                    let sp = self.dex.species(self.mon(r).species);
                    if sp.base_species == "Palafin"
                        && sp.name == "Palafin-Hero"
                        && !self.mon(r).hero_message_displayed
                    {
                        let ident = self.ident(r);
                        log_line!(self, "|-activate|{ident}|ability: Zero to Hero");
                        self.mon_mut(r).hero_message_displayed = true;
                    }
                }
                AbilityKind::SuppressWeather => {
                    self.mon_mut(r).ability_state.ending = Some(false);
                    self.weather_change_event();
                }
                AbilityKind::CuriousMedicine => {
                    for ally in self.allies_of(r) {
                        self.mon_mut(ally).boosts = [0; 7];
                        let (ai, ri) = (self.ident(ally), self.ident(r));
                        log_line!(
                            self,
                            "|-clearboost|{ai}|[from] ability: Curious Medicine|[of] {ri}"
                        );
                    }
                }
                AbilityKind::Gluttony => self.mon_mut(r).ability_state.gluttony = Some(true),
                AbilityKind::ScreenCleaner => self.screen_cleaner(r),
                // singleEvent('WeatherChange') on itself.
                AbilityKind::Forecast => self.forecast(r),
                AbilityKind::SuperSweetSyrup => self.super_sweet_syrup(r),
                AbilityKind::Mimicry => self.mimicry_terrain_change(r),
                AbilityKind::Anticipation => self.anticipation(r),
                AbilityKind::Forewarn => self.forewarn(r),
                AbilityKind::Frisk => {
                    let ri = self.ident(r);
                    for f in self.foes_of(r) {
                        if let Some(item) = self.mon(f).item {
                            let fi = self.ident(f);
                            let name = self.dex.item(item).name.clone();
                            log_line!(self, "|-item|{fi}|{name}|[from] ability: Frisk|[of] {ri}");
                        }
                    }
                }
                AbilityKind::SpecialOrder => {
                    let mut b = [0i8; 7];
                    b[Boost::Spa as usize] = 1;
                    self.boost(r, &b, Some(r), EffectRef::Ability(ability), false, false);
                }
                AbilityKind::Download => self.download(r),
                AbilityKind::SlowStart => {
                    let ri = self.ident(r);
                    log_line!(self, "|-start|{ri}|ability: Slow Start");
                    self.mon_mut(r).ability_state.cud_counter = Some(5);
                }
                AbilityKind::Costar => self.costar(r),
                AbilityKind::SupremeOverlord
                    // Counts the fallen allies.
                    if self.sides[r.0].total_fainted > 0 => {
                        let fallen = self.sides[r.0].total_fainted.min(5);
                        let ri = self.ident(r);
                        log_line!(self, "|-activate|{ri}|ability: Supreme Overlord");
                        log_line!(self, "|-start|{ri}|fallen{fallen}|[silent]");
                        self.mon_mut(r).ability_state.fallen = Some(fallen);
                    }
                _ => {}
            },
        }
    }

    /// Flash Fire has no `onEnd` in this format's data (Champions Reg M-C onward): its volatile is
    /// permanent until `clearVolatile`, and its boost needs no ability. Read from the export.
    pub(crate) fn flash_fire_permanent(&self) -> bool {
        use crate::dex::Handlers;
        self.dex
            .ability_id("flashfire")
            .is_some_and(|a| !self.dex.ability(a).has_callback("onEnd"))
    }

    /// An ability's `onEnd` when it is replaced (Mega Evolution, Skill Swap,
    /// Transform) or switched out: Flash Fire and Unburden drop their
    /// volatiles, Air Lock and Cloud Nine stop suppressing the weather.
    pub(crate) fn ability_on_end(&mut self, r: MonRef) {
        // singleEvent('End'): Mold Breaker doesn't suppress it.
        match self.raw_ability_kind(r) {
            // Where the ability has an `onEnd` (the regulations before Reg M-C's Flash Fire, which
            // is permanent: no `onEnd`) the volatile ends with it.
            AbilityKind::Absorb {
                effect: AbsorbEffect::FlashFire,
                ..
            } if self.mon(r).vol.flash_fire && !self.flash_fire_permanent() => {
                self.mon_mut(r).vol.flash_fire = false;
                let ident = self.ident(r);
                log_line!(self, "|-end|{ident}|ability: Flash Fire|[silent]");
            }
            AbilityKind::Unburden => self.mon_mut(r).vol.unburden = false,
            AbilityKind::Unnerve => self.mon_mut(r).ability_state.unnerved = Some(false),
            AbilityKind::SupremeOverlord => self.supreme_overlord_on_end(r),
            // Slow Start's onEnd: silent, and not when the Pokémon is being switched out.
            AbilityKind::SlowStart if !self.turn_state.called_back && self.slow_start_active(r) => {
                let ri = self.ident(r);
                log_line!(self, "|-end|{ri}|Slow Start|[silent]");
            }
            AbilityKind::SuppressWeather => self.air_lock_on_end(r),
            AbilityKind::Opportunist => self.mon_mut(r).ability_state.opp_boosts = None,
            // Illusion's onEnd (its ability replaced or suppressed: Simple
            // Beam, Worry Seed, Entrainment, Gastro Acid): the disguise drops,
            // unless the Pokémon is being called back.
            AbilityKind::Illusion if !self.turn_state.called_back => self.end_illusion(r),
            _ => {}
        }
    }

    /// `SwitchOut` (Champions versions): Regenerator, Natural Cure, Zero to Hero.
    pub(crate) fn ability_switch_out(&mut self, r: MonRef) {
        let ident = self.ident(r);
        match self.ability_kind(r) {
            AbilityKind::Regenerator => {
                let m = self.mon(r);
                let amount = m.maxhp as u32 / 3;
                if m.hp > 0 && m.hp < m.maxhp && amount > 0 {
                    let healed = amount.min((m.maxhp - m.hp) as u32);
                    self.mon_mut(r).hp += healed as u16;
                    self.add_health(
                        format_args!("|-heal|{ident}"),
                        r,
                        "|[from] ability: Regenerator|[silent]",
                    );
                }
            }
            AbilityKind::NaturalCure => {
                let st = self.mon(r).status;
                if st != Status::None && st != Status::Fnt {
                    log_line!(
                        self,
                        "|-curestatus|{ident}|{}|[from] ability: Natural Cure|[silent]",
                        st.id()
                    );
                    let m = self.mon_mut(r);
                    m.status = Status::None;
                    m.status_state = Status::None;
                    m.status_time = 0;
                    m.toxic_stage = 0;
                }
            }
            // Zero to Hero turns Palafin into Palafin-Hero for good
            // (`formeChange(..., isPermanent)`, whose `setAbility` restarts
            // the ability's state).
            AbilityKind::ZeroToHero => {
                let sp = self.dex.species(self.mon(r).species);
                if sp.base_species == "Palafin" && sp.name != "Palafin-Hero" {
                    self.forme_change(r, "Palafin-Hero", true, Some("Zero to Hero"));
                    self.reset_ability_state(r);
                    self.mon_mut(r).hero_message_displayed = false;
                }
            }
            _ => {}
        }
    }

    /// Switch-in only, before the ability's start: Air Lock and Cloud Nine
    /// announce themselves (their `onSwitchIn`), which a Skill Swap or a
    /// Mega Evolution doesn't.
    pub(crate) fn air_lock_on_switch_in(&mut self, r: MonRef) {
        if self.has_ability(r, AbilityKind::SuppressWeather) {
            let (ri, name) = (self.ident(r), self.ability_name(r));
            log_line!(self, "|-ability|{ri}|{name}");
        }
    }

    /// An ability's end (`onEnd`): when replaced, switched out, or fainting.
    pub(crate) fn air_lock_on_end(&mut self, r: MonRef) {
        // singleEvent('End') isn't suppressed: Gastro Acid doesn't stop it.
        if self.raw_ability_kind(r) == AbilityKind::SuppressWeather {
            self.mon_mut(r).ability_state.ending = Some(true);
            self.weather_change_event();
        }
    }

    /// Supreme Overlord's `onEnd`: silent, and not when the Pokémon is being
    /// switched out.
    pub(crate) fn supreme_overlord_on_end(&mut self, r: MonRef) {
        if self.raw_ability_kind(r) != AbilityKind::SupremeOverlord || self.turn_state.called_back {
            return;
        }
        if let Some(f) = self.mon(r).ability_state.fallen.filter(|&f| f > 0) {
            let ri = self.ident(r);
            log_line!(self, "|-end|{ri}|fallen{f}|[silent]");
        }
    }

    /// Anticipation: shudders once if a foe knows a damaging move that is
    /// super effective on it (by the dex's type chart alone, no abilities)
    /// or an OHKO move.
    pub(crate) fn anticipation(&mut self, r: MonRef) {
        let types = self.types_of(r);
        for f in self.foes_of(r) {
            for slot in &self.mon(f).moves {
                let mv = self.dex.mv(slot.id);
                if mv.category == Category::Status {
                    continue;
                }
                let t = mv.type_;
                let immune = types.iter().any(|&d| self.dex.is_immune(t, d));
                let exp: i32 = types
                    .iter()
                    .map(|&d| self.dex.effectiveness_exp(t, d))
                    .sum();
                if (!immune && exp > 0) || mv.ohko.is_some() {
                    let ri = self.ident(r);
                    log_line!(self, "|-ability|{ri}|Anticipation");
                    return;
                }
            }
        }
    }

    /// Forewarn: the foes' moves with the highest power (OHKO 150; Counter,
    /// Metal Burst, Mirror Coat 120; other damaging moves without one 80);
    /// one is drawn and announced.
    pub(crate) fn forewarn(&mut self, r: MonRef) {
        let mut warn: Small<(MoveId, MonRef)> = Small::new();
        let mut warn_bp = 1;
        for f in self.foes_of(r) {
            for slot in &self.mon(f).moves {
                let mv = self.dex.mv(slot.id);
                let mut bp = mv.base_power as u32;
                if mv.ohko.is_some() {
                    bp = 150;
                }
                if matches!(mv.id.as_str(), "counter" | "metalburst" | "mirrorcoat") {
                    bp = 120;
                }
                if bp == 1 || (bp == 0 && mv.category != Category::Status) {
                    bp = 80;
                }
                if bp > warn_bp {
                    warn = smallvec::smallvec![(slot.id, f)];
                    warn_bp = bp;
                } else if bp == warn_bp {
                    warn.push((slot.id, f));
                }
            }
        }
        if warn.is_empty() {
            return;
        }
        let (m, f) = self.rng.sample(&warn);
        let (ri, fi) = (self.ident(r), self.ident(f));
        let name = self.dex.mv(m).name.clone();
        log_line!(self, "|-activate|{ri}|ability: Forewarn|{name}|[of] {fi}");
    }

    /// Slow Start's counter (the `counter` of its ability state, which Cud
    /// Chew uses too) is running: its holder's Attack and Speed are halved.
    pub(crate) fn slow_start_active(&self, r: MonRef) -> bool {
        self.mon(r).ability_state.cud_counter.is_some_and(|c| c > 0)
    }

    /// Slow Start's `onResidual` (order 28, subOrder 2): a turn passes once
    /// the Pokémon has been out for a turn, and at the fifth it ends.
    pub(crate) fn slow_start_residual(&mut self, r: MonRef) {
        if self.mon(r).active_turns == 0 || !self.slow_start_active(r) {
            return;
        }
        let left = self.mon(r).ability_state.cud_counter.unwrap_or(0) - 1;
        if left > 0 {
            self.mon_mut(r).ability_state.cud_counter = Some(left);
        } else {
            self.mon_mut(r).ability_state.cud_counter = None;
            let ri = self.ident(r);
            log_line!(self, "|-end|{ri}|Slow Start");
        }
    }

    /// Download's `onStart`: +1 Special Attack when the foes' Defense (boosted,
    /// unmodified) totals at least their Special Defense, else +1 Attack.
    pub(crate) fn download(&mut self, r: MonRef) {
        let (mut total_def, mut total_spd) = (0u32, 0u32);
        for f in self.foes_of(r) {
            total_def += self.stat_after_boost_event(f, Stat::Def);
            total_spd += self.stat_after_boost_event(f, Stat::Spd);
        }
        let mut b = [0i8; 7];
        if total_def != 0 && total_def >= total_spd {
            b[Boost::Spa as usize] = 1;
        } else if total_spd != 0 {
            b[Boost::Atk as usize] = 1;
        } else {
            return;
        }
        let a = self.mon(r).ability;
        self.boost(r, &b, Some(r), EffectRef::Ability(a), false, false);
    }

    /// Costar's `onStart`: the first ally's stat stages and critical-hit
    /// volatiles (the holder's own are removed first), then `-copyboost`.
    pub(crate) fn costar(&mut self, r: MonRef) {
        let Some(ally) = self.allies_of(r).first().copied() else {
            return;
        };
        let boosts = self.mon(ally).boosts;
        self.mon_mut(r).boosts = boosts;
        let theirs = self.mon(ally).vol;
        self.clear_crit_volatiles(r, &theirs);
        let (ri, ai) = (self.ident(r), self.ident(ally));
        log_line!(self, "|-copyboost|{ri}|{ai}|[from] ability: Costar");
    }

    /// Plus and Minus: another living active Pokémon on its side has Plus
    /// or Minus (`allies()` excludes the Pokémon itself).
    pub(crate) fn plus_minus_ally(&self, r: MonRef) -> bool {
        (0..self.sides[r.0].n_active)
            .filter_map(|sl| self.active(r.0, sl))
            .filter(|&a| a != r && self.mon(a).hp > 0)
            .any(|a| matches!(self.ability_id(a), "plus" | "minus"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dex::events::{Event, Role};
    use crate::items::switch_in_priority_of_item;
    use crate::Dex;

    fn dex() -> Dex {
        Dex::from_json(include_str!(
            "../../tests/fixtures/areneon/dex-gen9championsvgc2026regmc-a2eddd7d.json"
        ))
        .unwrap()
    }

    /// The sort of a switch-in takes the handlers and their priorities from the dex; the engine's own
    /// table of what it acts on must name a handler there, at the same priority, for every ability
    /// and item, so no effect the engine runs is missing from the list or sorted at another place.
    #[test]
    fn what_the_engine_acts_on_at_switch_in_is_in_the_dex_at_its_priority() {
        let dex = dex();
        let mut abilities = 0;
        for (id, kind) in dex.ability_kind.iter().enumerate() {
            if let Some(p) = switch_in_priority_of_ability(*kind) {
                abilities += 1;
                let name = &dex.ability(id as AbilityId).id;
                assert_eq!(
                    dex.ability_handlers[id].priority(Event::SwitchIn, Role::Own),
                    Some(p),
                    "ability {name}"
                );
            }
        }
        let mut items = 0;
        for (id, kind) in dex.item_kind.iter().enumerate() {
            if let Some(p) = switch_in_priority_of_item(*kind) {
                items += 1;
                let name = &dex.item(id as ItemId).id;
                assert_eq!(
                    dex.item_handlers[id].priority(Event::SwitchIn, Role::Own),
                    Some(p),
                    "item {name}"
                );
            }
        }
        assert!(
            abilities > 20 && items >= 6,
            "{abilities} abilities, {items} items"
        );
    }
}
