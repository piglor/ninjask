//! Immunity and blocking events: `TryImmunity` (the move's own checks on
//! each target, hit step 3 of `trySpreadMoveHit`), `TryAddVolatile` and
//! `SetStatus`.

use crate::abilities::{compare_mod, ModHandler, TavHandler, SUB_ORDER_ABILITY, SUB_ORDER_ITEM};
use crate::battle::Small;
use crate::battle::{Battle, MonRef};
use crate::dex::events::{Event, Role};
use crate::dex::types::*;
use crate::dex::Move;
use crate::kinds::{AbilityKind, EffectRef, MoveKind};
use crate::state::*;

/// One `SetStatus` handler (see `Battle::set_status_order`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StatusHandler {
    /// The target's own ability's `onSetStatus` (Insomnia, Leaf Guard...).
    Own,
    /// An `onAllySetStatus` ability on the target's side, itself included
    /// (Sweet Veil, Flower Veil).
    Ally(MonRef),
    /// An uproarer's `onAnySetStatus`.
    Uproar(MonRef),
    Safeguard,
    Terrain,
    /// A handler the sort counts that stops nothing here.
    Other,
}

impl Battle {
    /// Whether the move has an `onTryImmunity` handled by `run_try_immunity`.
    pub(crate) fn has_try_immunity(&self, mv: &Move) -> bool {
        matches!(
            self.dex.move_kind[mv.idx as usize],
            MoveKind::LeechSeed
                | MoveKind::WorrySeed
                | MoveKind::Attract
                | MoveKind::Octolock
                | MoveKind::Trap
                | MoveKind::Trick
                | MoveKind::Endeavor
        )
    }

    /// The move's own `onTryImmunity` on target `t` of user `src`: true when
    /// the target is immune (`-immune`). Leech Seed on Grass types, Worry
    /// Seed on Truant or Insomnia, Attract on the same gender or none,
    /// Trick on Sticky Hold, Octolock on Ghost types, Endeavor on a target
    /// with no more HP than the user.
    pub(crate) fn run_try_immunity(&self, t: MonRef, src: MonRef, mv: &Move) -> bool {
        match self.dex.move_kind[mv.idx as usize] {
            MoveKind::LeechSeed => self
                .dex
                .type_id("Grass")
                .is_some_and(|g| self.has_type_of(t, g)),
            MoveKind::WorrySeed => matches!(
                self.dex.ability(self.mon(t).ability).id.as_str(),
                "truant" | "insomnia"
            ),
            MoveKind::Attract => self.attract_immune(t, src),
            // Trick and Switcheroo: `!target.hasAbility('stickyhold')`, which
            // Mold Breaker doesn't bypass.
            MoveKind::Trick => {
                let m = self.mon(t);
                self.dex.ability(m.ability).id == "stickyhold"
                    && !m.revived
                    && !self.transform_ignores_ability(t)
                    && !self.ignoring_ability(t)
            }
            // `runTrappingImmunity()`: Ghost types (Octolock, Block, Mean Look).
            MoveKind::Octolock | MoveKind::Trap => self
                .types_of(t)
                .iter()
                .any(|&x| self.dex.trapping_immune(x)),
            MoveKind::Endeavor => self.mon(src).hp >= self.mon(t).hp,
            _ => false,
        }
    }

    /// `runEvent('TryAddVolatile')` for a volatile not yet present: the handlers act in
    /// their sorted order (`try_add_volatile_handlers`: `comparePriority`'s, a holder's Speed
    /// first, then the effect type's subOrder) and the first that stops the volatile wins; each
    /// prints what Showdown's handler prints. `from_move`: the effect is a Move (Aroma Veil
    /// announces its block). Own Tempo's `onHit` line comes after, whoever stopped the confusion
    /// (see `run_try_add_volatile_from`). True when blocked (null).
    pub(crate) fn run_try_add_volatile(&mut self, t: MonRef, v: &str, from_move: bool) -> bool {
        self.run_try_add_volatile_from(t, v, None, from_move, false)
    }

    /// `run_try_add_volatile` with the source Pokémon (default: the move's user) and
    /// `plain_move`: the effect is a Move without secondaries (the status move's own volatile:
    /// Flatter, Swagger, Yawn), which Misty Terrain and Safeguard announce (`effect.effectType === 'Move' && !effect.secondaries`) and after which
    /// Own Tempo's `onHit` prints its `-immune` line (the move's `volatileStatus` is confusion).
    pub(crate) fn run_try_add_volatile_from(
        &mut self,
        t: MonRef,
        v: &str,
        src: Option<MonRef>,
        from_move: bool,
        plain_move: bool,
    ) -> bool {
        let mut blocked = false;
        for h in self.try_add_volatile_handlers(t) {
            blocked = match h {
                TavHandler::Ability(holder, role) => {
                    self.tav_ability_blocks(t, holder, role, v, from_move)
                }
                TavHandler::Terrain => self.tav_terrain_blocks(t, v, plain_move),
                TavHandler::Safeguard => {
                    matches!(v, "confusion" | "yawn")
                        && self.safeguard_on_try_add_volatile(t, src, plain_move)
                }
                TavHandler::FocusPunch => v == "flinch",
            };
            if blocked {
                break;
            }
        }
        // Own Tempo's `onHit`: the move's own confusion prints this once it has hit,
        // whatever stopped the volatile (Safeguard, the terrain or the ability itself).
        if v == "confusion" && plain_move && self.ability_id(t) == "owntempo" {
            let ti = self.ident(t);
            log_line!(self, "|-immune|{ti}|confusion|[from] ability: Own Tempo");
            return true;
        }
        blocked
    }

    /// An ability's `TryAddVolatile` handler: Inner Focus (flinch) and Own Tempo (confusion)
    /// stop it silently; Insomnia, Vital Spirit, Purifying Salt and Leaf Guard (in sun) stop
    /// Yawn with `-immune`; Sweet Veil and Flower Veil (Grass target) on the target's side stop
    /// Yawn with `-block`; Aroma Veil stops Attract, Disable, Encore, Heal Block, Taunt and
    /// Torment (announced when a move adds them).
    fn tav_ability_blocks(
        &mut self,
        t: MonRef,
        holder: MonRef,
        role: Role,
        v: &str,
        from_move: bool,
    ) -> bool {
        let ti = self.ident(t);
        match role {
            Role::Own => match (self.ability_id(holder), v) {
                ("innerfocus", "flinch") | ("owntempo", "confusion") => true,
                _ => {
                    let yawn_immune = v == "yawn"
                        && match self.ability_kind(holder) {
                            AbilityKind::StatusImmune(Status::Slp) | AbilityKind::PurifyingSalt => {
                                true
                            }
                            AbilityKind::LeafGuard => {
                                self.effective_weather() == Some(Weather::Sun)
                            }
                            _ => false,
                        };
                    if yawn_immune {
                        let name = self.ability_name(holder);
                        log_line!(self, "|-immune|{ti}|[from] ability: {name}");
                    }
                    yawn_immune
                }
            },
            Role::Ally => {
                let blocks = match self.ability_kind(holder) {
                    AbilityKind::AromaVeil => matches!(
                        v,
                        "attract" | "disable" | "encore" | "healblock" | "taunt" | "torment"
                    ),
                    AbilityKind::SweetVeil => v == "yawn",
                    AbilityKind::FlowerVeil => {
                        v == "yawn"
                            && self
                                .dex
                                .type_id("Grass")
                                .is_some_and(|g| self.has_type_of(t, g))
                    }
                    _ => false,
                };
                if blocks && (v == "yawn" || from_move) {
                    let (name, hi) = (self.ability_name(holder), self.ident(holder));
                    log_line!(self, "|-block|{ti}|ability: {name}|[of] {hi}");
                }
                blocks
            }
            _ => false,
        }
    }

    /// Misty Terrain's `onTryAddVolatile` (confusion; announced when the effect is a Move
    /// without secondaries, `plain_move`) and Electric Terrain's (Yawn, always announced), for a
    /// grounded target that is not semi-invulnerable.
    fn tav_terrain_blocks(&mut self, t: MonRef, v: &str, plain_move: bool) -> bool {
        if !self.is_grounded(t) || self.semi_invulnerable(t) {
            return false;
        }
        let ti = self.ident(t);
        match (self.field.terrain, v) {
            (Some(Terrain::Misty), "confusion") => {
                if plain_move {
                    log_line!(self, "|-activate|{ti}|move: Misty Terrain");
                }
                true
            }
            (Some(Terrain::Electric), "yawn") => {
                log_line!(self, "|-activate|{ti}|move: Electric Terrain");
                true
            }
            _ => false,
        }
    }

    /// `runEvent('SetStatus', t, src)`'s handlers in Showdown's order:
    /// `findEventHandlers` lists the target's `onSetStatus`, then for each
    /// Pokémon on its side (itself included) `onAllySetStatus` and
    /// `onAnySetStatus` (Uproar's volatile before the ability), for each foe
    /// `onFoeSetStatus` and `onAnySetStatus`, the source's
    /// `onSourceSetStatus`, Safeguard (side condition) and the terrain; then
    /// `speedSort` orders them, equal ones drawing. The first that stops
    /// the status wins, so two Sweet Veil holders, or Insomnia next to a
    /// faster ally's Sweet Veil, act by Speed.
    pub(crate) fn set_status_order(&mut self, t: MonRef, src: MonRef) -> Small<StatusHandler> {
        let mut hs: Small<(ModHandler, StatusHandler)> = Small::new();
        let push = |hs: &mut Small<(ModHandler, StatusHandler)>,
                    b: &Battle,
                    h: MonRef,
                    role: Role,
                    kind: StatusHandler| {
            let m = b.mon(h);
            let event = Event::SetStatus;
            if let Some(p) = b.dex.ability_handlers[m.ability as usize].priority(event, role) {
                hs.push((ModHandler::new(p, m.speed, SUB_ORDER_ABILITY), kind));
            }
            if let Some(item) = m.item {
                if let Some(p) = b.dex.item_handlers[item as usize].priority(event, role) {
                    hs.push((
                        ModHandler::new(p, m.speed, SUB_ORDER_ITEM),
                        StatusHandler::Other,
                    ));
                }
            }
        };
        push(&mut hs, self, t, Role::Own, StatusHandler::Own);
        for s in [t.0, 1 - t.0] {
            for slot in 0..self.sides[s].n_active {
                let Some(h) = self.active(s, slot).filter(|&h| self.mon(h).hp > 0) else {
                    continue;
                };
                if s == t.0 {
                    push(&mut hs, self, h, Role::Ally, StatusHandler::Ally(h));
                } else {
                    push(&mut hs, self, h, Role::Foe, StatusHandler::Other);
                }
                if self.mon(h).vol.uproar > 0 {
                    hs.push((
                        ModHandler::new(0, self.mon(h).speed, 2),
                        StatusHandler::Uproar(h),
                    ));
                }
                push(&mut hs, self, h, Role::Any, StatusHandler::Other);
            }
        }
        push(&mut hs, self, src, Role::Source, StatusHandler::Other);
        if self.side_extras[t.0].safeguard > 0 {
            hs.push((ModHandler::new(0, 0, 4), StatusHandler::Safeguard));
        }
        // The terrain's condition has effectType Terrain, which has no entry
        // in resolvePriority's effectTypeOrder: subOrder 0, ahead of
        // Safeguard (4) and the abilities (7).
        if matches!(self.field.terrain, Some(Terrain::Misty | Terrain::Electric)) {
            hs.push((ModHandler::new(0, 0, 0), StatusHandler::Terrain));
        }
        if hs.len() > 1 {
            self.speed_sort_by(&mut hs, |a, b| compare_mod(&a.0, &b.0));
        }
        hs.into_iter().map(|(_, k)| k).collect()
    }

    /// Runs the sorted `SetStatus` handlers until one stops the status, and
    /// returns that one. `status_move`: the status is the move's own effect
    /// (Thunder Wave), which announces most blocks; `rest`: Rest's own
    /// `setStatus` (a move without `status` or secondaries).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_set_status(
        &mut self,
        t: MonRef,
        st: Status,
        src: MonRef,
        effect: EffectRef,
        status_move: bool,
        plain_move: bool,
        rest: bool,
    ) -> Option<StatusHandler> {
        let order = self.set_status_order(t, src);
        let ti = self.ident(t);
        // `effect.effectType === 'Move' && !effect.secondaries`, the test of Flower Veil, Safeguard and Electric Terrain
        // (Synchronize's stand-in counts for Safeguard, which tests its id): the caller says it (`plain_move`: a status
        // move's own status, Rest's, Baneful Bunker's poison, each cast with the move itself as the effect), because a
        // secondary has the same move as its effect but the move has secondaries (Fling's are added when it is used).
        // `status_move` is the narrower `effect.status` of the abilities' own immunities and Misty Terrain.
        let plain_move = plain_move || status_move || rest;
        for h in order {
            let blocked = match h {
                StatusHandler::Own => self.own_blocks_status(t, st, status_move),
                StatusHandler::Ally(holder) => match self.ability_kind(holder) {
                    // Flower Veil protects Grass types from others' status, Yawn's sleep aside.
                    AbilityKind::FlowerVeil => {
                        let grass = self
                            .dex
                            .type_id("Grass")
                            .is_some_and(|g| self.has_type_of(t, g));
                        let blocks = grass && src != t && effect != EffectRef::Yawn;
                        if blocks && plain_move && !self.active_move.synchronizing {
                            let hi = self.ident(holder);
                            log_line!(self, "|-block|{ti}|ability: Flower Veil|[of] {hi}");
                        }
                        blocks
                    }
                    AbilityKind::SweetVeil if st == Status::Slp => {
                        let hi = self.ident(holder);
                        log_line!(self, "|-block|{ti}|ability: Sweet Veil|[of] {hi}");
                        true
                    }
                    _ => false,
                },
                StatusHandler::Uproar(holder) => {
                    let blocks = st == Status::Slp && self.mon(holder).vol.uproar > 0;
                    if blocks {
                        if t == holder {
                            log_line!(self, "|-fail|{ti}|slp|[from] Uproar|[msg]");
                        } else {
                            log_line!(self, "|-fail|{ti}|slp|[from] Uproar");
                        }
                    }
                    blocks
                }
                StatusHandler::Safeguard => {
                    self.safeguard_on_set_status(t, src, effect, plain_move)
                }
                StatusHandler::Terrain => {
                    if !self.is_grounded(t) || self.semi_invulnerable(t) {
                        false
                    } else {
                        // The terrains' onSetStatus also announce Yawn's sleep; Misty Terrain
                        // announces a move with a `status`, Electric Terrain any move without secondaries.
                        let announce = status_move || effect == EffectRef::Yawn;
                        match self.field.terrain {
                            Some(Terrain::Misty) => {
                                if announce {
                                    log_line!(self, "|-activate|{ti}|move: Misty Terrain");
                                }
                                true
                            }
                            Some(Terrain::Electric) if st == Status::Slp => {
                                if plain_move || effect == EffectRef::Yawn {
                                    log_line!(self, "|-activate|{ti}|move: Electric Terrain");
                                }
                                true
                            }
                            _ => false,
                        }
                    }
                }
                StatusHandler::Other => false,
            };
            if blocked {
                return Some(h);
            }
        }
        None
    }

    /// The target's own `onSetStatus`: Purifying Salt, Insomnia and the
    /// other single-status immunities, Thermal Exchange and Water Bubble,
    /// Leaf Guard in sun. Returns true when blocked.
    fn own_blocks_status(&mut self, t: MonRef, st: Status, status_move: bool) -> bool {
        let blocked = match self.ability_kind(t) {
            AbilityKind::PurifyingSalt => true,
            AbilityKind::StatusImmune(s) => st == s || (s == Status::Psn && st == Status::Tox),
            AbilityKind::ThermalExchange | AbilityKind::WaterBubble => st == Status::Brn,
            AbilityKind::LeafGuard => self.effective_weather() == Some(Weather::Sun),
            _ => false,
        };
        if blocked && status_move {
            let ident = self.ident(t);
            let name = self.ability_name(t);
            log_line!(self, "|-immune|{ident}|[from] ability: {name}");
        }
        blocked
    }
}
