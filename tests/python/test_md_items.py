"""The items new to Regulation M-D, replayed against Showdown.

Each test plays games of `check_reference.py` (Showdown and the engine, compared after every input, the random
number generator included) on fixed Regulation M-D teams in which one side holds the item, and asserts that no game
diverges. The moves and abilities of the teams are the ones the engine supports; the other side attacks, uses Encore
and Intimidate, and the random choices switch, so the lock, the status, the boosts and the request are all reached.
"""

from __future__ import annotations

import importlib.util
import os
import random

import pytest

ninjask = pytest.importorskip("ninjask")

from ninjask.paths import ENGINE_ROOT, SHOWDOWN_DIR  # noqa: E402
from ninjask.refsim import RefSim, seed_from_int  # noqa: E402

FORMAT = "gen9championsvgc2026regmd"
GAMES = 40

needs_showdown = pytest.mark.skipif(
    not (SHOWDOWN_DIR / "dist").exists(),
    reason="Pokémon Showdown not built (scripts/setup_showdown.sh)",
)


@pytest.fixture(scope="module")
def world():
    """check_reference.py read for Regulation M-D, a reference simulator and the engine's dex."""
    saved = os.environ.get("NINJASK_FORMAT")
    os.environ["NINJASK_FORMAT"] = FORMAT
    try:
        path = ENGINE_ROOT / "scripts" / "check_reference.py"
        spec = importlib.util.spec_from_file_location("check_reference_md_items", path)
        assert spec and spec.loader
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
    finally:
        if saved is None:
            del os.environ["NINJASK_FORMAT"]
        else:
            os.environ["NINJASK_FORMAT"] = saved
    sim = RefSim()
    yield module, sim, ninjask.dex(FORMAT), ninjask.load(FORMAT)
    sim.close()


def build(world, species: str, moves: list[str], item: str = "", ability: str = "noability") -> str:
    """A packed set of `species` with the first four of `moves` the engine supports."""
    _, _, d, spec = world
    supported = set(d.implemented_moves()) | set(d.generic_moves())
    names = [spec.moves[m]["name"].replace(" ", "").replace("-", "") for m in moves if m in supported][:4]
    assert names, f"the engine supports none of {moves}"
    if ability != "noability":
        assert ability in d.supported_abilities(), f"ability {ability} is not supported"
    return f"{spec.species[species]['name']}||{item}|{ability}|{','.join(names)}|Adamant|||||50|"


def opponents(world) -> str:
    """Four attackers, one with Encore and one with Intimidate (when the engine supports them)."""
    _, _, d, _ = world
    intimidate = "intimidate" if "intimidate" in d.supported_abilities() else "noability"
    return "]".join(
        [
            build(world, "whimsicott", ["encore", "moonblast", "energyball", "protect"]),
            build(world, "incineroar", ["flareblitz", "darkestlariat", "thunderpunch", "protect"], ability=intimidate),
            build(world, "weavile", ["icepunch", "iceshard", "knockoff", "protect"]),
            build(world, "kingambit", ["ironhead", "suckerpunch", "lowkick", "protect"]),
        ]
    )


def divergences(world, mine: str, theirs: str, name: str) -> list[str]:
    module, sim, d, _ = world
    for team in (mine, theirs):
        assert not d.team_problems(team), d.team_problems(team)
    found = []
    for g in range(GAMES):
        rng = random.Random(f"{name}:{g}")
        first, second = (mine, theirs) if g % 2 == 0 else (theirs, mine)
        try:
            module.play(sim, d, seed_from_int(g, salt=f"md-items:{name}"), first, second, rng, False)
        except module.Divergence as e:
            found.append(f"game {g}: {str(e)[:1500]}")
    return found


@needs_showdown
def test_choice_band_and_choice_specs_lock_the_move_and_raise_the_stat(world):
    mine = "]".join(
        [
            build(world, "garchomp", ["earthquake", "rockslide", "dragonclaw", "protect"], item="choiceband"),
            build(world, "gardevoir", ["moonblast", "psychic", "shadowball", "protect"], item="choicespecs"),
            build(world, "gengar", ["shadowball", "sludgebomb", "thunderbolt", "protect"], item="choicespecs"),
            build(world, "hydreigon", ["darkpulse", "dracometeor", "dragonclaw", "uturn"], item="choiceband"),
        ]
    )
    assert divergences(world, mine, opponents(world), "choice") == []


@needs_showdown
def test_assault_vest_raises_special_defense_and_disables_status_moves(world):
    mine = "]".join(
        [
            build(world, "gardevoir", ["moonblast", "psychic", "protect", "willowisp"], item="assaultvest"),
            build(world, "kingambit", ["protect", "swordsdance", "recover", "taunt"], item="assaultvest"),
            build(world, "garchomp", ["earthquake", "rockslide", "dragonclaw", "swordsdance"], item="assaultvest"),
            build(world, "gengar", ["shadowball", "sludgebomb", "thunderwave", "protect"], item="assaultvest"),
        ]
    )
    assert divergences(world, mine, opponents(world), "vest") == []


@needs_showdown
def test_flame_orb_and_toxic_orb_set_their_status_at_the_end_of_the_turn(world):
    mine = "]".join(
        [
            build(world, "garchomp", ["earthquake", "rockslide", "dragonclaw", "protect"], item="flameorb"),
            build(world, "gardevoir", ["moonblast", "psychic", "shadowball", "protect"], item="toxicorb"),
            build(world, "hydreigon", ["darkpulse", "dracometeor", "dragonclaw", "protect"], item="flameorb"),
            build(world, "gengar", ["shadowball", "sludgebomb", "thunderbolt", "protect"], item="toxicorb"),
        ]
    )
    assert divergences(world, mine, opponents(world), "orbs") == []


@needs_showdown
def test_weakness_policy_and_adrenaline_orb_are_used_up_and_boost(world):
    mine = "]".join(
        [
            build(world, "garchomp", ["earthquake", "rockslide", "dragonclaw", "protect"], item="weaknesspolicy"),
            build(world, "gardevoir", ["moonblast", "psychic", "shadowball", "protect"], item="adrenalineorb"),
            build(world, "hydreigon", ["darkpulse", "dracometeor", "dragonclaw", "protect"], item="weaknesspolicy"),
            build(world, "gengar", ["shadowball", "sludgebomb", "thunderbolt", "protect"], item="adrenalineorb"),
        ]
    )
    assert divergences(world, mine, opponents(world), "policy") == []


@needs_showdown
def test_the_new_mega_stones_mega_evolve_their_holders(world):
    _, _, d, _ = world
    sets = [
        build(world, "latias", ["dracometeor", "psychic", "mistball", "protect"], item="latiasite"),
        build(world, "latios", ["dracometeor", "psychic", "lusterpurge", "protect"], item="latiosite"),
    ]
    heatran = build(world, "heatran", ["flashcannon", "earthpower", "heatwave", "protect"], item="heatranite")
    if not d.team_problems(heatran):
        sets.append(heatran)
    sets.append(build(world, "garchomp", ["earthquake", "rockslide", "dragonclaw", "protect"]))
    assert divergences(world, "]".join(sets[:4]), opponents(world), "stones") == []
