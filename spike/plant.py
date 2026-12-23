"""Put one of the five old faults back into the reading path only (throwaway control). Usage: plant.py A|B|C|D|E"""
import sys
def sub(p, a, b):
    s = open(p).read()
    assert s.count(a) == 1, (p, s.count(a), a[:80])
    open(p, "w").write(s.replace(a, b))
U, H, C = "src/moves/use_move.rs", "src/moves/hit.rs", "src/calc.rs"
def a():
    # A: the damage is calculated (its event sorts run) before a stop is asked.
    sub(U, "        // Whether a target", """        if self.probe_reads_hit() && !live.is_empty() {
            let l = live.clone();
            self.probe_read_hit(r, &l, mv, kind, move_type, type_changed, spread);
            if let Some(run) = self.probe_run.as_deref_mut() {
                run.hit = None;
            }
        }
        // Whether a target""")
def b():
    # B: a frozen user is not thawed.
    sub(U, "        self.frz_on_modify_move(r, move_id);", "        if !self.probe_reads_hit() {\n            self.frz_on_modify_move(r, move_id);\n        }")
def c():
    # C: the user that blows itself up still has HP.
    sub(U, "        self.self_destruct(r, kind);", "        if !self.probe_reads_hit() {\n            self.self_destruct(r, kind);\n        }")
def d():
    # D: the target's ground is judged without the Mold Breaker.
    sub(H, "    pub(super) fn try_hit(&mut self, src: MonRef, t: MonRef, mv: &Move, stage: u8) -> TryHit {",
        """    pub(super) fn try_hit(&mut self, src: MonRef, t: MonRef, mv: &Move, stage: u8) -> TryHit {
        let kept = self.ability_breaker;
        if self.probe_reads_hit() {
            self.ability_breaker = None;
        }
        let out = self.try_hit_as_played(src, t, mv, stage);
        self.ability_breaker = kept;
        out
    }

    fn try_hit_as_played(&mut self, src: MonRef, t: MonRef, mv: &Move, stage: u8) -> TryHit {""")
def e():
    # E: without power the modifiers are asked all the same.
    sub(C, "        // Without power (`None`) `getDamage` is 0, crit or not, and asks nothing more.",
        "        let _ = self.plant_mods(r, t, mv, kind, move_type, spread);\n        // Without power")
    sub("src/moves/damage.rs", "    /// `getDamage` after its crit:", """    #[allow(clippy::too_many_arguments)]
    pub(crate) fn plant_mods(
        &mut self,
        src: MonRef,
        tgt: MonRef,
        mv: &Move,
        kind: MoveKind,
        move_type: TypeId,
        spread: bool,
    ) -> DamageMods {
        self.damage_mods(src, tgt, mv, kind, move_type, false, spread, 0)
    }

    /// `getDamage` after its crit:""")
{"A": a, "B": b, "C": c, "D": d, "E": e}[sys.argv[1]]()
