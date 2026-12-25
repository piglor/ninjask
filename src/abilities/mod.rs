//! Abilities: the stat-stage pipeline (Showdown `boost` with `ChangeBoost`,
//! `TryBoost`, `AfterEachBoost`, `AfterBoost`), and ability handlers at the
//! events where Showdown runs them. Callers in moves/, conditions/, events/ and
//! items/ invoke these at the matching points.

mod commander;
mod copy;
mod forms;
mod illusion;

use crate::battle::Small;
use crate::battle::{ActiveList, Battle, MonRef};
use crate::dex::events::{Event, Role};
use crate::dex::types::*;
use crate::dex::Move;
use crate::kinds::MoveKind;
use crate::kinds::{AbilityKind, AbsorbEffect, EffectRef, ItemKind};
use crate::state::MAX_ACTIVE;
use crate::state::{Terrain, Weather};
use arrayvec::ArrayVec;

/// The most handlers one `event_sort` collects: the target's and the
/// source's ability and item, two side handlers (ally or foe, and any) per
/// active Pokémon's ability and item, and an extra volatile.
const MAX_SORTED_HANDLERS: usize = 2 + 2 + 2 * 2 * MAX_ACTIVE + 1;
/// `resolvePriority`'s subOrder for an ability's and an item's handler.
pub(crate) const SUB_ORDER_ABILITY: u32 = 7;
pub(crate) const SUB_ORDER_ITEM: u32 = 8;

/// One `TryAddVolatile` handler (see `Battle::try_add_volatile_handlers`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TavHandler {
    /// An ability's `onTryAddVolatile` (own), `onAllyTryAddVolatile` (a holder on the target's side,
    /// the target itself included), `onFoeTryAddVolatile` or `onAnyTryAddVolatile`.
    Ability(MonRef, Role),
    /// Misty or Electric Terrain's `onTryAddVolatile`.
    Terrain,
    /// Safeguard's `onTryAddVolatile`.
    Safeguard,
    /// The target's Focus Punch volatile's `onTryAddVolatile`.
    FocusPunch,
}

/// An event handler's sort keys in Showdown's `comparePriority` (no order).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ModHandler {
    pub priority: i32,
    pub speed: i32,
    pub sub_order: u32,
    /// Who the handler belongs to (`handler_tag`; 0: nobody in particular), so a sort's drawn
    /// order of equal handlers can be read back.
    pub tag: u16,
}

impl ModHandler {
    pub fn new(priority: i32, speed: i32, sub_order: u32) -> ModHandler {
        ModHandler {
            priority,
            speed,
            sub_order,
            tag: 0,
        }
    }

    pub fn tagged(mut self, tag: u16) -> ModHandler {
        self.tag = tag;
        self
    }
}

/// A tag for the ability (`item` false) or the item of `h`, never 0.
pub(crate) fn handler_tag(h: crate::battle::MonRef, item: bool) -> u16 {
    1 + (h.0 as u16 * 16 + h.1 as u16) * 2 + item as u16
}

/// `comparePriority` without orders: priority desc, speed desc, subOrder asc.
pub(crate) fn compare_mod(a: &ModHandler, b: &ModHandler) -> i64 {
    let d = b.priority as i64 - a.priority as i64;
    if d != 0 {
        return d;
    }
    let d = b.speed as i64 - a.speed as i64;
    if d != 0 {
        return d;
    }
    a.sub_order as i64 - b.sub_order as i64
}

impl Battle {
    #[inline]
    pub fn ability_kind(&self, r: MonRef) -> AbilityKind {
        if self.ability_ignored(r) {
            return AbilityKind::None;
        }
        self.dex.ability_kind[self.mon(r).ability as usize]
    }

    /// Whether the Pokémon's effective ability is of `kind` (not
    /// `AbilityKind::None`): `ability_kind(r) == kind`, reading the raw
    /// ability first so a mismatch skips the suppression checks.
    #[inline]
    pub(crate) fn has_ability(&self, r: MonRef, kind: AbilityKind) -> bool {
        debug_assert!(kind != AbilityKind::None);
        let raw = &self.dex.ability_kind[self.mon(r).ability as usize];
        // The variant check first: it inlines, unlike the full comparison.
        std::mem::discriminant(raw) == std::mem::discriminant(&kind)
            && *raw == kind
            && !self.ability_ignored(r)
    }

    #[inline]
    pub(crate) fn ability_id(&self, r: MonRef) -> &str {
        if self.ability_ignored(r) {
            return "noability";
        }
        &self.dex.ability(self.mon(r).ability).id
    }

    /// Whether the Pokémon's ability does nothing now: not active (revived
    /// in its old slot, `ignoringAbility`), suppressed by Mold Breaker,
    /// copied by Transform with `notransform`, or under Gastro Acid.
    #[inline]
    pub(crate) fn ability_ignored(&self, r: MonRef) -> bool {
        let m = self.mon(r);
        // Collecting a sort's handlers: Showdown collects a suppressed
        // ability's handler too (Gastro Acid, Mold Breaker, a transformed
        // Pokémon's `notransform` ability; a revived Pokémon still in its
        // slot) and skips it when it runs.
        if self.turn_state.sorting {
            return false;
        }
        if m.revived {
            return true;
        }
        // Each remaining cause needs a battle or Pokémon state that is
        // usually absent: test those before reading the ability's flags.
        let breaker = self.ability_breaker.is_some();
        let transformed = m.transformed.is_some();
        let gastro_acid = m.vol.gastro_acid;
        if !(breaker || transformed || gastro_acid) {
            return false;
        }
        let a = self.dex.ability(m.ability);
        (breaker && a.breakable && self.ability_breaker_acts_on(r))
            || (transformed && a.no_transform)
            || (gastro_acid && !a.cant_suppress)
    }

    pub(crate) fn ability_name(&self, r: MonRef) -> String {
        self.dex.ability(self.mon(r).ability).name.clone()
    }

    fn effect_has_secondaries(&self, effect: EffectRef) -> bool {
        match effect {
            EffectRef::Move(m) => !self.dex.mv(m).secondaries.is_empty(),
            _ => false,
        }
    }

    fn is_intimidate(&self, effect: EffectRef) -> bool {
        matches!(effect, EffectRef::Ability(a) if self.dex.ability_kind[a as usize] == AbilityKind::Intimidate)
    }

    fn is_mirror_armor(&self, effect: EffectRef) -> bool {
        matches!(effect, EffectRef::Ability(a) if self.dex.ability_kind[a as usize] == AbilityKind::MirrorArmor)
    }

    /// Trace's Update: copy a random adjacent foe's ability, unless none can
    /// be traced (`notrace`, No Ability); then keep seeking.
    pub(crate) fn trace_update(&mut self, r: MonRef) {
        let candidates: Small<MonRef> = self
            .foes_of(r)
            .into_iter()
            .filter(|&f| {
                let a = self.dex.ability(self.mon(f).ability);
                a.id != "noability" && !a.flags.iter().any(|x| x == "notrace")
            })
            .collect();
        if candidates.is_empty() {
            return;
        }
        let target = self.rng.sample(&candidates);
        let ability = self.mon(target).ability;
        self.set_ability(r, ability, target, "ability: Trace");
    }

    /// Showdown `setAbility` (not from a forme change): the old ability ends,
    /// the new one is announced and starts.
    pub(crate) fn set_ability(
        &mut self,
        r: MonRef,
        ability: AbilityId,
        source: MonRef,
        from: &str,
    ) -> bool {
        self.set_ability_from(r, ability, Some(source), from)
    }

    /// `set_ability` with an optional source: without one, the message has
    /// no `[of]`.
    pub(crate) fn set_ability_from(
        &mut self,
        r: MonRef,
        ability: AbilityId,
        source: Option<MonRef>,
        from: &str,
    ) -> bool {
        if self.mon(r).hp == 0 {
            return false;
        }
        let cant_suppress = |b: &Battle, a: AbilityId| b.dex.ability(a).cant_suppress;
        let old = self.mon(r).ability;
        if cant_suppress(self, ability) || cant_suppress(self, old) {
            return false;
        }
        // Illusion's onEnd (not on switch-out, where `beingCalledBack` skips it).
        if self.has_ability(r, AbilityKind::Illusion) {
            self.end_illusion(r);
        }
        self.ability_on_end(r);
        self.mon_mut(r).ability = ability;
        self.reset_ability_state(r);
        let ri = self.ident(r);
        let of = source
            .map(|s| format!("|[of] {}", self.ident(s)))
            .unwrap_or_default();
        let new_name = self.dex.ability(ability).name.clone();
        let old_name = self.dex.ability(old).name.clone();
        if from == "ability: Mummy" {
            // `-activate|HOLDER|ability: Mummy|ATTACKER|[ability] OLD`.
            let holder = source.map(|s| self.ident(s)).unwrap_or_default();
            log_line!(
                self,
                "|-activate|{holder}|ability: Mummy|{ri}|[ability] {old_name}"
            );
        } else {
            log_line!(
                self,
                "|-ability|{ri}|{new_name}|{old_name}|[from] {from}{of}"
            );
        }
        self.run_start(r);
        true
    }

    /// Non-fainted active allies of `r` (not including `r`).
    pub(crate) fn allies_of(&self, r: MonRef) -> ActiveList {
        (0..self.sides[r.0].n_active)
            .filter_map(|slot| self.active(r.0, slot))
            .filter(|&x| x != r && !self.mon(x).fainted && self.mon(x).hp > 0)
            .collect()
    }

    /// Non-fainted active foes of `r`.
    pub(crate) fn foes_of(&self, r: MonRef) -> ActiveList {
        let foe = 1 - r.0;
        (0..self.sides[foe].n_active)
            .filter_map(|slot| self.active(foe, slot))
            .filter(|&x| !self.mon(x).fainted && self.mon(x).hp > 0)
            .collect()
    }

    // ------------------------------------------------------------ stat stages

    /// Showdown `boost`. `source` caused it; `effect` decides the messages and
    /// which handlers react; `is_secondary` / `is_self` as in Showdown.
    pub(crate) fn boost(
        &mut self,
        t: MonRef,
        boosts: &Boosts,
        source: Option<MonRef>,
        effect: EffectRef,
        is_secondary: bool,
        is_self: bool,
    ) -> bool {
        self.boost_in_order(
            t,
            boosts,
            &BOOST_ORDER,
            source,
            effect,
            is_secondary,
            is_self,
        )
    }

    /// `boost` for boosts from move data, in the order the data lists them.
    pub(crate) fn boost_listed(
        &mut self,
        t: MonRef,
        boosts: &MoveBoosts,
        source: Option<MonRef>,
        effect: EffectRef,
        is_secondary: bool,
        is_self: bool,
    ) -> bool {
        self.boost_in_order(
            t,
            &boosts.vals,
            &boosts.order,
            source,
            effect,
            is_secondary,
            is_self,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn boost_in_order(
        &mut self,
        t: MonRef,
        boosts: &Boosts,
        order: &[u8; 7],
        source: Option<MonRef>,
        effect: EffectRef,
        is_secondary: bool,
        is_self: bool,
    ) -> bool {
        if self.mon(t).hp == 0 || !self.mon(t).is_active || self.mon(t).revived {
            return false;
        }
        if self.sides[1 - t.0].pokemon_left == 0 {
            return false;
        }
        // runEvent('ChangeBoost') and, after capping, ('TryBoost'): every
        // handler joins each sort (equal ones draw) before any acts.
        self.event_sort(Event::ChangeBoost, t, source, &[]);
        let mut b = *boosts;
        // ChangeBoost: Contrary.
        if self.has_ability(t, AbilityKind::Contrary) {
            for x in b.iter_mut() {
                *x = -*x;
            }
        }
        self.simple_on_change_boost(t, &mut b);
        // getCappedBoost (entries capped to 0 still produce messages).
        let mut present = [false; 7];
        let cur = self.mon(t).boosts;
        for i in 0..7 {
            if b[i] != 0 {
                present[i] = true;
                b[i] = (cur[i] + b[i]).clamp(-6, 6) - cur[i];
            }
        }
        self.try_boost(t, &mut b, &mut present, source, effect);

        let ident = self.ident(t);
        let mut announced = is_secondary;
        let mut success = false;
        for &i in order {
            let i = i as usize;
            let stat = Boost::ALL[i];
            if !present[i] {
                continue;
            }
            let delta = b[i];
            let before = self.mon(t).boosts[i];
            let after = (before + delta).clamp(-6, 6);
            let by = after - before;
            self.mon_mut(t).boosts[i] = after;
            let msg = if delta < 0 || after == -6 {
                "-unboost"
            } else {
                "-boost"
            };
            if by != 0 {
                success = true;
                match effect {
                    _ if self.belly_drum_boost_message(t, effect) => {}
                    _ if self.anger_point_boost_message(t, effect) => {}
                    EffectRef::Item(it) => {
                        let name = self.dex.item(it).name.clone();
                        log_line!(
                            self,
                            "|{msg}|{ident}|{}|{}|[from] item: {name}",
                            stat.id(),
                            by.abs()
                        );
                    }
                    EffectRef::Ability(a) => {
                        if !announced {
                            let name = self.dex.ability(a).name.clone();
                            log_line!(self, "|-ability|{ident}|{name}|boost");
                            announced = true;
                        }
                        log_line!(self, "|{msg}|{ident}|{}|{}", stat.id(), by.abs());
                    }
                    _ => log_line!(self, "|{msg}|{ident}|{}|{}", stat.id(), by.abs()),
                }
                self.event_sort(Event::AfterEachBoost, t, source, &[]);
                self.after_each_boost(t, by, source);
            } else if matches!(effect, EffectRef::Ability(_)) {
                if is_secondary || is_self {
                    log_line!(self, "|{msg}|{ident}|{}|0", stat.id());
                }
            } else if !is_secondary && !is_self {
                log_line!(self, "|{msg}|{ident}|{}|0", stat.id());
            }
        }
        self.event_sort(Event::AfterBoost, t, source, &[]);
        self.opportunist_on_foe_after_boost(t, &b, &present, order, effect);
        self.mirror_herb_on_foe_after_boost(t, &b, &present, order, effect);
        // AfterBoost: Rattled reacts to Intimidate when `boost.atk` is truthy:
        // the table after capping and TryBoost, so an Attack drop capped to 0
        // (already at -6) or removed does not trigger it.
        if self.has_ability(t, AbilityKind::Rattled)
            && self.is_intimidate(effect)
            && present[Boost::Atk as usize]
            && b[Boost::Atk as usize] != 0
        {
            let mut spe = [0i8; 7];
            spe[Boost::Spe as usize] = 1;
            let a = self.mon(t).ability;
            self.boost(t, &spe, source, EffectRef::Ability(a), false, false);
        }
        // Adrenaline Orb's `onAfterBoost` (the item's handler comes after the ability's):
        // Intimidate reaching the holder uses it up, unless Speed is at +6 or the Attack
        // drop was capped to 0 (a drop that was removed, Hyper Cutter, still counts).
        if self.item_kind(t) == Some(ItemKind::AdrenalineOrb)
            && self.is_intimidate(effect)
            && self.mon(t).boosts[Boost::Spe as usize] != 6
            && !(present[Boost::Atk as usize] && b[Boost::Atk as usize] == 0)
        {
            self.use_item(t);
        }
        self.mark_stat_changes_this_turn(t, &b, &present, success);
        success
    }

    /// Whether the Pokémon's types (an added one included) make it immune to
    /// powder: Showdown `dex.getImmunity('powder', pokemon)` is false.
    pub(crate) fn powder_immune_type(&self, t: MonRef) -> bool {
        let m = self.mon(t);
        m.types
            .iter()
            .chain(std::iter::once(&m.added_type))
            .any(|&x| x != NO_TYPE && self.dex.type_immune_to_effect(x, "powder"))
    }

    /// `TryBoost` handlers: the target's own ability's and the Flower Veils
    /// on its side (`onAllyTryBoost`, its own included), sorted by speed
    /// (ties drawn), each run in turn: a faster ally's Flower Veil blocks a
    /// drop before the target's Mirror Armor sends it back. A suppressed
    /// one still sorts, and does nothing when run.
    fn try_boost(
        &mut self,
        t: MonRef,
        b: &mut Boosts,
        present: &mut [bool; 7],
        source: Option<MonRef>,
        effect: EffectRef,
    ) {
        // The handlers as runEvent collects them (event_sort's order: the
        // target's own, each active Pokémon's ally or foe and onAny ones, then
        // the source's, ability before item), sorted once; then each runs.
        #[derive(Clone, Copy)]
        enum H {
            Own,
            FlowerVeil(MonRef),
            Other,
        }
        let event = Event::TryBoost;
        let mut hs: Small<(H, ModHandler)> = Small::new();
        let push = |b: &Battle, hs: &mut Small<(H, ModHandler)>, h: MonRef, role: Role, tag: H| {
            let m = b.mon(h);
            if let Some(p) = b.dex.ability_handlers[m.ability as usize].priority(event, role) {
                hs.push((tag, ModHandler::new(p, m.speed, SUB_ORDER_ABILITY)));
            }
            if let Some(item) = m.item {
                if let Some(p) = b.dex.item_handlers[item as usize].priority(event, role) {
                    hs.push((H::Other, ModHandler::new(p, m.speed, SUB_ORDER_ITEM)));
                }
            }
        };
        if !self.probe {
            push(self, &mut hs, t, Role::Own, H::Own);
            for side in [t.0, 1 - t.0] {
                let role = if side == t.0 { Role::Ally } else { Role::Foe };
                for slot in 0..self.sides[side].n_active {
                    let Some(h) = self.active(side, slot).filter(|&h| self.mon(h).hp > 0) else {
                        continue;
                    };
                    let tag = if role == Role::Ally
                        && self.raw_ability_kind(h) == AbilityKind::FlowerVeil
                    {
                        H::FlowerVeil(h)
                    } else {
                        H::Other
                    };
                    push(self, &mut hs, h, role, tag);
                    push(self, &mut hs, h, Role::Any, H::Other);
                }
            }
            if let Some(src) = source {
                push(self, &mut hs, src, Role::Source, H::Other);
            }
            if hs.len() > 1 {
                self.speed_sort_by(&mut hs, |a, b| compare_mod(&a.1, &b.1));
            }
        } else {
            hs.push((H::Own, ModHandler::new(0, 0, 0)));
            let mut side: Small<MonRef> = smallvec::smallvec![t];
            side.extend(self.allies_of(t));
            for h in side {
                if self.raw_ability_kind(h) == AbilityKind::FlowerVeil {
                    hs.push((H::FlowerVeil(h), ModHandler::new(0, 0, 0)));
                }
            }
        }
        let mut own_done = false;
        for &(h, _) in hs.iter() {
            match h {
                H::Own if !own_done => {
                    own_done = true;
                    self.own_try_boost(t, b, present, source, effect)
                }
                H::FlowerVeil(h) => self.flower_veil_try_boost(t, h, b, present, source, effect),
                _ => {}
            }
        }
        if !own_done {
            self.own_try_boost(t, b, present, source, effect);
        }
    }

    /// The target's own ability's `onTryBoost`.
    fn own_try_boost(
        &mut self,
        t: MonRef,
        b: &mut Boosts,
        present: &mut [bool; 7],
        source: Option<MonRef>,
        effect: EffectRef,
    ) {
        let ident = self.ident(t);
        let by_other = source != Some(t);
        // No message for a move's secondary effect; Clear Body, White Smoke,
        // Full Metal Body and Big Pecks also keep quiet for Octolock's drop
        // (Flower Veil and the rest don't).
        let quiet = self.effect_has_secondaries(effect);
        let quiet_octolock =
            quiet || matches!(effect, EffectRef::Move(m) if self.dex.mv(m).id == "octolock");
        let dex = self.dex.clone();
        let name = dex.ability(self.mon(t).ability).name.as_str();
        match self.ability_kind(t) {
            AbilityKind::ClearBody if by_other => {
                let mut blocked = false;
                for i in 0..7 {
                    if present[i] && b[i] < 0 {
                        present[i] = false;
                        blocked = true;
                    }
                }
                if blocked && !quiet_octolock {
                    log_line!(
                        self,
                        "|-fail|{ident}|unboost|[from] ability: {name}|[of] {ident}"
                    );
                }
            }
            AbilityKind::HyperCutter if by_other => {
                let i = Boost::Atk as usize;
                if present[i] && b[i] < 0 {
                    present[i] = false;
                    if !quiet {
                        log_line!(
                            self,
                            "|-fail|{ident}|unboost|atk|[from] ability: {name}|[of] {ident}"
                        );
                    }
                }
            }
            AbilityKind::BigPecks | AbilityKind::KeenEye if by_other => {
                self.run_try_boost(t, b, present, effect, quiet_octolock)
            }
            AbilityKind::IntimidateImmune => {
                let i = Boost::Atk as usize;
                if self.is_intimidate(effect) && present[i] && b[i] != 0 {
                    present[i] = false;
                    log_line!(
                        self,
                        "|-fail|{ident}|unboost|atk|[from] ability: {name}|[of] {ident}"
                    );
                }
            }
            AbilityKind::MirrorArmor if by_other && !self.is_mirror_armor(effect) => {
                // Each drop (unless already at -6) bounces back at its source.
                if let Some(src) = source {
                    let a = self.mon(t).ability;
                    for i in 0..7 {
                        if !present[i] || b[i] >= 0 || self.mon(t).boosts[i] == -6 {
                            continue;
                        }
                        present[i] = false;
                        if self.mon(src).hp > 0 {
                            let mut back = [0i8; 7];
                            back[i] = b[i];
                            log_line!(self, "|-ability|{ident}|Mirror Armor");
                            self.boost(src, &back, Some(t), EffectRef::Ability(a), true, false);
                        }
                    }
                }
            }
            AbilityKind::GuardDog => {
                let i = Boost::Atk as usize;
                if self.is_intimidate(effect) && present[i] && b[i] != 0 {
                    present[i] = false;
                    let mut up = [0i8; 7];
                    up[i] = 1;
                    let a = self.mon(t).ability;
                    self.boost(t, &up, Some(t), EffectRef::Ability(a), false, true);
                }
            }
            _ => {}
        }
    }

    /// Flower Veil's `onAllyTryBoost` (the holder's own side, itself
    /// included): Grass types are safe from others' drops.
    fn flower_veil_try_boost(
        &mut self,
        t: MonRef,
        holder: MonRef,
        b: &mut Boosts,
        present: &mut [bool; 7],
        source: Option<MonRef>,
        effect: EffectRef,
    ) {
        if source == Some(t) || !self.has_ability(holder, AbilityKind::FlowerVeil) {
            return;
        }
        let grass = self
            .dex
            .type_id("Grass")
            .map(|g| self.has_type_of(t, g))
            .unwrap_or(false);
        if !grass {
            return;
        }
        let mut blocked = false;
        for i in 0..7 {
            if present[i] && b[i] < 0 {
                present[i] = false;
                blocked = true;
            }
        }
        if blocked && !self.effect_has_secondaries(effect) {
            let (ti, hi) = (self.ident(t), self.ident(holder));
            log_line!(self, "|-block|{ti}|ability: Flower Veil|[of] {hi}");
        }
    }

    /// `AfterEachBoost`: Defiant and Competitive answer a foe's stat drop.
    fn after_each_boost(&mut self, t: MonRef, by: i8, source: Option<MonRef>) {
        if by >= 0 {
            return;
        }
        let Some(src) = source else { return };
        if src.0 == t.0 {
            return;
        }
        if let AbilityKind::StatDropReaction(stat) = self.ability_kind(t) {
            let mut up = [0i8; 7];
            up[stat as usize] = 2;
            let a = self.mon(t).ability;
            self.boost(t, &up, Some(t), EffectRef::Ability(a), false, true);
        }
    }

    /// `Immunity` to weather damage from abilities.
    pub(crate) fn ability_weather_immune(&self, r: MonRef, w: Weather) -> bool {
        w == Weather::Sand
            && matches!(
                self.ability_id(r),
                "sandrush" | "overcoat" | "sandveil" | "sandforce"
            )
    }

    // ------------------------------------------------------------ priority, type, targets

    /// The move's priority after `ModifyPriority` (Prankster, Gale Wings).
    pub(crate) fn move_priority(&self, r: MonRef, mv: &Move) -> i8 {
        if let Some((h, id, p)) = self.priority_override {
            if h == r && id == mv.idx {
                return p;
            }
        }
        let m = self.mon(r);
        // The move's own onModifyPriority: Grassy Glide.
        if self.dex.move_kind[mv.idx as usize] == crate::kinds::MoveKind::GrassyGlide
            && self.field.terrain == Some(crate::state::Terrain::Grassy)
            && self.is_grounded(r)
        {
            return mv.priority + 1;
        }
        // The ModifyPriority event finds no handlers on a fainted Pokémon,
        // whose move stays queued until its turn comes.
        if m.fainted || !m.is_active {
            return mv.priority;
        }
        // The raw ability first: most have no priority handler, and then
        // whether it is suppressed does not matter.
        match self.raw_ability_kind(r) {
            AbilityKind::Prankster
                if mv.category == Category::Status && !self.ability_ignored(r) =>
            {
                mv.priority + 1
            }
            AbilityKind::GaleWings
                if self.dex.type_names[mv.type_ as usize] == "Flying"
                    && m.hp == m.maxhp
                    && !self.ability_ignored(r) =>
            {
                mv.priority + 1
            }
            _ => mv.priority,
        }
    }

    /// Whether a status move gets Prankster's boost (Dark types ignore it).
    pub(crate) fn prankster_boosted(&self, r: MonRef, mv: &Move) -> bool {
        if let Some(boosted) = self.called_prankster_boosted(r, mv.idx) {
            return boosted;
        }
        self.has_ability(r, AbilityKind::Prankster) && mv.category == Category::Status
    }

    /// `ModifyType` from abilities: -ate abilities and Liquid Voice. Returns the
    /// new type and whether an -ate ability changed it (for its power boost).
    pub(crate) fn ability_move_type(
        &self,
        r: MonRef,
        mv: &Move,
        move_type: TypeId,
    ) -> (TypeId, bool) {
        match self.ability_kind(r) {
            AbilityKind::TypeChange(t)
                if self.dex.type_names[move_type as usize] == "Normal"
                    && !matches!(
                        mv.id.as_str(),
                        "judgment"
                            | "multiattack"
                            | "naturalgift"
                            | "revelationdance"
                            | "technoblast"
                            | "terrainpulse"
                            | "weatherball"
                    ) =>
            {
                (t, true)
            }
            AbilityKind::LiquidVoice if mv.has(MoveFlag::Sound) => {
                (self.dex.ids.types.water.unwrap_or(move_type), false)
            }
            _ => (move_type, false),
        }
    }

    /// The sort of `runEvent(event, target, source)` over ability and item
    /// handlers, from their callbacks in the data: `on{event}` on the
    /// target, `onSource{event}` on the source, `onAlly{event}` on the
    /// target's side (itself included), `onFoe{event}` on its foes and
    /// `onAny{event}` everywhere, plus `extra` (volatiles, conditions). Only
    /// the order's draws matter: equal handlers shuffle, and the engine
    /// applies their effects where it models them (chained modifiers give
    /// the same result in any order).
    pub(crate) fn event_sort(
        &mut self,
        event: Event,
        target: MonRef,
        source: Option<MonRef>,
        extra: &[ModHandler],
    ) {
        // `accuracy_chain` reads the order the last ModifyAccuracy sort drew.
        if event == Event::ModifyAccuracy {
            self.accuracy_order.clear();
        }
        // Only the sort's draws matter, and a read-only calculation makes none (unless the declared-state layer asks to see them).
        if self.probe && !self.probe_sorts {
            return;
        }
        // With neither on the field (Future Sight on a Pokémon revived in its slot, its user gone)
        // only the source's handlers and the field's are left, and no two of them are equal.
        if !self.collects(target, source) {
            return;
        }
        // Without two handlers there is no sort, so no draw: count, as an
        // upper bound, the effects below with a handler for the event in
        // any role.
        let immunity_vols = if event == Event::Immunity {
            let v = &self.mon(target).vol;
            usize::from(v.magnet_rise > 0)
                + usize::from(
                    v.charging
                        .is_some_and(|c| matches!(self.dex.mv(c).id.as_str(), "dive" | "dig")),
                )
        } else {
            0
        };
        // The conditions of the dex with a handler for the event that are in force: the field's
        // weather and pseudo-weathers (no speed, subOrder 5), the side's and the Pokémon's status.
        let conditions = self.condition_handlers(event, target);
        if extra.len()
            + immunity_vols
            + conditions.len()
            + self.event_handler_bound(event, target, source)
            < 2
        {
            return;
        }
        let mut hs: ArrayVec<ModHandler, MAX_SORTED_HANDLERS> = ArrayVec::new();
        // `findEventHandlers`' order, which the sort's swaps carry into the order of equal
        // handlers: the target's status (subOrder 0), volatiles, ability and item, its side and its
        // foes, the source's, then the conditions of the side and the field.
        let (status, around): (ArrayVec<ModHandler, 2>, ArrayVec<ModHandler, 2>) =
            conditions.into_iter().partition(|h| h.sub_order == 0);
        hs.extend(status);
        hs.extend(extra.iter().copied());
        // Immunity: the target's volatiles with an onImmunity handler (Magnet
        // Rise, and Dig or Dive while charging), in the order they were added.
        if event == Event::Immunity {
            let m = self.mon(target);
            let v = &m.vol;
            let mut vols: ArrayVec<u32, 2> = ArrayVec::new();
            if v.magnet_rise > 0 {
                vols.push(v.added[crate::state::ResidualVol::MagnetRise as usize]);
            }
            if v.charging
                .is_some_and(|c| matches!(self.dex.mv(c).id.as_str(), "dive" | "dig"))
            {
                vols.push(v.added[crate::state::ResidualVol::Charging as usize]);
            }
            vols.sort_unstable();
            for _ in vols {
                hs.push(ModHandler::new(0, m.speed, 2));
            }
        }
        self.push_event_handlers(&mut hs, event, Role::Own, target);
        for s in [target.0, 1 - target.0] {
            let side_role = if s == target.0 { Role::Ally } else { Role::Foe };
            for slot in 0..self.sides[s].n_active {
                let Some(h) = self.active(s, slot).filter(|&h| self.mon(h).hp > 0) else {
                    continue;
                };
                self.push_side_event_handlers(&mut hs, event, side_role, h);
            }
        }
        if let Some(src) = source {
            self.push_event_handlers(&mut hs, event, Role::Source, src);
        }
        hs.extend(around);
        if hs.len() > 1 {
            self.speed_sort_by(&mut hs, compare_mod);
        }
        if event == Event::ModifyAccuracy {
            self.accuracy_order.extend(hs.iter().map(|h| h.tag));
        }
    }

    /// The handlers of the dex's conditions that are in force and have one for `event`, for the
    /// events `event_sort` stands for: Gravity (`ModifyAccuracy`), the Sun (`Immunity`) and
    /// paralysis and Tailwind (`ModifySpe`). The presence is the engine's state, the priority and
    /// whether there is a handler at all the dex's. Each holds a place in Showdown's list and ties
    /// with nothing of another subOrder, but it is in the `len` of every shuffle.
    fn condition_handlers(&self, event: Event, target: MonRef) -> ArrayVec<ModHandler, 2> {
        use crate::dex::events::Role;
        let mut out = ArrayVec::new();
        let m = self.mon(target);
        let mut push = |id: &str, speed: i32, sub: u32, on: bool| {
            if on {
                if let Some(p) = self.dex.condition_priority(id, event, Role::Own) {
                    out.push(ModHandler::new(p, speed, sub));
                }
            }
        };
        match event {
            Event::ModifyAccuracy => push("gravity", 0, 5, self.field.gravity > 0),
            Event::Immunity => push(
                "sunnyday",
                0,
                5,
                self.field.weather == Some(crate::state::Weather::Sun),
            ),
            Event::ModifySpe => {
                push("par", m.speed, 0, m.status == Status::Par);
                push("tailwind", 0, 4, self.sides[target.0].conds.tailwind > 0);
            }
            _ => {}
        }
        out
    }

    /// An upper bound on the ability and item handlers `event_sort`
    /// collects: those of the target, the source and every active Pokémon
    /// with a handler for `event` in any role.
    #[inline]
    fn event_handler_bound(&self, event: Event, target: MonRef, source: Option<MonRef>) -> usize {
        let count = |m: &crate::state::Mon| -> usize {
            let a = self.dex.ability_handlers[m.ability as usize].has_event(event) as usize;
            let i = m
                .item
                .is_some_and(|i| self.dex.item_handlers[i as usize].has_event(event))
                as usize;
            a + i
        };
        let mut n = count(self.mon(target));
        if let Some(src) = source {
            n += count(self.mon(src));
        }
        for side in &self.sides {
            let k = side.n_active.min(side.mons.len());
            for m in &side.mons[..k] {
                n += count(m);
            }
        }
        n
    }

    /// Adds `h`'s ability and item handlers for `event` in `role` to an
    /// event's sort (abilities sort ahead of items at equal priority and speed).
    #[inline(always)]
    fn push_event_handlers<const N: usize>(
        &self,
        hs: &mut ArrayVec<ModHandler, N>,
        event: Event,
        role: Role,
        h: MonRef,
    ) {
        let m = self.mon(h);
        if let Some(p) = self.dex.ability_handlers[m.ability as usize].priority(event, role) {
            hs.push(ModHandler::new(p, m.speed, SUB_ORDER_ABILITY).tagged(handler_tag(h, false)));
        }
        if let Some(item) = m.item {
            if let Some(p) = self.dex.item_handlers[item as usize].priority(event, role) {
                hs.push(ModHandler::new(p, m.speed, SUB_ORDER_ITEM).tagged(handler_tag(h, true)));
            }
        }
    }

    /// `push_event_handlers` for a Pokémon on the field: its `role` (ally
    /// or foe) handlers, then its `onAny` ones, ability before item in each.
    #[inline(always)]
    fn push_side_event_handlers<const N: usize>(
        &self,
        hs: &mut ArrayVec<ModHandler, N>,
        event: Event,
        role: Role,
        h: MonRef,
    ) {
        let m = self.mon(h);
        let ability = &self.dex.ability_handlers[m.ability as usize];
        let item = m.item.map(|i| &self.dex.item_handlers[i as usize]);
        for role in [role, Role::Any] {
            if let Some(p) = ability.priority(event, role) {
                hs.push(
                    ModHandler::new(p, m.speed, SUB_ORDER_ABILITY).tagged(handler_tag(h, false)),
                );
            }
            if let Some(p) = item.and_then(|item| item.priority(event, role)) {
                hs.push(ModHandler::new(p, m.speed, SUB_ORDER_ITEM).tagged(handler_tag(h, true)));
            }
        }
    }

    /// `runEvent('TryAddVolatile', t)`: every handler joins the sort before
    /// any acts, so equal ones draw: the target's ability, its side's
    /// `onAllyTryAddVolatile` (itself included) and the foes'
    /// `onFoeTryAddVolatile`, every `onAnyTryAddVolatile`, Misty or Electric
    /// Terrain, Safeguard and the target's Focus Punch volatile. They are
    /// ordered as `comparePriority` does (order, priority, Speed, then the
    /// `resolvePriority` subOrder of the effect type: the terrain 0, a
    /// condition 2, a side condition 4, an ability 7); a holder's Speed counts,
    /// a field or side effect has none (0), so in Trick Room, where Speed is
    /// negative, they act before every ability. Returns them in that order;
    /// the caller applies each in turn until one stops the volatile.
    pub(crate) fn try_add_volatile_handlers(&mut self, t: MonRef) -> Small<TavHandler> {
        // `addVolatile` asks `runStatusImmunity` first: the Immunity event, whose sort draws between
        // the two volatiles of an underground Pokémon with Magnet Rise.
        self.event_sort(Event::Immunity, t, None, &[]);
        let event = Event::TryAddVolatile;
        let mut hs: Small<(ModHandler, TavHandler)> = Small::new();
        let handlers = |h: MonRef| &self.dex.ability_handlers[self.mon(h).ability as usize];
        // The collection order is `findEventHandlers`': the target's own handlers (its volatiles,
        // here Focus Punch's, then its ability), the allies' and its own `onAlly` and `onAny`,
        // the foes' `onFoe` and `onAny`, then the side conditions (Safeguard) and the field
        // (the terrain). The sort that follows is a selection sort whose swaps, and the shuffle of
        // a tied run, depend on this initial order.
        if self.mon(t).vol.focus_punch.is_some() {
            let p = self
                .dex
                .condition_priority("focuspunch", event, Role::Own)
                .unwrap_or(0);
            hs.push((
                ModHandler::new(p, self.mon(t).speed, 2),
                TavHandler::FocusPunch,
            ));
        }
        if let Some(p) = handlers(t).priority(event, Role::Own) {
            hs.push((
                ModHandler::new(p, self.mon(t).speed, SUB_ORDER_ABILITY),
                TavHandler::Ability(t, Role::Own),
            ));
        }
        for s in [t.0, 1 - t.0] {
            let side_role = if s == t.0 { Role::Ally } else { Role::Foe };
            for slot in 0..self.sides[s].n_active {
                let Some(h) = self.active(s, slot).filter(|&h| self.mon(h).hp > 0) else {
                    continue;
                };
                for role in [side_role, Role::Any] {
                    if let Some(p) = handlers(h).priority(event, role) {
                        hs.push((
                            ModHandler::new(p, self.mon(h).speed, SUB_ORDER_ABILITY),
                            TavHandler::Ability(h, role),
                        ));
                    }
                }
            }
        }
        // Safeguard (a side condition, subOrder 4), then the terrain (subOrder 0).
        if self.side_extras[t.0].safeguard > 0 {
            let p = self
                .dex
                .condition_priority("safeguard", event, Role::Own)
                .unwrap_or(0);
            hs.push((ModHandler::new(p, 0, 4), TavHandler::Safeguard));
        }
        if matches!(self.field.terrain, Some(Terrain::Misty | Terrain::Electric)) {
            hs.push((ModHandler::new(0, 0, 0), TavHandler::Terrain));
        }
        if hs.len() > 1 {
            self.speed_sort_by(&mut hs, |a, b| compare_mod(&a.0, &b.0));
        }
        hs.into_iter().map(|(_, h)| h).collect()
    }

    /// The holders of the ability handlers of `try_add_volatile_handlers`, in order
    /// (callers that only need the sort's draws, and Aroma Veil's holders).
    pub(crate) fn try_add_volatile_sort(&mut self, t: MonRef) -> Small<MonRef> {
        self.try_add_volatile_handlers(t)
            .into_iter()
            .filter_map(|h| match h {
                TavHandler::Ability(holder, _) => Some(holder),
                _ => None,
            })
            .collect()
    }

    /// `RedirectTarget`: Lightning Rod and Storm Drain draw single-target moves
    /// of their type. Returns the new target, announcing the redirection.
    pub(crate) fn redirect_target(
        &mut self,
        src: MonRef,
        target: MonRef,
        move_type: TypeId,
    ) -> MonRef {
        // Follow Me and Rage Powder (priority 1).
        let mut centers: Small<(MonRef, i32)> = self
            .foes_of(src)
            .into_iter()
            .filter(|&h| self.mon(h).vol.follow_me || self.mon(h).vol.rage_powder)
            .map(|h| (h, self.mon(h).speed))
            .collect();
        // compareRedirectOrder: speed, then the older ability state.
        centers.sort_by_key(|&(h, s)| (-(s as i64), self.mon(h).ability_order));
        for (h, _) in centers {
            // Rage Powder doesn't draw a Pokémon immune to powder: it asks `runStatusImmunity`,
            // the type first, then the Immunity event (Overcoat).
            if !self.mon(h).vol.follow_me {
                let natural = self
                    .types_of(src)
                    .iter()
                    .any(|&t| self.dex.type_immune_to_effect(t, "powder"));
                if natural {
                    continue;
                }
                self.event_sort(Event::Immunity, src, None, &[]);
                if self.has_ability(src, AbilityKind::Overcoat) {
                    continue;
                }
            }
            self.smart_target = false;
            return h;
        }
        let mut holders: Small<(MonRef, i32)> = self
            .all_active()
            .into_iter()
            .filter(|&h| h != src)
            .filter(|&h| matches!(self.ability_kind(h), AbilityKind::Absorb { type_, redirect: true, .. } if type_ == move_type))
            .map(|h| (h, self.mon(h).speed))
            .collect();
        if holders.is_empty() {
            // Counter's redirection comes last (priority -1).
            return self.counter_on_redirect_target(src, target);
        }
        holders.sort_by_key(|&(h, speed)| (-(speed as i64), self.mon(h).ability_order));
        self.smart_target = false;
        let holder = holders[0].0;
        if holder != target {
            let hi = self.ident(holder);
            let name = self.ability_name(holder);
            log_line!(self, "|-activate|{hi}|ability: {name}");
        }
        holder
    }

    /// Showdown's `runEvent('TryMove', user, target, move)`: `onAnyTryMove`
    /// on the user's side (Damp), then `onFoeTryMove` and `onAnyTryMove` on
    /// its foes (Armor Tail, Queenly Majesty, Damp). Every handler present
    /// joins the sort, so equal ones draw; the first that blocks stops the
    /// move. Returns whether it was blocked.
    pub(crate) fn run_try_move(
        &mut self,
        src: MonRef,
        target: MonRef,
        mv: &Move,
        line: usize,
    ) -> bool {
        let mut hs: Small<(Option<MonRef>, ModHandler)> = Small::new();
        if self.mon(src).vol.metronome.is_some() {
            // The Metronome volatile's handler (priority -2) is the user's own: first in the list.
            hs.push((None, ModHandler::new(-2, self.mon(src).speed, 2)));
        }
        for s in [src.0, 1 - src.0] {
            for slot in 0..self.sides[s].n_active {
                let Some(h) = self.active(s, slot).filter(|&h| self.mon(h).hp > 0) else {
                    continue;
                };
                let a = &self.dex.ability_handlers[self.mon(h).ability as usize];
                // No ability's onFoeTryMove or onAnyTryMove sets a priority.
                let key = ModHandler::new(0, self.mon(h).speed, SUB_ORDER_ABILITY);
                if s != src.0 && a.has(Event::TryMove, Role::Foe) {
                    hs.push((Some(h), key));
                }
                if a.has(Event::TryMove, Role::Any) {
                    hs.push((Some(h), key));
                }
            }
        }
        if hs.len() > 1 {
            self.speed_sort_by(&mut hs, |a, b| compare_mod(&a.1, &b.1));
        }
        let priority = self.probe_priority(src, mv);
        let unblockable = matches!(mv.target, Target::FoeSide)
            || (mv.target == Target::All
                && !matches!(mv.id.as_str(), "perishsong" | "flowershield" | "rototiller"));
        for &(h, _) in hs.iter() {
            let Some(h) = h else {
                self.metronome_on_try_move(src, mv);
                continue;
            };
            let blocks = match self.ability_kind(h) {
                AbilityKind::PriorityBlock => {
                    !unblockable && priority > 0 && (target.0 == h.0 || mv.target == Target::All)
                }
                AbilityKind::Damp => matches!(
                    mv.id.as_str(),
                    "explosion" | "mindblown" | "mistyexplosion" | "selfdestruct"
                ),
                _ => false,
            };
            if blocks {
                self.attr_move_line(line, "[still]");
                let hi = self.ident(h);
                let si = self.ident(src);
                let name = self.ability_name(h);
                log_line!(self, "|cant|{hi}|ability: {name}|{}|[of] {si}", mv.name);
                return true;
            }
        }
        false
    }

    /// Extra PP that Pressure takes from a move aimed at its holder.
    pub(crate) fn pressure_pp(&self, src: MonRef, mv: &Move, targets: &[MonRef]) -> u8 {
        // `mustpressure` moves (Imprison...) count every foe, whatever they target.
        let pressured: ActiveList = match mv.target {
            _ if mv.has(MoveFlag::MustPressure) => self.foes_of(src),
            Target::FoeSide => ActiveList::new(),
            Target::All => self.foes_of(src),
            Target::AllySide | Target::AllyTeam => ActiveList::new(),
            _ => targets.iter().copied().collect(),
        };
        pressured
            .iter()
            // A fainted target (Future Sight aimed at it) isn't active, so its
            // ability is ignored.
            .filter(|&&t| {
                t.0 != src.0
                    && self.collects_handlers(t)
                    && self.has_ability(t, AbilityKind::Pressure)
            })
            .count() as u8
    }

    /// `TryHit` ability handlers on a target (after Psychic Terrain and Protect).
    /// Returns true when the move is stopped for this target.
    pub(crate) fn ability_try_hit(
        &mut self,
        src: MonRef,
        t: MonRef,
        mv: &Move,
        move_type: TypeId,
    ) -> bool {
        if t == src || !self.ability_try_hit_blocks(src, t, mv, move_type) {
            return false;
        }
        let ti = self.ident(t);
        let name = self.ability_name(t);
        match self.ability_kind(t) {
            AbilityKind::GoodAsGold if mv.category == Category::Status => {
                log_line!(self, "|-immune|{ti}|[from] ability: Good as Gold");
                true
            }
            AbilityKind::Absorb { type_, effect, .. } if type_ == move_type => {
                let a = self.mon(t).ability;
                let done = match effect {
                    AbsorbEffect::Boost(stat, n) => {
                        let mut b = [0i8; 7];
                        b[stat as usize] = n;
                        self.boost(t, &b, Some(src), EffectRef::Ability(a), false, false)
                    }
                    AbsorbEffect::Heal => {
                        let amount = (self.mon(t).maxhp as u32 / 4).max(1);
                        let si = self.ident(src);
                        self.heal(t, amount, &format!("|[from] ability: {name}|[of] {si}")) > 0
                    }
                    AbsorbEffect::FlashFire => {
                        if self.mon(t).vol.flash_fire {
                            false
                        } else {
                            self.try_add_volatile_sort(t);
                            self.mon_mut(t).vol.flash_fire = true;
                            log_line!(self, "|-start|{ti}|ability: Flash Fire");
                            true
                        }
                    }
                };
                if !done {
                    log_line!(self, "|-immune|{ti}|[from] ability: {name}");
                }
                true
            }
            AbilityKind::Sturdy if mv.ohko.is_some() => {
                log_line!(self, "|-immune|{ti}|[from] ability: Sturdy");
                true
            }
            AbilityKind::Soundproof if mv.has(MoveFlag::Sound) => {
                log_line!(self, "|-immune|{ti}|[from] ability: Soundproof");
                true
            }
            AbilityKind::Bulletproof if mv.has(MoveFlag::Bullet) => {
                log_line!(self, "|-immune|{ti}|[from] ability: Bulletproof");
                true
            }
            // Only when the target isn't already immune to powder (a Grass
            // type, Forest's Curse included): `getImmunity('powder', target)`.
            AbilityKind::Overcoat if mv.has(MoveFlag::Powder) && !self.powder_immune_type(t) => {
                log_line!(self, "|-immune|{ti}|[from] ability: Overcoat");
                true
            }
            AbilityKind::IntimidateImmune
                if self.ability_id(t) == "oblivious"
                    && matches!(
                        self.dex.move_kind[mv.idx as usize],
                        crate::kinds::MoveKind::Taunt | crate::kinds::MoveKind::Attract
                    ) =>
            {
                log_line!(self, "|-immune|{ti}|[from] ability: Oblivious");
                true
            }
            AbilityKind::Telepathy if t.0 == src.0 && mv.category != Category::Status => {
                log_line!(self, "|-activate|{ti}|ability: Telepathy");
                true
            }
            _ => self.ability_on_try_hit(src, t, move_type),
        }
    }

    /// Whether a `TryHit` ability handler of `t` stops `src`'s move
    /// ([`Battle::ability_try_hit`]'s cases, without their effects): Good as
    /// Gold, the absorbing abilities (Volt Absorb, Flash Fire, Sap Sipper...),
    /// Sturdy against a one-hit KO, Soundproof, Bulletproof, Overcoat,
    /// Oblivious, Telepathy and Dry Skin.
    pub(crate) fn ability_try_hit_blocks(
        &self,
        src: MonRef,
        t: MonRef,
        mv: &Move,
        move_type: TypeId,
    ) -> bool {
        if t == src {
            return false;
        }
        match self.ability_kind(t) {
            AbilityKind::GoodAsGold => mv.category == Category::Status,
            AbilityKind::Absorb { type_, .. } if type_ == move_type => true,
            AbilityKind::Sturdy if mv.ohko.is_some() => true,
            AbilityKind::Soundproof if mv.has(MoveFlag::Sound) => true,
            AbilityKind::Bulletproof if mv.has(MoveFlag::Bullet) => true,
            AbilityKind::Overcoat if mv.has(MoveFlag::Powder) && !self.powder_immune_type(t) => {
                true
            }
            AbilityKind::IntimidateImmune
                if self.ability_id(t) == "oblivious"
                    && matches!(
                        self.dex.move_kind[mv.idx as usize],
                        crate::kinds::MoveKind::Taunt | crate::kinds::MoveKind::Attract
                    ) =>
            {
                true
            }
            AbilityKind::Telepathy if t.0 == src.0 && mv.category != Category::Status => true,
            _ => {
                self.has_ability(t, AbilityKind::DrySkin)
                    && Some(move_type) == self.dex.ids.types.water
            }
        }
    }

    /// Whether type immunity is ignored for this move (Scrappy on Normal and
    /// Fighting moves).
    pub(crate) fn ignores_type_immunity(&self, src: MonRef, move_type: TypeId) -> bool {
        self.ability_id(src) == "scrappy"
            && matches!(
                self.dex.type_names[move_type as usize].as_str(),
                "Normal" | "Fighting"
            )
    }

    // ------------------------------------------------------------ modifiers

    /// `ModifySTAB`: Adaptability.
    pub(crate) fn stab_modifier(&self, src: MonRef, move_type: TypeId) -> Option<(u32, u32)> {
        // "The ??? type never gets STAB": Struggle from a user Burn Up left
        // `???`.
        if Some(move_type) == self.dex.ids.types.typeless || !self.has_type_of(src, move_type) {
            return None;
        }
        if self.has_ability(src, AbilityKind::Adaptability) {
            Some((2, 1))
        } else {
            Some((3, 2))
        }
    }

    /// Whether the user has Infiltrator now. What a move in use bypasses is `Move::infiltrates`,
    /// set once for all its hits.
    pub(crate) fn infiltrates(&self, src: MonRef) -> bool {
        self.has_ability(src, AbilityKind::Infiltrator)
    }

    /// `CriticalHit`: Battle Armor and Shell Armor prevent critical hits.
    pub(crate) fn crit_blocked(&self, tgt: MonRef) -> bool {
        self.has_ability(tgt, AbilityKind::CritImmune)
    }

    /// `SourceModifyAccuracy` from the user's ability (priority -1): Compound
    /// Eyes, Hustle on physical moves.
    pub(crate) fn ability_accuracy_mod(&self, src: MonRef, mv: &Move) -> Option<(u32, u32)> {
        match self.ability_kind(src) {
            AbilityKind::CompoundEyes => Some((5325, 4096)),
            AbilityKind::Hustle if mv.category == Category::Physical => Some((3277, 4096)),
            _ => None,
        }
    }

    /// The `Damage` event from abilities for damage from a move: Sturdy.
    pub(crate) fn ability_damage_event(&mut self, t: MonRef, amount: u32) -> u32 {
        let (hp, maxhp) = (self.mon(t).hp, self.mon(t).maxhp);
        if self.has_ability(t, AbilityKind::Sturdy) && hp == maxhp && amount >= hp as u32 {
            let ti = self.ident(t);
            log_line!(self, "|-ability|{ti}|Sturdy");
            return hp as u32 - 1;
        }
        amount
    }

    /// Rock Head: no recoil.
    pub(crate) fn blocks_recoil(&self, r: MonRef) -> bool {
        self.has_ability(r, AbilityKind::RockHead)
    }

    /// `AfterUseItem`: Unburden.
    pub(crate) fn after_use_item(&mut self, r: MonRef) {
        if self.has_ability(r, AbilityKind::Unburden) && !self.mon(r).vol.unburden {
            self.try_add_volatile_sort(r);
            self.mon_mut(r).vol.unburden = true;
        }
    }

    /// Unnerve on the field stops this Pokémon from eating berries.
    pub(crate) fn unnerved(&self, r: MonRef) -> bool {
        // Only once its start has run (`effectState.unnerved`): a berry
        // eaten in the Update after a switch, before runSwitch, gets through.
        self.foes_of(r).iter().any(|&f| {
            self.has_ability(f, AbilityKind::Unnerve)
                && self.mon(f).ability_state.unnerved == Some(true)
        })
    }

    // ------------------------------------------------------------ residual

    /// Speed Boost's residual handler (order 28, subOrder 2).
    pub(crate) fn speed_boost(&mut self, r: MonRef) {
        if self.has_ability(r, AbilityKind::SpeedBoost) && self.mon(r).active_turns > 0 {
            let mut b = [0i8; 7];
            b[Boost::Spe as usize] = 1;
            let a = self.mon(r).ability;
            self.boost(r, &b, None, EffectRef::Ability(a), false, false);
        }
    }

    /// `suppressingAbility(target)`: the move in use ignores abilities
    /// (Mold Breaker) and its user is not the target.
    pub(crate) fn suppressing_ability(&self, target: MonRef) -> bool {
        self.ability_breaker
            .is_some_and(|u| u != target && self.mon(u).is_active && !self.mon(u).fainted)
            && !self.has_item(target, "abilityshield")
    }

    /// The ability can't be suppressed (`cantsuppress`).
    #[inline]
    pub(crate) fn cant_suppress(&self, r: MonRef) -> bool {
        self.dex.ability(self.mon(r).ability).cant_suppress
    }

    /// Showdown `ignoringAbility` from Gastro Acid (none of this format's
    /// abilities is Neutralizing Gas). Handler collection for a sort keeps it.
    #[inline]
    pub(crate) fn ignoring_ability(&self, r: MonRef) -> bool {
        !self.turn_state.sorting && self.mon(r).vol.gastro_acid && !self.cant_suppress(r)
    }

    /// Showdown `ignoringItem` from Klutz (no item here has `ignoreKlutz`).
    #[inline]
    pub(crate) fn ignoring_item(&self, r: MonRef) -> bool {
        // Magic Room and Klutz (`ignoringItem`).
        !self.turn_state.sorting
            && (self.field.magic_room > 0 || self.has_ability(r, AbilityKind::Klutz))
    }

    /// The held item's kind however it is ignored (a Pokémon off the field
    /// still has its item, and its handlers still join a sort).
    pub(crate) fn raw_item_kind(&self, r: MonRef) -> Option<ItemKind> {
        self.mon(r).item.map(|i| self.dex.item_kind[i as usize])
    }

    /// The held item's kind, Klutz or not (`getItem()`): the Choice lock
    /// reads it, and only stops enforcing itself while the item is ignored.
    pub(crate) fn held_item_kind(&self, r: MonRef) -> Option<ItemKind> {
        if self.mon(r).revived {
            return None;
        }
        self.mon(r).item.map(|i| self.dex.item_kind[i as usize])
    }

    /// Sticky Hold's `onTakeItem`, run when `taker` (`takeItem(source)`; none
    /// for a bare `takeItem()`) removes the item of `holder`: another
    /// Pokémon's move or ability can't, and Knock Off never can. Announces
    /// itself; true when the item stays.
    pub(crate) fn sticky_hold_on_take_item(
        &mut self,
        holder: MonRef,
        taker: Option<MonRef>,
        knock_off: bool,
    ) -> bool {
        let m = self.mon(holder);
        if !self.has_ability(holder, AbilityKind::StickyHold)
            || m.hp == 0
            || !(taker.is_some_and(|x| x != holder) || knock_off)
            || m.item.is_some_and(|i| self.dex.item(i).id == "stickybarb")
        {
            return false;
        }
        let hi = self.ident(holder);
        log_line!(self, "|-activate|{hi}|ability: Sticky Hold");
        true
    }

    /// Magnetic Flux's onHitSide: +1 Def and SpD to each Pokémon on the
    /// user's side with Plus or Minus; false (the move fails) without one.
    pub(crate) fn magnetic_flux_on_hit_side(&mut self, r: MonRef, mv: &Move) -> bool {
        let targets: Small<MonRef> = (0..self.sides[r.0].n_active)
            .filter_map(|sl| self.active(r.0, sl))
            .filter(|&a| self.mon(a).hp > 0 && !self.mon(a).fainted)
            .filter(|&a| matches!(self.ability_id(a), "plus" | "minus"))
            .collect();
        let mut did = false;
        for t in targets {
            let mut b = [0i8; 7];
            b[Boost::Def as usize] = 1;
            b[Boost::Spd as usize] = 1;
            did = self.boost(t, &b, Some(r), EffectRef::Move(mv.idx), false, true) || did;
        }
        did
    }

    /// Pollen Puff aimed at an ally: its onTryHit turns the move into a heal
    /// (no damage, `infiltrates`), which runs like a status move.
    pub(crate) fn ally_puff_on_try_hit(
        &self,
        src: MonRef,
        targets: &[MonRef],
        kind: MoveKind,
    ) -> bool {
        kind == MoveKind::PollenPuff && targets.first().is_some_and(|&t| t.0 == src.0 && t != src)
    }

    /// The turn's start (`endTurn`'s loop): an apparentType that differs
    /// from the real types is brought up to date with a silent `typechange`.
    /// Showdown checks `pokemon.illusion || pokemon`: a disguised Pokémon
    /// checks the teammate it appears as (an active ally's stale type is
    /// caught up under the disguised Pokémon's name, before the ally's own
    /// turn in the loop), and its own stale type waits until the disguise
    /// breaks.
    pub(crate) fn sync_apparent_type(&mut self, r: MonRef) {
        let seen = self
            .mon(r)
            .illusion
            .as_ref()
            .and_then(|n| self.sides[r.0].mons.iter().position(|x| *x.name == **n))
            .map_or(r, |i| (r.0, i));
        let Some((apparent, real)) = self.mon_mut(seen).vol.apparent_types.take() else {
            return;
        };
        if self.mon(seen).types != real {
            return;
        }
        let names = |b: &Battle, t: [TypeId; 2]| {
            t.iter()
                .filter(|&&x| x != NO_TYPE)
                .map(|&x| b.dex.type_names[x as usize].clone())
                .collect::<Vec<_>>()
                .join("/")
        };
        let now = names(self, self.base_types_of(seen));
        if now != names(self, apparent) {
            let ri = self.ident(r);
            log_line!(self, "|-start|{ri}|typechange|{now}|[silent]");
            // The typechange message removes the added type, so put it back.
            let added = self.mon(r).added_type;
            if added != NO_TYPE {
                let name = self.dex.type_names[added as usize].clone();
                log_line!(self, "|-start|{ri}|typeadd|{name}|[silent]");
            }
        }
    }

    /// Cute Charm's onDamagingHit: 30% to infatuate an attacker that made
    /// contact.
    pub(crate) fn cute_charm_on_damaging_hit(&mut self, src: MonRef, t: MonRef, contact: bool) {
        if contact && self.rng.chance(3, 10) {
            self.add_attract(src, t, true);
        }
    }

    /// Showdown `suppressingAbility`: while a Mold Breaker user's move is the
    /// active move (from its ModifyMove to the end of the action), every
    /// other Pokémon's `breakable` ability is skipped. Handlers still join
    /// the event sorts; only their effects are skipped.
    pub(crate) fn ability_suppressed(&self, r: MonRef) -> bool {
        self.dex.ability(self.mon(r).ability).breakable && self.ability_breaker_acts_on(r)
    }

    /// Whether a Mold Breaker user's move is running against `r` (another,
    /// active Pokémon), so `r`'s breakable ability does nothing.
    #[inline]
    fn ability_breaker_acts_on(&self, r: MonRef) -> bool {
        self.ability_breaker.is_some_and(|u| {
            let breaker = self.mon(u);
            u != r && breaker.is_active && !breaker.fainted
        })
    }

    /// The ability's kind whether or not Mold Breaker suppresses it, for
    /// event sorts (Showdown sorts suppressed handlers too).
    pub(crate) fn raw_ability_kind(&self, r: MonRef) -> AbilityKind {
        self.dex.ability_kind[self.mon(r).ability as usize]
    }
}
