"""Commander (Tatsugiri hides inside Dondozo) and Order Up at the Regulation M-D pin, replayed against Showdown.

Each test plays one scripted game of `check_reference.py` on fixed Regulation M-D teams (Showdown and the engine,
compared after every input: log lines, state projection with its volatiles, the RNG state, the requests and
whether a choice is accepted), then random choices to the end of the game. A divergence raises. The assertions on
the log say that the scenario happened.

The script entries are patterns for the parts of a joint choice (`pass`, `move 1 1`): the first offered choice
that matches all of them is made. A team preview entry is the choice itself.
"""

from __future__ import annotations

import importlib.util
import json
import os
import random
import re

import pytest

ninjask = pytest.importorskip("ninjask")

from ninjask.paths import ENGINE_ROOT, SHOWDOWN_DIR  # noqa: E402
from ninjask.refsim import Battle, RefSim, seed_from_int  # noqa: E402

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
        spec = importlib.util.spec_from_file_location("check_reference_md_commander", path)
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
    """Play the script, then random choices to the end, comparing with Showdown after every input; returns the
    omniscient log lines."""
    with RefSim() as sim:
        cr.play(sim, ninjask.dex(FORMAT), seed_from_int(seed, salt="md-commander"), t1, t2, Script(steps), True)
    lines = [line.strip() for line in capsys.readouterr().out.splitlines()]
    return [line for line in lines if line.startswith("|")]


def mon(species, ability, moves, item="", gender="M"):
    return f"{species}||{item}|{ability}|{','.join(moves)}|Hardy||{gender}|||50|"


def team(*mons):
    return "]".join(mons)


IDLE = ("Teatime", "BodySlam", "Protect", "Detect")
DONDOZO = mon("Dondozo", "unaware", ("OrderUp", "Protect", "Earthquake", "Surf"))
TATSUGIRI = mon("Tatsugiri", "commander", ("MuddyWater", "Protect", "HelpingHand", "Surf"))
BENCH = (mon("Slowbro", "oblivious", IDLE), mon("Pikachu", "static", IDLE))
# p2a Kingambit: 1 single target, 2 spread (Rock Slide), 3 Perish Song, 4 idle;
# p2b Incineroar: 1 single target, 2 spread (Earthquake), 3 a random-target move (Outrage), 4 idle.
KINGAMBIT = mon("Kingambit", "defiant", ("IronHead", "RockSlide", "PerishSong", "Teatime"))
INCINEROAR = mon("Incineroar", "intimidate", ("FlareBlitz", "Earthquake", "Outrage", "Teatime"))
OPPONENTS = team(KINGAMBIT, INCINEROAR, mon("Whimsicott", "prankster", IDLE), mon("Weavile", "pressure", IDLE))
PREVIEW = "team 1234"
ACTIVATION = "|-activate|p1a: Tatsugiri|ability: Commander|[of] p1b: Dondozo"
PASS = r"pass"
IDLE_TURN = (r"move 4", r"move 4")


def mine(tatsugiri=TATSUGIRI, dondozo=DONDOZO):
    return team(tatsugiri, dondozo, *BENCH)


def damaged(log, who, turns=2):
    """The damage lines of `who` in the scripted turns (random play follows them)."""
    end = f"|turn|{turns + 1}"
    scripted = log[: log.index(end)] if end in log else log
    return [line for line in scripted if line.startswith(f"|-damage|{who}|")]


@needs_showdown
def test_commander_activates_when_both_lead(cr, capsys):
    log = play(cr, mine(), OPPONENTS, [PREVIEW, PREVIEW, (PASS, r"move 1 1"), IDLE_TURN], 1, capsys)
    at = log.index(ACTIVATION)
    # The Dondozo's boosts follow, in the order of the volatile's start.
    assert [line.split("|")[2:4] for line in log[at + 1 : at + 6]] == [
        ["p1b: Dondozo", "atk"],
        ["p1b: Dondozo", "spa"],
        ["p1b: Dondozo", "spe"],
        ["p1b: Dondozo", "def"],
        ["p1b: Dondozo", "spd"],
    ], log[at : at + 7]
    assert all(line.endswith("|2") for line in log[at + 1 : at + 6])


@needs_showdown
def test_commander_activates_when_dondozo_switches_in(cr, capsys):
    t1 = team(TATSUGIRI, BENCH[0], DONDOZO, BENCH[1])
    script = [PREVIEW, PREVIEW, (r"move 1", r"switch 3"), IDLE_TURN]
    log = play(cr, t1, OPPONENTS, script, 2, capsys)
    assert ACTIVATION in log


@needs_showdown
def test_commander_activates_when_tatsugiri_switches_in(cr, capsys):
    t1 = team(DONDOZO, BENCH[0], TATSUGIRI, BENCH[1])
    log = play(cr, t1, OPPONENTS, [PREVIEW, PREVIEW, (r"move 1 1", r"switch 3"), IDLE_TURN], 3, capsys)
    assert "|-activate|p1b: Tatsugiri|ability: Commander|[of] p1a: Dondozo" in log


@needs_showdown
@pytest.mark.parametrize(
    ("species", "stat"), [("Tatsugiri", "atk"), ("Tatsugiri-Droopy", "def"), ("Tatsugiri-Stretchy", "spe")]
)
def test_order_up_boosts_by_the_tatsugiri_forme(cr, capsys, species, stat):
    tatsugiri = mon(species, "commander", ("MuddyWater", "Protect", "HelpingHand", "Surf"))
    script = [PREVIEW, PREVIEW, (PASS, r"move 1 1"), IDLE_TURN]
    log = play(cr, mine(tatsugiri), OPPONENTS, script, 4, capsys)
    used = next(i for i, line in enumerate(log) if line.startswith("|move|p1b: Dondozo|Order Up|"))
    boosts = [line for line in log[used:] if line.startswith("|-boost|p1b: Dondozo|")][:1]
    assert boosts == [f"|-boost|p1b: Dondozo|{stat}|1"], log[used : used + 8]


@needs_showdown
def test_order_up_without_a_commanding_tatsugiri_boosts_nothing(cr, capsys):
    t1 = team(DONDOZO, BENCH[0], TATSUGIRI, BENCH[1])
    log = play(cr, t1, OPPONENTS, [PREVIEW, PREVIEW, (r"move 1 1", r"move 1"), IDLE_TURN], 5, capsys)
    used = next(i for i, line in enumerate(log) if line.startswith("|move|p1a: Dondozo|Order Up|"))
    assert not [line for line in log[used : used + 6] if line.startswith("|-boost|p1a: Dondozo|")]
    assert ACTIVATION not in log


@needs_showdown
def test_a_move_aimed_at_the_commanding_tatsugiri_goes_to_dondozo(cr, capsys):
    script = [PREVIEW, PREVIEW, (PASS, r"move 2"), (r"move 1 1", r"move 1 1")]
    log = play(cr, mine(), OPPONENTS, script, 6, capsys)
    assert ACTIVATION in log
    assert not damaged(log, "p1a: Tatsugiri")
    assert damaged(log, "p1b: Dondozo")


@needs_showdown
def test_spread_moves_skip_the_commanding_tatsugiri(cr, capsys):
    # Rock Slide hits both foes, Earthquake everyone adjacent.
    script = [PREVIEW, PREVIEW, (PASS, r"move 2"), (r"move 2", r"move 2")]
    log = play(cr, mine(), OPPONENTS, script, 7, capsys)
    assert ACTIVATION in log
    assert not damaged(log, "p1a: Tatsugiri")
    assert damaged(log, "p1b: Dondozo")


@needs_showdown
def test_a_random_target_move_skips_the_commanding_tatsugiri(cr, capsys):
    # Outrage picks a target at random on each of its turns.
    script = [PREVIEW, PREVIEW, (PASS, r"move 2"), (r"move 4", r"move 3"), (PASS, r"move 2"), (r"move 4", r"move .*")]
    log = play(cr, mine(), OPPONENTS, script, 8, capsys)
    assert ACTIVATION in log
    assert [line for line in log if "|Outrage|" in line and line.startswith("|move|p2b")]
    assert not damaged(log, "p1a: Tatsugiri", turns=3)


@needs_showdown
def test_the_commanding_tatsugiri_is_out_of_reach_of_its_ally_s_spread_move(cr, capsys):
    script = [PREVIEW, PREVIEW, (PASS, r"move 4"), IDLE_TURN]
    log = play(cr, mine(), OPPONENTS, script, 9, capsys)
    assert ACTIVATION in log
    assert not damaged(log, "p1a: Tatsugiri", turns=1)


@needs_showdown
def test_dondozo_fainting_ends_the_command_silently(cr, capsys):
    # Perish Song reaches Dondozo (and misses the commanding Tatsugiri); three turns later Dondozo faints.
    script = [PREVIEW, PREVIEW, (PASS, r"move 2"), (r"move 3", r"move 4")] + [(PASS, r"move 2"), IDLE_TURN] * 3
    log = play(cr, mine(), OPPONENTS, script, 10, capsys)
    assert ACTIVATION in log
    assert "|-miss|p2a: Kingambit|p1a: Tatsugiri" in log
    gone = log.index("|faint|p1b: Dondozo")
    assert not [line for line in log[gone : gone + 6] if "Commander" in line or "commanding" in line]


@needs_showdown
def test_tatsugiri_moves_again_once_dondozo_is_gone(cr, capsys):
    script = [PREVIEW, PREVIEW, (PASS, r"move 2"), (r"move 3", r"move 4")] + [(PASS, r"move 2"), IDLE_TURN] * 3
    log = play(cr, mine(), OPPONENTS, script, 11, capsys)
    after = log[log.index("|faint|p1b: Dondozo") :]
    assert any(line.startswith("|move|p1a: Tatsugiri|") for line in after) or any(
        line.startswith("|win|") for line in after
    )


@needs_showdown
def test_a_tatsugiri_that_mega_evolved_does_not_command(cr, capsys):
    tatsugiri = mon("Tatsugiri", "commander", ("MuddyWater", "Protect", "HelpingHand", "Surf"), item="tatsugirinite")
    t1 = team(tatsugiri, BENCH[0], DONDOZO, BENCH[1])
    script = [PREVIEW, PREVIEW, (r"move 1 mega", r"move 1"), IDLE_TURN, (PASS, r"switch 3"), IDLE_TURN]
    log = play(cr, t1, OPPONENTS, script, 12, capsys)
    assert any("|detailschange|p1a: Tatsugiri" in line for line in log)
    assert ACTIVATION not in log


@needs_showdown
def test_the_request_flags_the_commanding_tatsugiri_and_forces_the_pass(cr):
    """Both simulators send `commanding` in the request and agree on which choices they take."""
    d = ninjask.dex(FORMAT)
    seed = seed_from_int(13, salt="md-commander")
    with RefSim() as sim:
        sd = Battle(sim, FORMAT, seed, ("Player 1", mine()), ("Player 2", OPPONENTS))
        obs = sd.start(omniscient=True, trace=True)
        eng = ninjask.Battle.reference(d, mine(), OPPONENTS, seed)
        if cr._refsim_spec(FORMAT).open_team_sheets:
            eng.show_team_sheets()
        for side in ("p1", "p2"):
            obs = sd.choose(side, PREVIEW, omniscient=True)
            eng.choose(side, PREVIEW)
        theirs = obs.requests["p1"]
        ours = json.loads(eng.request("p1"))
        assert [p.get("commanding") for p in theirs["side"]["pokemon"][:2]] == [True, False]
        assert [p.get("commanding") for p in ours["side"]["pokemon"][:2]] == [True, False]
        accepted = []
        for choice in ("move 1 1, move 1 1", "pass, pass", "move 1 1"):
            obs = sd.choose("p1", choice, omniscient=True)
            try:
                eng.choose("p1", choice)
                refused = False
            except ValueError:
                refused = True
            assert bool(obs.accepted) == (not refused), (choice, obs.errors, refused)
            accepted.append(bool(obs.accepted))
        assert accepted[-1], accepted


@needs_showdown
def test_baton_pass_does_not_hand_on_commanded(cr, capsys):
    """`commanded` is `noCopy`: the Pokémon that a commanded Dondozo Baton Passes to is not trapped by it, and the Tatsugiri
    stops commanding (Showdown and the engine are compared after every input, state projections included)."""
    dondozo = mon("Dondozo", "unaware", ("BatonPass", "Protect", "Earthquake", "Surf"))
    script = [PREVIEW, PREVIEW, (PASS, r"move 1"), IDLE_TURN, (PASS, r"switch 3")]
    log = play(cr, mine(dondozo=dondozo), OPPONENTS, script, 3, capsys)
    assert ACTIVATION in log
    assert any(line.startswith("|move|p1b: Dondozo|Baton Pass") for line in log), log
