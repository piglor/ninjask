"""Battle Bond (Greninja-Bond) at the Regulation M-D pin, replayed against Showdown.

Each test plays one scripted game of `check_reference.py` (Showdown and the engine, compared after every input:
log lines, state projection, the RNG state, the requests and whether a choice is accepted), then random choices
to the end of the game. A divergence raises. The assertions on the log say that the scenario happened.
"""

from __future__ import annotations

import importlib.util
import os
import random
import re

import pytest

ninjask = pytest.importorskip("ninjask")

from ninjask.paths import ENGINE_ROOT, SHOWDOWN_DIR  # noqa: E402
from ninjask.refsim import RefSim, seed_from_int  # noqa: E402

FORMAT = "gen9championsvgc2026regmd"

needs_showdown = pytest.mark.skipif(
    not (SHOWDOWN_DIR / "dist").exists(),
    reason="Pokémon Showdown not built (scripts/setup_showdown.sh)",
)


@pytest.fixture(scope="module")
def cr():
    """check_reference.py read for Regulation M-D."""
    saved = os.environ.get("NINJASK_FORMAT")
    os.environ["NINJASK_FORMAT"] = FORMAT
    try:
        path = ENGINE_ROOT / "scripts" / "check_reference.py"
        spec = importlib.util.spec_from_file_location("check_reference_md_battlebond", path)
        assert spec and spec.loader
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
    finally:
        if saved is None:
            del os.environ["NINJASK_FORMAT"]
        else:
            os.environ["NINJASK_FORMAT"] = saved
    return module


class Script:
    """Stands in for the `random.Random` of `check_reference.play`: the scripted choices first, then random ones."""

    def __init__(self, steps):
        self.steps = list(steps)
        self.rng = random.Random(1)

    def choice(self, options):
        options = list(options)
        if not self.steps:
            return self.rng.choice(options)
        step = self.steps.pop(0)
        if isinstance(step, str):
            assert step in options, (step, options)
            return step
        for option in options:
            parts = option.split(", ")
            if len(parts) == len(step) and all(re.fullmatch(p, part) for p, part in zip(step, parts)):
                return option
        raise AssertionError(f"no choice matches {step}: {options}")


def play(cr, t1, t2, steps, seed, capsys):
    """Play the script, then random choices to the end; returns the omniscient log lines."""
    with RefSim() as sim:
        cr.play(sim, ninjask.dex(FORMAT), seed_from_int(seed, salt="md-battlebond"), t1, t2, Script(steps), True)
    lines = [line.strip() for line in capsys.readouterr().out.splitlines()]
    return [line for line in lines if line.startswith("|")]


def mon(species, ability, moves, item="", nature="Hardy"):
    return f"{species}||{item}|{ability}|{','.join(moves)}|{nature}||M|||50|"


def team(*mons):
    return "]".join(mons)


PREVIEW = "team 1234"
IDLE = ("Recover", "Protect")
SPENT = ("Teatime", "Detect")
GRENINJA = mon("Greninja-Bond", "battlebond", ("AerialAce", "Protect", "Teatime", "Detect"), "choiceband", "Adamant")
BENCH = (mon("Snorlax", "thickfat", IDLE), mon("Clefable", "magicguard", IDLE), mon("Umbreon", "synchronize", IDLE))
# Two Aerial Aces from a Choice Band Adamant Greninja-Bond knock out a Grass type (Whimsicott, Venusaur).
FOES = team(
    mon("Whimsicott", "prankster", SPENT),
    mon("Venusaur", "chlorophyll", SPENT),
    mon("Umbreon", "synchronize", SPENT),
    mon("Weavile", "pressure", SPENT),
)
MINE = team(GRENINJA, *BENCH)
BOND = "|-ability|p1a: Greninja|Battle Bond|boost"
ACTIVATE = "|-activate|p1a: Greninja|ability: Battle Bond"
HIT_A = (r"move 1 1", r"move 1")
HIT_B = (r"move 1 2", r"move 1")
IDLE_FOES = (r"move 1", r"move 1")
REPLACE = (r"switch 3", r"pass")


@needs_showdown
def test_a_ko_with_a_move_boosts_atk_spa_spe(cr, capsys):
    log = play(cr, MINE, FOES, [PREVIEW, PREVIEW, HIT_A, IDLE_FOES, HIT_A, IDLE_FOES], 1, capsys)
    faint = log.index("|faint|p2a: Whimsicott")
    assert log[faint + 1 : faint + 6] == [
        BOND,
        "|-boost|p1a: Greninja|atk|1",
        "|-boost|p1a: Greninja|spa|1",
        "|-boost|p1a: Greninja|spe|1",
        ACTIVATE,
    ], log[faint : faint + 8]


@needs_showdown
def test_it_triggers_once_per_battle(cr, capsys):
    script = [PREVIEW, PREVIEW, HIT_A, IDLE_FOES, HIT_A, IDLE_FOES, REPLACE, HIT_B, IDLE_FOES, HIT_B, IDLE_FOES]
    log = play(cr, MINE, FOES, script, 2, capsys)
    assert "|faint|p2b: Venusaur" in log
    assert log.count(ACTIVATE) == 1
    assert log.count(BOND) == 1

