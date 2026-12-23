//! The move step as the declared-state layer runs it: [`Battle::use_move`] itself, leaving its path only where the reference probe replaces
//! a step of Showdown's (the accuracy step, and for a reading of the damage the hit loop).

use crate::battle::{Battle, MonRef, ProbeHit, ProbeMode, ProbeRun};
use crate::calc::{CritRule, HitRolls};
use crate::dex::types::TypeId;
use crate::dex::Move;
use crate::kinds::MoveKind;

impl ProbeRun {
    /// The target whose damage the run is about; `None` for a run that stops at the accuracy step.
    pub(crate) fn target(&self) -> Option<MonRef> {
        match self.mode {
            ProbeMode::Accuracy => None,
            ProbeMode::Read(t) | ProbeMode::Deal(t, ..) => Some(t),
        }
    }
}

impl Battle {
    /// The move has come to its hit loop: note whether anything was drawn on the way.
    pub(super) fn probe_note_steps(&mut self) {
        let drew = self.probe_run.is_some() && (self.rng_draws() > 0 || self.calc_draws > 0);
        if let Some(run) = self.probe_run.as_deref_mut() {
            run.steps_drew = Some(drew);
        }
    }

    /// Whether this run reads the hit in place of dealing it.
    pub(super) fn probe_reads_hit(&self) -> bool {
        self.probe_run
            .as_deref()
            .is_some_and(|run| matches!(run.mode, ProbeMode::Read(_)))
    }

    /// The hit loop of a reading run: the damage of every roll, without and with a crit, if the target is still among `live`. Nothing is dealt.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn probe_read_hit(
        &mut self,
        r: MonRef,
        live: &[MonRef],
        mv: &Move,
        kind: MoveKind,
        move_type: TypeId,
        type_changed: bool,
        spread: bool,
    ) {
        self.active_move.hit_targets = Some(live.iter().copied().collect());
        let target = self.probe_run.as_deref().and_then(ProbeRun::target);
        let Some(t) = target.filter(|t| live.contains(t)) else {
            return;
        };
        self.active_move.active_target = Some(t);
        self.move_hit = 1;
        let (_, rolls) = self.hit_rolls(r, t, mv, kind, move_type, type_changed, spread);
        // Fickle Beam's power is drawn in `getDamage`; the reading takes the usual one.
        if kind == MoveKind::FickleBeam {
            self.calc_draws += 1;
        }
        let hit = ProbeHit {
            drew: self.rng_draws() > 0 || self.calc_draws > 0,
            rolls,
            crit_rule: self.crit_rule(r, t, mv),
            multi: self.hit_count(r, mv).is_some(),
            dealt: 0,
        };
        if let Some(run) = self.probe_run.as_deref_mut() {
            run.hit = Some(hit);
        }
    }

    /// The roll and the crit a dealing run gives its target's first hit (the move's other targets take the highest roll); `None` in play
    /// and after that hit.
    pub(super) fn probe_forced_hit(&self, t: MonRef) -> Option<(u32, bool)> {
        match self.probe_run.as_deref()? {
            ProbeRun {
                mode: ProbeMode::Deal(target, roll, crit),
                hit: None,
                ..
            } => Some(if *target == t {
                (*roll, *crit)
            } else {
                (0, false)
            }),
            _ => None,
        }
    }

    /// Note what `getDamage` gave a hit of a dealing run on `t`; `before` is the count of draws when it began.
    pub(super) fn probe_dealt(&mut self, t: MonRef, dealt: u32, before: usize) {
        let draws = self.rng_draws();
        let Some(run) = self.probe_run.as_deref_mut() else {
            return;
        };
        if run.target() != Some(t) {
            run.others_drew += draws - before;
            return;
        }
        run.hit = Some(ProbeHit {
            rolls: HitRolls::default(),
            crit_rule: CritRule::Never,
            multi: false,
            dealt,
            drew: draws > run.others_drew,
        });
    }
}
