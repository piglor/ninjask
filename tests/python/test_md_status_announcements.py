"""Which blocks of a status announce themselves, replayed against Showdown after every input.

Showdown's handlers of `SetStatus` announce on different tests of the effect: Flower Veil, Safeguard and Electric Terrain on a
Move without secondaries (`effect.effectType === 'Move' && !effect.secondaries`), Misty Terrain and the abilities' own
immunities on a Move with a `status`, Sweet Veil always. Baneful Bunker's poison is cast with the move itself as the effect
(`trySetStatus('psn', target, getActiveMove('Baneful Bunker'))`): a Move without secondaries and without a `status`. Found by
the Regulation M-D native campaign (battle fresh/uniform-all/66336: Chesnaught's Zen Headbutt on a protected Toxapex,
Floette-Eternal beside it, whose Flower Veil announces the block). Each test plays the preview and two turns of fixed teams and
fails on the first difference of the log, the state, the requests or the random number generator.
"""

from __future__ import annotations

import importlib.util
import os

import pytest

ninjask = pytest.importorskip("ninjask")

from ninjask.paths import ENGINE_ROOT, SHOWDOWN_DIR  # noqa: E402
from ninjask.refsim import RefSim, seed_from_int  # noqa: E402

FORMAT = "gen9championsvgc2026regmd"

needs_showdown = pytest.mark.skipif(
    not (SHOWDOWN_DIR / "dist").exists(),
    reason="Pokémon Showdown not built (scripts/setup_showdown.sh)",
)

ATTACK_TEAM = "]".join(
    [
        "Toxapex||BlackGlasses|Regenerator|BanefulBunker,Protect,Recover,Toxic|Bold|||||50|",
        "Cinderace||BlackBelt|Blaze|PyroBall,Protect,UTurn,Facade|Jolly|||||50|",
        "Garchomp||ChestoBerry|RoughSkin|Earthquake,Protect,DragonClaw,RockSlide|Adamant|||||50|",
        "Gengar||ChestoBerry|CursedBody|ShadowBall,Protect,SludgeBomb,Thunderbolt|Timid|||||50|",
    ]
)


def opponents(first: str, second: str) -> str:
    """A side whose leads are `first` and `second` (packed sets), with two reserves."""
    reserves = [
        "Kingambit||BlackGlasses|Defiant|SuckerPunch,Protect,IronHead,KnockOff|Adamant|||||50|",
        "Dragonite||ChestoBerry|InnerFocus|ExtremeSpeed,Protect,DragonClaw,FirePunch|Adamant|||||50|",
    ]
    return "]".join([first, second, *reserves])


CHESNAUGHT = "Chesnaught||ChestoBerry|Overgrow|{moves}|Impish|||||50|"
FLOETTE = "Floette-Eternal||DampRock|FlowerVeil|Protect,Moonblast,PollenPuff,Recover|Modest|||||50|"
KINGAMBIT = "Kingambit||BlackGlasses|Defiant|Protect,SuckerPunch,IronHead,KnockOff|Adamant|||||50|"


class _Turns:
    """Stands in for the `random.Random` of `check_reference.play`: the recorded choices of each side, then stop."""

    class Stop(Exception):
        pass

    def __init__(self, p1: list[str], p2: list[str]) -> None:
        self.queues = {"p1": ["team 1234", *p1], "p2": ["team 1234", *p2]}
        self.side = ""

    def note(self, request: dict) -> None:
        self.side = request["side"]["id"]

    def choice(self, options):
        queue = self.queues[self.side]
        if not queue:
            raise _Turns.Stop
        return queue.pop(0)


@pytest.fixture(scope="module")
def world():
    saved = os.environ.get("NINJASK_FORMAT")
    os.environ["NINJASK_FORMAT"] = FORMAT
    try:
        path = ENGINE_ROOT / "scripts" / "check_reference.py"
        spec = importlib.util.spec_from_file_location("check_reference_md_status_announcements", path)
        assert spec and spec.loader
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
    finally:
        if saved is None:
            del os.environ["NINJASK_FORMAT"]
        else:
            os.environ["NINJASK_FORMAT"] = saved
    sim = RefSim()
    yield module, sim, ninjask.dex(FORMAT)
    sim.close()


def play_turns(world, mine: str, theirs: str, p1: list[str], p2: list[str], name: str) -> None:
    """Play the preview and the listed turns of both sides, comparing the engine with Showdown after every input."""
    module, sim, d = world
    for team in (mine, theirs):
        assert not d.team_problems(team), d.team_problems(team)
    script = _Turns(p1, p2)
    joint, preview = module.joint_choices, module.team_preview_choices

    def noting(real):
        def wrapped(request, *args, **kwargs):
            script.note(request)
            return real(request, *args, **kwargs)

        return wrapped

    module.joint_choices, module.team_preview_choices = noting(joint), noting(preview)
    try:
        module.play(sim, d, seed_from_int(66336, salt=f"md-status:{name}"), mine, theirs, script, False)
    except _Turns.Stop:
        pass
    finally:
        module.joint_choices, module.team_preview_choices = joint, preview
    assert not any(script.queues.values()), f"choices not used: {script.queues}"


@needs_showdown
def test_flower_veil_announces_its_block_of_baneful_bunkers_poison(world):
    """The battle of the campaign: the Grass type touches the Baneful Bunker user, its ally holds Flower Veil."""
    theirs = opponents(CHESNAUGHT.format(moves="ZenHeadbutt,Protect,SeedBomb,BodyPress"), FLOETTE)
    play_turns(world, ATTACK_TEAM, theirs, ["move 1, move 1 1"], ["move 1 1, move 1"], "flower-veil")


@needs_showdown
def test_flower_veil_announces_its_block_of_a_status_move(world):
    """Toxic is a Move with a `status`: Flower Veil announces, the abilities' own immunities too."""
    theirs = opponents(CHESNAUGHT.format(moves="Protect,ZenHeadbutt,SeedBomb,BodyPress"), FLOETTE)
    play_turns(world, ATTACK_TEAM, theirs, ["move 4 1, move 2"], ["move 1, move 1"], "flower-veil-toxic")


@needs_showdown
def test_safeguard_announces_its_block_of_baneful_bunkers_poison(world):
    """Safeguard on the attacker's side, set on turn 1, then the contact move into Baneful Bunker on turn 2."""
    theirs = opponents(CHESNAUGHT.format(moves="Safeguard,ZenHeadbutt,Protect,SeedBomb"), KINGAMBIT)
    play_turns(world, ATTACK_TEAM, theirs, ["move 3, move 2", "move 1, move 4 2"], ["move 1, move 1", "move 2 1, move 2 1"], "safeguard")


@needs_showdown
def test_misty_terrain_blocks_baneful_bunkers_poison_without_a_line(world):
    """Misty Terrain announces a Move with a `status`, not Baneful Bunker's poison: the log has no line for it."""
    theirs = opponents(CHESNAUGHT.format(moves="MistyTerrain,ZenHeadbutt,Protect,SeedBomb"), KINGAMBIT)
    play_turns(world, ATTACK_TEAM, theirs, ["move 3, move 2", "move 1, move 4 2"], ["move 1, move 1", "move 2 1, move 2 1"], "misty")


@needs_showdown
def test_misty_terrain_announces_its_block_of_a_status_move(world):
    theirs = opponents(CHESNAUGHT.format(moves="MistyTerrain,ZenHeadbutt,Protect,SeedBomb"), KINGAMBIT)
    play_turns(world, ATTACK_TEAM, theirs, ["move 3, move 2", "move 4 1, move 4 2"], ["move 1, move 1", "move 4 1, move 2 1"], "misty-toxic")
