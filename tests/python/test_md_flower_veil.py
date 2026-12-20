"""Flower Veil announces its block of Baneful Bunker's poison, replayed against Showdown after every input.

A Grass type whose ally has Flower Veil makes contact with a Pokémon that used Baneful Bunker. Showdown passes the move as the
status effect (`trySetStatus('psn', target, getActiveMove('Baneful Bunker'))`), a Move without secondaries, so Flower Veil
adds `|-block|<Grass type>|ability: Flower Veil|[of] <holder>` before it stops the status. Found by the Regulation M-D native
campaign (battle fresh/uniform-all/66336: Chesnaught's Zen Headbutt on a protected Toxapex, Floette-Eternal beside it).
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

# Toxapex and Cinderace lead; Chesnaught (Grass) and Floette-Eternal (Flower Veil) lead the other side.
P1 = "]".join(
    [
        "Toxapex||BlackGlasses|Regenerator|BanefulBunker,Protect,Recover,Toxic|Bold|||||50|",
        "Cinderace||BlackBelt|Blaze|PyroBall,Protect,UTurn,Facade|Jolly|||||50|",
        "Garchomp||ChestoBerry|RoughSkin|Earthquake,Protect,DragonClaw,RockSlide|Adamant|||||50|",
        "Gengar||ChestoBerry|CursedBody|ShadowBall,Protect,SludgeBomb,Thunderbolt|Timid|||||50|",
    ]
)
P2 = "]".join(
    [
        "Chesnaught||ChestoBerry|Overgrow|ZenHeadbutt,Protect,SeedBomb,BodyPress|Impish|||||50|",
        "Floette-Eternal||DampRock|FlowerVeil|Protect,Moonblast,PollenPuff,Recover|Modest|||||50|",
        "Kingambit||BlackGlasses|Defiant|SuckerPunch,Protect,IronHead,KnockOff|Adamant|||||50|",
        "Dragonite||ChestoBerry|InnerFocus|ExtremeSpeed,Protect,DragonClaw,FirePunch|Adamant|||||50|",
    ]
)


class _OneTurn:
    """Stands in for the `random.Random` of `check_reference.play`: the choices of the preview and the first turn, then stop."""

    class Stop(Exception):
        pass

    def __init__(self, module) -> None:
        self.module = module
        self.queues = {
            "p1": ["team 1234", "move 1, move 1 1"],
            "p2": ["team 1234", "move 1 1, move 1"],
        }
        self.side = ""

    def note(self, request: dict) -> None:
        self.side = request["side"]["id"]

    def choice(self, options):
        queue = self.queues[self.side]
        if not queue:
            raise _OneTurn.Stop
        return queue.pop(0)


@pytest.fixture(scope="module")
def world():
    saved = os.environ.get("NINJASK_FORMAT")
    os.environ["NINJASK_FORMAT"] = FORMAT
    try:
        path = ENGINE_ROOT / "scripts" / "check_reference.py"
        spec = importlib.util.spec_from_file_location("check_reference_md_flower_veil", path)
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


@needs_showdown
def test_flower_veil_announces_its_block_of_baneful_bunkers_poison(world):
    module, sim, d = world
    for team in (P1, P2):
        assert not d.team_problems(team), d.team_problems(team)
    script = _OneTurn(module)
    joint, preview = module.joint_choices, module.team_preview_choices

    def noting(real):
        def wrapped(request, *args, **kwargs):
            script.note(request)
            return real(request, *args, **kwargs)

        return wrapped

    module.joint_choices, module.team_preview_choices = noting(joint), noting(preview)
    try:
        module.play(sim, d, seed_from_int(66336, salt="md-flower-veil"), P1, P2, script, False)
    except _OneTurn.Stop:
        pass
    finally:
        module.joint_choices, module.team_preview_choices = joint, preview
    assert not any(script.queues.values()), f"choices not used: {script.queues}"
