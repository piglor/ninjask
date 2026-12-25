//! Held items: using and eating them (Showdown `useItem` / `eatItem`) and
//! their handlers at the events where Showdown runs them. Callers in
//! moves/, conditions/ and events/ invoke these at the matching points.

mod berries;
mod fling;
mod transfer;

use crate::abilities::{compare_mod, ModHandler};
use crate::battle::Small;
use crate::battle::{Battle, MonRef};
use crate::dex::events::{Event, Role};
use crate::dex::types::*;
use crate::dex::Move;
use crate::kinds::{AbilityKind, EffectRef, ItemKind};
use crate::moves::damage::{self, Chain};
use crate::state::{SideCond, Terrain};

/// One `ModifyDamage` handler, sorted like Showdown's handlers.
#[derive(Clone, Copy, Debug)]
enum DamageModHandler {
    /// The user's Sniper.
    Sniper,
    LifeOrb,
    ExpertBelt,
    /// Friend Guard on this Pokémon (`onAnyModifyDamage`).
    FriendGuard(MonRef),
    /// The target's Glaive Rush volatile.
    GlaiveRush,
    /// The target's Minimize volatile (`onSourceModifyDamage`).
    Minimize,
    /// The target's ability: Multiscale, Filter, Aura Guard, Punk Rock, Fluffy.
    TargetAbility,
    /// A handler of the format's data that this chain has nothing to do for (Ripen's own is
    /// applied after the berry): it is in Showdown's sort, so it is in this one.
    Inert,
    /// The target's Fly, Dig or Dive volatile (`onSourceModifyDamage`).
    SemiInvulnerable,
    ResistBerry,
    /// Reflect, Light Screen or Aurora Veil on this side (`onAnyModifyDamage`).
    Screen(usize, SideCond),
    /// The user's Metronome volatile.
    Metronome,
}

impl Battle {
    #[inline(always)]
    pub fn item_kind(&self, r: MonRef) -> Option<ItemKind> {
        let item = self.mon(r).item?;
        // Not active (revived in its old slot): its item is ignored (`ignoringItem`).
        if self.mon(r).revived || self.ignoring_item(r) {
            return None;
        }
        Some(self.dex.item_kind[item as usize])
    }

    /// `ignoringItem()` as `runEvent` rechecks it for an item handler it collected: the holder
    /// revived off the field, Magic Room and Klutz. Unlike `item_kind`, it does not ask whether
    /// an item is still held.
    pub(crate) fn item_ignored_now(&self, r: MonRef) -> bool {
        self.mon(r).revived || self.ignoring_item(r)
    }

    fn item_name(&self, r: MonRef) -> String {
        self.mon(r)
            .item
            .map(|i| self.dex.item(i).name.clone())
            .unwrap_or_default()
    }

    pub(crate) fn consume_item(&mut self, r: MonRef, berry: bool) {
        let m = self.mon_mut(r);
        m.last_item = m.item.take();
        // `clearEffectState(this.itemState)`.
        m.item_state = crate::state::ItemState::default();
        m.used_item_this_turn = true;
        if berry {
            m.ate_berry = true;
        }
        self.run_after_use_item(r);
    }

    /// Showdown `useItem` for items that aren't eaten: their `boosts`, then `onUse`.
    pub(crate) fn use_item(&mut self, r: MonRef) -> bool {
        self.use_item_from(r, None)
    }

    /// `useItem(source)`: Red Card's message names the Pokémon it sends back.
    pub(crate) fn use_item_from(&mut self, r: MonRef, source: Option<MonRef>) -> bool {
        let m = self.mon(r);
        if m.hp == 0 || !m.is_active || m.item.is_none() {
            return false;
        }
        let kind = self.item_kind(r).unwrap_or(ItemKind::Unsupported);
        let ident = self.ident(r);
        let name = self.item_name(r);
        match (kind, source) {
            (ItemKind::RedCard, Some(src)) => {
                let si = self.ident(src);
                log_line!(self, "|-enditem|{ident}|{name}|[of] {si}");
            }
            _ => log_line!(self, "|-enditem|{ident}|{name}"),
        }
        match kind {
            ItemKind::Seed(t) => {
                let mut b = [0i8; 7];
                let stat = match t {
                    Terrain::Grassy | Terrain::Electric => Boost::Def,
                    Terrain::Psychic | Terrain::Misty => Boost::Spd,
                };
                b[stat as usize] = 1;
                let item = self.mon(r).item.unwrap();
                self.boost(r, &b, Some(r), EffectRef::Item(item), false, false);
            }
            // Mirror Herb's `onUse`: `boost(itemState.boosts, holder)`, its source the event's (the
            // `useItem` caller's target), while the herb is still held.
            ItemKind::MirrorHerb => {
                if let Some(mb) = self.mon(r).item_state.boosts {
                    let item = self.mon(r).item.unwrap();
                    self.boost_listed(r, &mb, source, EffectRef::Item(item), false, false);
                }
            }
            ItemKind::WhiteHerb => {
                for b in self.mon_mut(r).boosts.iter_mut() {
                    if *b < 0 {
                        *b = 0;
                    }
                }
                log_line!(self, "|-clearnegativeboost|{ident}|[silent]");
            }
            // The item's `boosts`: Weakness Policy's +2 Attack and Special Attack, Adrenaline
            // Orb's +1 Speed. They are made before the item is gone, with the holder as the
            // source (`useItem` takes the event's target).
            ItemKind::WeaknessPolicy | ItemKind::AdrenalineOrb => {
                let mut b = [0i8; 7];
                if kind == ItemKind::WeaknessPolicy {
                    b[Boost::Atk as usize] = 2;
                    b[Boost::Spa as usize] = 2;
                } else {
                    b[Boost::Spe as usize] = 1;
                }
                let item = self.mon(r).item.unwrap();
                self.boost(r, &b, Some(r), EffectRef::Item(item), false, false);
            }
            _ => {}
        }
        self.consume_item(r, false);
        true
    }

    // ------------------------------------------------------------ switch-in and field changes

    /// Whether an item has a switch-in (`onStart`) effect, and its priority.
    pub(crate) fn item_switch_in_priority(&self, r: MonRef) -> Option<i32> {
        switch_in_priority_of_item(self.item_kind(r)?)
    }

    /// An item's `onStart` at switch-in: `singleEvent('SwitchIn')`, which
    /// skips an item its holder ignores (Klutz, Magic Room).
    pub(crate) fn item_on_switch_in(&mut self, r: MonRef) {
        if !self.ignoring_item(r) {
            self.item_on_start(r);
        }
    }

    /// A switch-in item handler whose item was taken after the handlers
    /// were collected (its state cleared in place): Air Balloon's onStart
    /// still announces it; the others do nothing without the item.
    pub(crate) fn taken_item_on_switch_in(&mut self, r: MonRef, item: ItemId) {
        if self.dex.item_kind[item as usize] == ItemKind::AirBalloon
            && !self.ignoring_item(r)
            && self.field.gravity == 0
        {
            let ident = self.ident(r);
            log_line!(self, "|-item|{ident}|Air Balloon");
        }
    }

    /// An item's `onStart` when it is set (`setItem`: Trick, Recycle,
    /// Symbiosis...). `singleEvent('Start')` runs even on a holder that
    /// ignores its item (Klutz, Magic Room); the seeds and Air Balloon check
    /// `ignoringItem` themselves, Metronome, White Herb and the Choice items
    /// don't.
    pub(crate) fn item_on_start(&mut self, r: MonRef) {
        let ignoring = self.ignoring_item(r);
        match self.held_item_kind(r) {
            Some(ItemKind::Seed(t)) => {
                if !ignoring && self.field.terrain == Some(t) {
                    self.use_item(r);
                }
            }
            // Not announced under Gravity.
            Some(ItemKind::AirBalloon) if !ignoring && self.field.gravity == 0 => {
                let ident = self.ident(r);
                log_line!(self, "|-item|{ident}|Air Balloon");
            }
            Some(ItemKind::Metronome) => self.metronome_on_start(r),
            // White Herb's onStart: used at once on a lowered stat (Trick
            // hands it over before announcing it).
            Some(ItemKind::WhiteHerb) => self.white_herb_start(r),
            // A Choice item's onStart removes an old Choice lock.
            Some(k) if k.is_choice() => self.mon_mut(r).vol.choice_lock = None,
            _ => {}
        }
    }

    /// `takeItem` took the item, then the move or ability that wanted it failed and put it back
    /// without `setItem` (`target.item = yourItem.id`): the item is held again, its state cleared
    /// (`clearEffectState`; its `onEnd` ran too).
    pub(crate) fn item_put_back(&mut self, r: MonRef) {
        self.mon_mut(r).item_state = crate::state::ItemState::default();
    }

    /// The item's `onEnd` when its holder switches out or faints (`singleEvent('End')`, which
    /// skips an item its holder ignores): Mirror Herb forgets the boosts it was holding.
    pub(crate) fn item_on_end(&mut self, r: MonRef) {
        if self.item_kind(r) == Some(ItemKind::MirrorHerb) {
            self.mon_mut(r).item_state.boosts = None;
        }
    }

    /// White Herb's `onStart` from `setItem`, which runs on a holder that
    /// ignores its item: it uses the herb up (`useItem` doesn't check),
    /// though its `onUse` (the boosts reset) is skipped.
    pub(crate) fn white_herb_start(&mut self, r: MonRef) {
        if self.held_item_kind(r) == Some(ItemKind::WhiteHerb)
            && self.mon(r).boosts.iter().any(|&b| b < 0)
        {
            self.use_item(r);
        }
    }

    /// White Herb's check (its `onStart`, run from `onAnySwitchIn`,
    /// `onAnyAfterMove`, `onAnyAfterMega` and `onResidual`, which an
    /// ignored item skips).
    pub(crate) fn white_herb_check(&mut self, r: MonRef) {
        if self.item_kind(r) == Some(ItemKind::WhiteHerb)
            && self.mon(r).boosts.iter().any(|&b| b < 0)
        {
            self.use_item(r);
        }
    }

    /// `runEvent('AfterMega', mega)`: White Herb's, Mirror Herb's and Opportunist's
    /// `onAnyAfterMega` on every active holder, fastest first (an ability before an item).
    pub(crate) fn after_mega_any(&mut self, mega: MonRef) {
        use crate::abilities::{compare_mod, ModHandler};
        #[derive(Clone, Copy)]
        enum H {
            Opportunist,
            WhiteHerb,
            MirrorHerb,
        }
        let mut hs: Small<(MonRef, H, ModHandler)> = Small::new();
        // The side of the Pokémon that evolved is asked before its foes.
        let mut holders = self.all_active();
        holders.sort_by_key(|h| h.0 != mega.0);
        for r in holders {
            if self.raw_ability_kind(r) == crate::kinds::AbilityKind::Opportunist {
                hs.push((r, H::Opportunist, ModHandler::new(0, self.mon(r).speed, 7)));
            }
            // An ignored White Herb or Mirror Herb still sorts (checked when run).
            match self.held_item_kind(r) {
                Some(ItemKind::WhiteHerb) => {
                    hs.push((r, H::WhiteHerb, ModHandler::new(0, self.mon(r).speed, 8)))
                }
                Some(ItemKind::MirrorHerb) => {
                    hs.push((r, H::MirrorHerb, ModHandler::new(0, self.mon(r).speed, 8)))
                }
                _ => {}
            }
        }
        if hs.is_empty() {
            return;
        }
        self.speed_sort_by(&mut hs, |a, b| compare_mod(&a.2, &b.2));
        for &(r, h, _) in hs.iter() {
            match h {
                H::WhiteHerb => self.white_herb_check(r),
                H::MirrorHerb => self.mirror_herb_release(r, mega),
                H::Opportunist => self.opportunist_release(r),
            }
        }
    }

    /// `eachEvent('TerrainChange')`: terrain seeds activate.
    pub(crate) fn terrain_change(&mut self) {
        let mut actives: Small<(MonRef, i32)> = self
            .all_active()
            .into_iter()
            .map(|r| (r, self.mon(r).speed))
            .collect();
        self.speed_sort_by(&mut actives, |a, b| b.1 as i64 - a.1 as i64);
        for (r, _) in actives {
            // The ability's handler (subOrder 7) comes before the item's (8).
            self.mimicry_on_terrain_change(r);
            if let Some(ItemKind::Seed(t)) = self.item_kind(r) {
                if self.field.terrain == Some(t) {
                    self.use_item(r);
                }
            }
        }
    }

    /// `AfterSetStatus`: Lum Berry cures at once.
    /// `AfterSetStatus`: Synchronize (priority 0) passes poison, paralysis
    /// and burn back to their source; then Lum Berry (-1) cures.
    pub(crate) fn after_set_status(
        &mut self,
        r: MonRef,
        st: Status,
        src: MonRef,
        effect: EffectRef,
    ) {
        let passes = matches!(st, Status::Psn | Status::Tox | Status::Par | Status::Brn);
        let synchronize = self.has_ability(r, crate::kinds::AbilityKind::Synchronize);
        if synchronize && src != r && passes && effect != EffectRef::ToxicSpikes {
            let ri = self.ident(r);
            log_line!(self, "|-activate|{ri}|ability: Synchronize");
            // Messages as for a status move (Showdown's stand-in effect has `status`).
            self.active_move.synchronizing = true;
            self.try_set_status(src, st, r, EffectRef::Other, true);
            self.active_move.synchronizing = false;
        }
        if let Some(ItemKind::CureBerry(crate::kinds::CureBerry::Lum)) = self.item_kind(r) {
            self.eat_item(r);
        }
    }

    // ------------------------------------------------------------ stat and damage modifiers

    /// `BasePower` item handler (priority 15-16): the modifier, if any.
    pub(crate) fn item_base_power_mod(
        &self,
        src: MonRef,
        mv: &Move,
        move_type: TypeId,
    ) -> Option<(u32, u32)> {
        match self.item_kind(src)? {
            ItemKind::TypeBoost(t) if t == move_type => Some((4915, 4096)),
            ItemKind::CategoryBoost(c) if c == mv.category => Some((4505, 4096)),
            _ => None,
        }
    }

    /// `ModifySpe` item handler: Choice Scarf.
    pub(crate) fn item_speed_mod(&self, r: MonRef) -> Option<(u32, u32)> {
        match self.item_kind(r)? {
            ItemKind::ChoiceScarf => Some((3, 2)),
            ItemKind::IronBall => Some((1, 2)),
            _ => None,
        }
    }

    /// `ModifyAtk` / `ModifySpA` item handlers (Light Ball, Choice Band, Choice Specs):
    /// `physical` says which of the two events the move runs.
    pub(crate) fn item_attack_mod(&self, src: MonRef, physical: bool) -> Option<(u32, u32)> {
        match self.item_kind(src)? {
            ItemKind::ChoiceBand if physical => Some((3, 2)),
            ItemKind::ChoiceSpecs if !physical => Some((3, 2)),
            ItemKind::LightBall
                if self.dex.species(self.mon(src).base_species).base_species == "Pikachu" =>
            {
                Some((2, 1))
            }
            _ => None,
        }
    }

    /// `ModifyAccuracy` (target) and `SourceModifyAccuracy` (user) item handlers.
    pub(crate) fn item_accuracy(
        &self,
        src: MonRef,
        tgt: MonRef,
        mv: &Move,
        accuracy: u32,
        drawn: bool,
    ) -> u32 {
        self.accuracy_chain_in(src, tgt, mv, drawn).apply(accuracy)
    }

    /// The `ModifyAccuracy` modifiers, chained in `runEvent`'s order: `comparePriority`
    /// (priority descending, then the holder's Speed descending, then subOrder), the way the
    /// event's sort (`event_sort`, which draws the ties) puts them. Each handler's priority is
    /// Showdown's: Gravity 0; the user's Compound Eyes and Hustle, the target's Sand Veil, Snow
    /// Cloak and Tangled Feet -1; the target's Bright Powder and the user's Wide Lens and Zoom
    /// Lens -2. Handlers that tie in all three apply in the order the event's sort drew
    /// (`event_sort` ran just before, and `speed_sort_by` shuffled the tie), as Showdown's
    /// shuffled list is applied.
    pub(crate) fn accuracy_chain(&self, src: MonRef, tgt: MonRef, mv: &Move) -> Chain {
        self.accuracy_chain_in(src, tgt, mv, true)
    }

    /// `accuracy_chain`; `drawn` false leaves out the order of the last sort (a read-only
    /// calculation: collection order for handlers that tie).
    fn accuracy_chain_in(&self, src: MonRef, tgt: MonRef, mv: &Move, drawn: bool) -> Chain {
        use crate::abilities::{handler_tag, SUB_ORDER_ABILITY, SUB_ORDER_ITEM};
        let mut hs: arrayvec::ArrayVec<(ModHandler, u32, u32), 8> = arrayvec::ArrayVec::new();
        let (src_speed, tgt_speed) = (self.mon(src).speed, self.mon(tgt).speed);
        if let Some((n, d)) = self.gravity_on_modify_accuracy() {
            // A condition: no Speed, subOrder 5.
            hs.push((ModHandler::new(0, 0, 5), n, d));
        }
        if let Some((n, d)) = self.ability_accuracy_mod(src, mv) {
            hs.push((
                ModHandler::new(-1, src_speed, SUB_ORDER_ABILITY).tagged(handler_tag(src, false)),
                n,
                d,
            ));
        }
        // Snow Cloak, Sand Veil (onModifyAccuracy, priority -1): x0.8 in their weather.
        if let crate::kinds::AbilityKind::WeatherEvasion(w) = self.ability_kind(tgt) {
            if self.effective_weather() == Some(w) {
                hs.push((
                    ModHandler::new(-1, tgt_speed, SUB_ORDER_ABILITY)
                        .tagged(handler_tag(tgt, false)),
                    3277,
                    4096,
                ));
            }
        }
        // Tangled Feet (onModifyAccuracy, priority -1): x0.5 against a confused holder.
        if self.has_ability(tgt, crate::kinds::AbilityKind::TangledFeet)
            && self.mon(tgt).vol.confusion > 0
        {
            hs.push((
                ModHandler::new(-1, tgt_speed, SUB_ORDER_ABILITY).tagged(handler_tag(tgt, false)),
                2048,
                4096,
            ));
        }
        if self.item_kind(tgt) == Some(ItemKind::BrightPowder) {
            hs.push((
                ModHandler::new(-2, tgt_speed, SUB_ORDER_ITEM).tagged(handler_tag(tgt, true)),
                3686,
                4096,
            ));
        }
        match self.item_kind(src) {
            Some(ItemKind::WideLens) => hs.push((
                ModHandler::new(-2, src_speed, SUB_ORDER_ITEM).tagged(handler_tag(src, true)),
                4505,
                4096,
            )),
            Some(ItemKind::ZoomLens) if !self.has_queued_move(tgt) => hs.push((
                ModHandler::new(-2, src_speed, SUB_ORDER_ITEM).tagged(handler_tag(src, true)),
                4915,
                4096,
            )),
            _ => {}
        }
        // A stable insertion sort by `comparePriority`; handlers equal in all three keys take the
        // order the event's sort drew for them (`accuracy_order`), or, with no sort before,
        // their collection order.
        // A read-only calculation (`probe`) never reads a draw: its answer cannot depend on history.
        let drawn = |t: u16| {
            if self.probe || !drawn {
                None
            } else {
                self.accuracy_order.iter().position(|&x| x == t)
            }
        };
        let cmp = |a: &ModHandler, b: &ModHandler| match compare_mod(a, b) {
            0 => match (drawn(a.tag), drawn(b.tag)) {
                (Some(x), Some(y)) => x as i64 - y as i64,
                _ => 0,
            },
            d => d,
        };
        for i in 1..hs.len() {
            let mut k = i;
            while k > 0 && cmp(&hs[k - 1].0, &hs[k].0) > 0 {
                hs.swap(k - 1, k);
                k -= 1;
            }
        }
        let mut chain = Chain::ONE;
        for &(_, n, d) in hs.iter() {
            chain = chain.then(n, d);
        }
        chain
    }

    /// Showdown `queue.willMove`: does this Pokémon still have a move queued?
    pub(crate) fn has_queued_move(&self, t: MonRef) -> bool {
        !self.mon(t).fainted
            && self.queue.iter().any(|a| matches!(a.kind, crate::state::ActionKind::Move { side, mon, .. } if (side, mon) == t))
    }

    /// Showdown's `runEvent('ModifyDamage', source, target)`. Every handler
    /// present joins the sort in Showdown's order, whether or not it changes
    /// this hit, since ties draw: the user's ability and item; Friend Guard on
    /// the user's side, then on its foes; the target's volatiles, ability and
    /// item; then screens, side by side, in the order they were set up. Each
    /// then applies in sorted order. Resist berries are eaten here.
    pub(crate) fn modify_damage_chain(
        &mut self,
        src: MonRef,
        tgt: MonRef,
        mv: &Move,
        crit: bool,
        type_mod: i32,
        move_type: TypeId,
    ) -> Chain {
        use DamageModHandler as H;
        let key = |speed: i32, sub_order: u32| ModHandler::new(0, speed, sub_order);
        let mut hs: arrayvec::ArrayVec<(H, ModHandler), 40> = arrayvec::ArrayVec::new();
        let speed = self.mon(src).speed;
        // With neither on the field only the target's `onSource` handlers are left.
        let collects = self.collects(src, Some(tgt));
        if collects && self.mon(src).vol.metronome.is_some() {
            hs.push((H::Metronome, key(speed, 2)));
        }
        // Every handler of the event that the dex's tables give an ability or an item joins the
        // sort, whether or not this chain has anything to do for it (the tie draws are
        // `shuffle(len, ...)`, and `len` is the whole list).
        let ev = Event::ModifyDamage;
        let ability_p = |b: &Battle, r: MonRef, role: Role| {
            b.dex.ability_handlers[b.mon(r).ability as usize].priority(ev, role)
        };
        let item_p = |b: &Battle, r: MonRef, role: Role| {
            b.mon(r)
                .item
                .and_then(|i| b.dex.item_handlers[i as usize].priority(ev, role))
        };
        if let Some(p) = ability_p(self, src, Role::Own).filter(|_| collects) {
            let tag = if self.raw_ability_kind(src) == AbilityKind::Sniper {
                H::Sniper
            } else {
                H::Inert
            };
            hs.push((tag, ModHandler::new(p, speed, 7)));
        }
        // Items are collected even while ignored (Magic Room, Klutz), and
        // checked when they run.
        if let Some(p) = item_p(self, src, Role::Own).filter(|_| collects) {
            let tag = match self.raw_item_kind(src) {
                Some(ItemKind::LifeOrb) => H::LifeOrb,
                Some(ItemKind::ExpertBelt) => H::ExpertBelt,
                _ => H::Inert,
            };
            hs.push((tag, ModHandler::new(p, speed, 8)));
        }
        let mut around: arrayvec::ArrayVec<MonRef, 8> = arrayvec::ArrayVec::new();
        for s in [src.0, 1 - src.0] {
            around.extend(
                (0..self.sides[s].n_active)
                    .filter_map(|slot| self.active(s, slot))
                    .filter(|&r| collects && self.mon(r).hp > 0),
            );
        }
        for r in around {
            let role = if r.0 == src.0 { Role::Ally } else { Role::Foe };
            let sp = self.mon(r).speed;
            for role in [role, Role::Any] {
                if let Some(p) = ability_p(self, r, role) {
                    let tag = if role == Role::Any
                        && self.raw_ability_kind(r) == AbilityKind::FriendGuard
                    {
                        H::FriendGuard(r)
                    } else {
                        H::Inert
                    };
                    hs.push((tag, ModHandler::new(p, sp, 7)));
                }
                if let Some(p) = item_p(self, r, role) {
                    hs.push((H::Inert, ModHandler::new(p, sp, 8)));
                }
            }
        }
        let speed = self.mon(tgt).speed;
        if self.mon(tgt).vol.minimize {
            hs.push((H::Minimize, key(speed, 2)));
        }
        if self.mon(tgt).vol.glaive_rush {
            hs.push((H::GlaiveRush, key(speed, 2)));
        }
        if self.semi_invulnerable_source_modify_damage(tgt) {
            hs.push((H::SemiInvulnerable, key(speed, 2)));
        }
        if let Some(p) = ability_p(self, tgt, Role::Source) {
            let tag = if self.raw_ability_kind(tgt) == AbilityKind::Ripen {
                H::Inert
            } else {
                H::TargetAbility
            };
            hs.push((tag, ModHandler::new(p, speed, 7)));
        }
        if let Some(p) = item_p(self, tgt, Role::Source) {
            let tag = if matches!(self.raw_item_kind(tgt), Some(ItemKind::ResistBerry(_))) {
                H::ResistBerry
            } else {
                H::Inert
            };
            hs.push((tag, ModHandler::new(p, speed, 8)));
        }
        for s in 0..2 {
            for c in self.sides[s].conds.in_order() {
                if collects
                    && matches!(
                        c,
                        SideCond::Reflect | SideCond::LightScreen | SideCond::AuroraVeil
                    )
                {
                    hs.push((H::Screen(s, c), key(0, 4)));
                }
            }
        }
        if hs.len() > 1 {
            self.speed_sort_by(&mut hs, |a, b| compare_mod(&a.1, &b.1));
        }
        let physical = mv.category == Category::Physical;
        let special = mv.category == Category::Special;
        let mut chain = Chain::ONE;
        for &(h, _) in hs.iter() {
            match h {
                H::Metronome => {
                    if let Some((n, d)) = self.metronome_on_modify_damage(src) {
                        chain = chain.then(n, d);
                    }
                }
                H::Sniper if crit && self.has_ability(src, AbilityKind::Sniper) => {
                    chain = chain.then(3, 2)
                }
                // The tag was set from the item held when the handlers were collected; like
                // `runEvent`, only `ignoringItem()` is asked again here (not whether the
                // holder still has the item: an earlier handler may have passed it on, a
                // Symbiosis after the target's berry was eaten).
                H::LifeOrb if !self.item_ignored_now(src) => chain = chain.then(5324, 4096),
                H::ExpertBelt if type_mod > 0 && !self.item_ignored_now(src) => {
                    chain = chain.then(4915, 4096)
                }
                H::FriendGuard(r)
                    if r != tgt
                        && r.0 == tgt.0
                        && !self.ability_suppressed(r)
                        && !self.ignoring_ability(r) =>
                {
                    chain = chain.then(3, 4)
                }
                H::GlaiveRush => chain = chain.then(2, 1),
                H::Minimize if mv.has(MoveFlag::Minimize) => chain = chain.then(2, 1),
                H::SemiInvulnerable if self.semi_invulnerable_doubles(tgt, &mv.id, false) => {
                    chain = chain.then(2, 1)
                }
                H::TargetAbility => {
                    let t = self.mon(tgt);
                    match self.ability_kind(tgt) {
                        AbilityKind::Multiscale if t.hp >= t.maxhp => chain = chain.then(1, 2),
                        AbilityKind::Filter if type_mod > 0 => chain = chain.then(3, 4),
                        AbilityKind::AuraGuard if mv.has(MoveFlag::Contact) => {
                            chain = chain.then(1, 2)
                        }
                        _ => {
                            if let Some((n, d)) = self.source_modify_damage(tgt, mv, move_type) {
                                chain = chain.then(n, d);
                            }
                        }
                    }
                }
                H::ResistBerry => {
                    let Some(ItemKind::ResistBerry(t)) = self.item_kind(tgt) else {
                        continue;
                    };
                    let normal = self.dex.type_names[t as usize] == "Normal";
                    // Not eaten when a substitute takes the hit.
                    if t == move_type
                        && (type_mod > 0 || normal)
                        && !self.hits_substitute(src, tgt, mv)
                    {
                        // A read-only calculation: the berry would be eaten
                        // (TryEatItem: Unnerve and Berserk stop it), and
                        // Ripen weakens the hit once more.
                        if self.probe {
                            if !self.unnerved(tgt) && !self.berserk_on_try_eat_item(tgt) {
                                chain = chain.then(1, 2);
                                if self.has_ability(tgt, AbilityKind::Ripen) {
                                    chain = chain.then(1, 2);
                                }
                            }
                            continue;
                        }
                        let name = self.item_name(tgt);
                        if self.eat_item_from(tgt, Some(src)) {
                            let ti = self.ident(tgt);
                            log_line!(self, "|-enditem|{ti}|{name}|[weaken]");
                            chain = chain.then(1, 2);
                        }
                    }
                }
                H::Screen(s, c) if s == tgt.0 && src != tgt && !crit && !mv.infiltrates => {
                    let conds = self.sides[s].conds;
                    let weakens = match c {
                        SideCond::Reflect => physical,
                        SideCond::LightScreen => special,
                        // Aurora Veil steps aside for the matching screen.
                        _ => {
                            !(physical && conds.reflect > 0) && !(special && conds.light_screen > 0)
                        }
                    };
                    if weakens {
                        chain = if self.sides[s].n_active > 1 {
                            chain.then(2732, 4096)
                        } else {
                            chain.then(1, 2)
                        };
                    }
                }
                _ => {}
            }
        }
        // Ripen's onSourceModifyDamage (priority -1, after the berry): the
        // resist berry it ate weakens the hit once more.
        if self.has_ability(tgt, AbilityKind::Ripen)
            && self.mon(tgt).ability_state.berry_weaken == Some(true)
        {
            self.mon_mut(tgt).ability_state.berry_weaken = Some(false);
            chain = chain.then(1, 2);
        }
        chain
    }

    /// The `Damage` event for damage from a move: Focus Sash and Focus Band.
    pub(crate) fn item_damage_event(&mut self, t: MonRef, amount: u32) -> u32 {
        let (hp, maxhp) = (self.mon(t).hp as u32, self.mon(t).maxhp as u32);
        match self.item_kind(t) {
            Some(ItemKind::FocusSash) => {
                if hp == maxhp && amount >= hp && self.use_item(t) {
                    return hp - 1;
                }
            }
            Some(ItemKind::FocusBand) if self.rng.chance(1, 10) && amount >= hp => {
                let ti = self.ident(t);
                log_line!(self, "|-activate|{ti}|item: Focus Band");
                return hp - 1;
            }
            _ => {}
        }
        amount
    }

    /// Big Root's `TryHeal` for draining moves.
    pub(crate) fn drain_heal_mod(&self, r: MonRef, amount: u32) -> u32 {
        if self.item_kind(r) == Some(ItemKind::BigRoot) {
            damage::modify(amount, 5324, 4096)
        } else {
            amount
        }
    }

    // ------------------------------------------------------------ after hits and moves

    /// `AfterMoveSecondarySelf`: Life Orb recoil, then Shell Bell (priority -1).
    pub(crate) fn after_move_secondary_self(
        &mut self,
        r: MonRef,
        last_target: MonRef,
        mv: &Move,
        total_damage: u32,
    ) {
        match self.item_kind(r) {
            Some(ItemKind::LifeOrb) => {
                // Not for a user Red Card is sending back (forceSwitchFlag).
                if r != last_target
                    && mv.category != Category::Status
                    && !self.mon(r).force_switch_flag
                {
                    let amount = (self.mon(r).maxhp as u32 / 10).max(1);
                    self.apply_damage(r, amount, "|[from] item: Life Orb");
                }
            }
            Some(ItemKind::ShellBell) if total_damage > 0 && !self.mon(r).force_switch_flag => {
                // battle.heal names the event's source, the move's target.
                let of = if last_target != r {
                    format!("|[of] {}", self.ident(last_target))
                } else {
                    String::new()
                };
                self.heal_from(
                    r,
                    last_target,
                    (total_damage / 8).max(1),
                    &format!("|[from] item: Shell Bell{of}"),
                );
            }
            _ => {}
        }
    }

    /// Whether King's Rock adds a 10% flinch to this move.
    pub(crate) fn kings_rock_flinch(&self, src: MonRef, mv: &Move) -> bool {
        self.item_kind(src) == Some(ItemKind::KingsRock)
            && mv.category != Category::Status
            // A delayed hit never ran ModifyMove.
            && !mv.has(MoveFlag::FutureMove)
            && !mv.secondaries.iter().any(|s| s.volatile.as_deref() == Some("flinch"))
    }
}

/// The priority the engine gives an item it acts on at switch-in (`None` for one it does not): the
/// sort takes its list and priorities from the dex (`Event::SwitchIn`), and a test holds this to it.
pub(crate) fn switch_in_priority_of_item(kind: ItemKind) -> Option<i32> {
    match kind {
        ItemKind::Seed(_) => Some(-1),
        ItemKind::AirBalloon | ItemKind::Metronome => Some(0),
        _ => None,
    }
}

#[cfg(test)]
mod accuracy_order_tests {
    use crate::abilities::handler_tag;
    use crate::battle::Battle;
    use crate::dex::Dex;
    use std::sync::Arc;

    const FORMAT: &str = "gen9championsvgc2026regmc";

    /// The format export, found where `tests/common` looks; `None` (the test is skipped) where
    /// it is legitimately absent, an error under `NINJASK_REQUIRE_EXPORT` (CI).
    fn dex() -> Option<Arc<Dex>> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut dirs = Vec::new();
        if let Ok(d) = std::env::var("NINJASK_DATA") {
            dirs.push(std::path::PathBuf::from(d));
        }
        dirs.push(root.join("data/derived"));
        for d in dirs {
            if let Ok(text) =
                std::fs::read_to_string(d.join("format").join(format!("{FORMAT}.json")))
            {
                return Some(Arc::new(Dex::from_json(&text).expect("the export loads")));
            }
        }
        assert!(
            std::env::var_os("NINJASK_REQUIRE_EXPORT").is_none(),
            "NINJASK_REQUIRE_EXPORT is set but there is no format export"
        );
        eprintln!("skipped: no format export {FORMAT}.json");
        None
    }

    /// A Compound Eyes Wide Lens Vivillon against a Vivillon of the same Speed with Bright
    /// Powder: Poison Powder's Wide Lens and Bright Powder handlers tie (priority -2, Speed,
    /// subOrder). Returns the battle with both leads out.
    fn tie() -> Option<Battle> {
        let dex = dex()?;
        let rest = "Clefable||Leftovers|Pickup|Protect,Recover,Rest,SwordsDance|Hardy||F|||50|]\
                    Snorlax||Leftovers|Pickup|Protect,Recover,Rest,SwordsDance|Hardy||F|||50|]\
                    Umbreon||Leftovers|Pickup|Protect,Recover,Rest,SwordsDance|Hardy||F|||50|";
        let user = format!(
            "Vivillon||WideLens|CompoundEyes|PoisonPowder,Protect,Recover,Rest|Hardy||F|||50|]{rest}"
        );
        let foe = format!(
            "Vivillon||BrightPowder|Pickup|Protect,Recover,Rest,SwordsDance|Hardy||F|||50|]{rest}"
        );
        let mut b = Battle::new(dex, [&user, &foe], ["a", "b"], 1).expect("the teams parse");
        b.choose_team(0, vec![0, 1, 2, 3]);
        b.choose_team(1, vec![0, 1, 2, 3]);
        Some(b)
    }

    #[test]
    fn a_read_only_accuracy_ignores_an_order_a_hit_left() {
        let Some(mut b) = tie() else { return };
        let (src, tgt) = (b.active(0, 0).unwrap(), b.active(1, 0).unwrap());
        assert_eq!(b.mon(src).speed, b.mon(tgt).speed, "the holders tie");
        let dex = b.dex.clone();
        let mv = dex.mv(dex.move_id("PoisonPowder").unwrap());
        // Collection order puts the target's Bright Powder before the user's Wide Lens: the
        // chain rounds to 5270 and 75 becomes 96.
        assert_eq!(b.accuracy_chain(src, tgt, mv).0, 5270);
        assert_eq!(b.move_accuracy(src, tgt, mv), Some(96));
        // An earlier hit's sort drew Wide Lens first: that hit's chain is 5271 (97)...
        b.accuracy_order = vec![
            handler_tag(src, false),
            handler_tag(src, true),
            handler_tag(tgt, true),
        ];
        assert_eq!(b.accuracy_chain(src, tgt, mv).0, 5271);
        // ...but the read-only calculation never reads it, probe or not.
        assert_eq!(b.move_accuracy(src, tgt, mv), Some(96));
        b.probe = true;
        assert_eq!(b.accuracy_chain(src, tgt, mv).0, 5270);
        assert_eq!(b.move_accuracy(src, tgt, mv), Some(96));
    }

    #[test]
    fn the_order_a_hit_drew_is_cleared_when_its_accuracy_is_settled() {
        let Some(mut b) = tie() else { return };
        let (src, tgt) = (b.active(0, 0).unwrap(), b.active(1, 0).unwrap());
        let dex = b.dex.clone();
        let mv = dex.mv(dex.move_id("PoisonPowder").unwrap());
        b.accuracy_order = vec![handler_tag(src, true), handler_tag(tgt, true)];
        b.accuracy_hits(src, tgt, mv);
        assert!(b.accuracy_order.is_empty());
    }
}
