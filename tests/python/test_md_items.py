"""The items new to Regulation M-D, replayed against Showdown.

Each test plays games of `check_reference.py` (Showdown and the engine, compared after every input, the random
number generator included) on fixed Regulation M-D teams in which one side holds the item, and asserts that no game
diverges. The moves and abilities of the teams are the ones the engine supports; the other side attacks, uses Encore
and Intimidate, and the random choices switch, so the lock, the status, the boosts and the request are all reached.
"""

from __future__ import annotations

import importlib.util
import json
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


# Mirror Herb: its holder copies the positive stat changes of its foes (summed over every boost it sees) and uses
# itself up at the next AfterMove, AfterMega, switch-in or end of turn. The other side raises its stats in every way
# the format has: setup moves, moves that raise a foe (Spicy Extract, Swagger, Flatter), abilities (Defiant,
# Competitive and Contrary against Intimidate, Speed Boost, Moody, Opportunist), items (Weakness Policy, Adrenaline
# Orb) and Commander-free doubles boosts (Coaching raises both allies at once).


def _ability(world, ability: str) -> str:
    """`ability` when the engine supports it, else no ability (the team still plays)."""
    _, _, d, _ = world
    return ability if ability in d.supported_abilities() else "noability"


def boosters(world) -> str:
    """Four Pokémon that raise their own stats and their ally's, two at a time when they can."""
    return "]".join(
        [
            build(world, "garchomp", ["swordsdance", "earthquake", "rockslide", "protect"]),
            build(world, "volcarona", ["quiverdance", "fierydance", "bugbuzz", "protect"]),
            build(world, "dragonite", ["dragondance", "extremespeed", "coaching", "protect"]),
            build(world, "gardevoir", ["nastyplot", "calmmind", "moonblast", "protect"]),
        ]
    )


@needs_showdown
def test_mirror_herb_copies_the_raises_of_the_foes_once(world):
    mine = "]".join(
        [
            build(world, "kingambit", ["ironhead", "suckerpunch", "swordsdance", "protect"], item="mirrorherb"),
            build(world, "hydreigon", ["darkpulse", "dracometeor", "nastyplot", "protect"], item="mirrorherb"),
            build(world, "incineroar", ["flareblitz", "darkestlariat", "fakeout", "protect"], item="mirrorherb"),
            build(world, "gengar", ["shadowball", "sludgebomb", "thunderbolt", "protect"], item="mirrorherb"),
        ]
    )
    assert divergences(world, mine, boosters(world), "mirrorherb") == []


@needs_showdown
def test_mirror_herb_and_opportunist_do_not_copy_each_other(world):
    opportunist = _ability(world, "opportunist")
    mine = "]".join(
        [
            build(world, "espathra", ["storedpower", "dazzlinggleam", "calmmind", "protect"], "mirrorherb", opportunist),
            build(world, "garchomp", ["swordsdance", "earthquake", "rockslide", "protect"], item="mirrorherb"),
            build(world, "dragonite", ["dragondance", "extremespeed", "earthquake", "protect"], ability=opportunist),
            build(world, "gardevoir", ["nastyplot", "moonblast", "psychic", "protect"], item="mirrorherb"),
        ]
    )
    theirs = "]".join(
        [
            build(world, "espathra", ["storedpower", "dazzlinggleam", "nastyplot", "protect"], "mirrorherb", opportunist),
            build(world, "kingambit", ["swordsdance", "ironhead", "suckerpunch", "protect"], item="mirrorherb"),
            build(world, "volcarona", ["quiverdance", "fierydance", "bugbuzz", "protect"], ability=opportunist),
            build(world, "hydreigon", ["nastyplot", "darkpulse", "dracometeor", "protect"], item="mirrorherb"),
        ]
    )
    assert divergences(world, mine, theirs, "mirrorherb-opportunist") == []


@needs_showdown
def test_mirror_herb_copies_raises_from_abilities_items_and_moves_on_a_foe(world):
    intimidate = _ability(world, "intimidate")
    mine = "]".join(
        [
            build(world, "incineroar", ["fakeout", "flareblitz", "partingshot", "swagger"], "mirrorherb", intimidate),
            build(world, "gyarados", ["waterfall", "flatter", "icefang", "protect"], "mirrorherb", intimidate),
            build(world, "sinistcha", ["spicyextract", "matchagotcha", "swagger", "protect"], item="mirrorherb"),
            build(world, "hatterene", ["dazzlinggleam", "psychic", "flatter", "protect"], item="mirrorherb"),
        ]
    )
    theirs = "]".join(
        [
            build(world, "kingambit", ["ironhead", "suckerpunch", "lowkick", "protect"], ability=_ability(world, "defiant")),
            build(world, "milotic", ["scald", "icebeam", "hypnosis", "protect"], ability=_ability(world, "competitive")),
            build(world, "malamar", ["superpower", "psychocut", "knockoff", "protect"], ability=_ability(world, "contrary")),
            build(world, "garchomp", ["earthquake", "rockslide", "dragonclaw", "protect"], item="weaknesspolicy"),
            build(world, "volcarona", ["fierydance", "bugbuzz", "gigadrain", "protect"], ability=_ability(world, "speedboost")),
            build(world, "glalie", ["icebeam", "freezedry", "protect", "icywind"], "adrenalineorb", _ability(world, "moody")),
        ]
    )
    assert divergences(world, mine, theirs, "mirrorherb-sources") == []


@needs_showdown
def test_mirror_herb_holders_with_simple_or_contrary_and_mega_evolution(world):
    mine = "]".join(
        [
            build(world, "malamar", ["psychocut", "knockoff", "superpower", "protect"], "mirrorherb", _ability(world, "contrary")),
            build(world, "oranguru", ["psychic", "foulplay", "nastyplot", "protect"], "mirrorherb", _ability(world, "simple")),
            build(world, "garchomp", ["earthquake", "rockslide", "dragonclaw", "protect"], item="mirrorherb"),
            build(world, "lucario", ["aurasphere", "flashcannon", "nastyplot", "protect"], item="lucarionite"),
        ]
    )
    theirs = "]".join(
        [
            build(world, "charizard", ["dragondance", "flareblitz", "dragonclaw", "protect"], item="charizarditex"),
            build(world, "dragonite", ["dragondance", "extremespeed", "coaching", "protect"]),
            build(world, "gardevoir", ["calmmind", "moonblast", "psychic", "protect"], item="mirrorherb"),
            build(world, "scizor", ["swordsdance", "bulletpunch", "uturn", "protect"], item="scizorite"),
        ]
    )
    assert divergences(world, mine, theirs, "mirrorherb-simple-mega") == []


@needs_showdown
def test_mirror_herb_taken_flung_ignored_or_copied_by_other_means(world):
    mine = "]".join(
        [
            build(world, "grimmsnarl", ["knockoff", "spiritbreak", "thunderwave", "fling"], item="mirrorherb"),
            build(world, "hatterene", ["magicroom", "trick", "dazzlinggleam", "psychic"], item="mirrorherb"),
            build(world, "lopunny", ["fakeout", "closecombat", "batonpass", "protect"], "mirrorherb", _ability(world, "klutz")),
            # A Trick that fails (the user's Mega Stone stays) still takes the target's herb and puts it back
            # with a cleared state.
            build(world, "metagross", ["trick", "psychup", "ironhead", "protect"], item="metagrossite"),
        ]
    )
    theirs = "]".join(
        [
            build(world, "garchomp", ["swordsdance", "earthquake", "rockslide", "protect"], item="mirrorherb"),
            build(world, "volcarona", ["quiverdance", "fierydance", "bugbuzz", "protect"]),
            build(world, "dragonite", ["dragondance", "extremespeed", "coaching", "haze"]),
            build(world, "milotic", ["scald", "haze", "icebeam", "protect"], item="mirrorherb"),
        ]
    )
    assert divergences(world, mine, theirs, "mirrorherb-removal") == []


@needs_showdown
def test_import_restores_a_ready_mirror_herb_and_its_boosts_in_order(world):
    """A ready Mirror Herb is used up before any request, so this position is made from a real one: the pending
    boosts are written into its projection's item state, and the first move's AfterMove uses the herb."""
    from ninjask.refsim import Battle
    from ninjask.verify import restore_diff

    _, sim, d, _ = world
    guard = ["protect", "moonblast"]
    mine = "]".join(
        [
            build(world, "garchomp", ["protect", "earthquake"], item="mirrorherb"),
            build(world, "gardevoir", guard),
            build(world, "sylveon", guard),
            build(world, "hatterene", guard),
        ]
    )
    theirs = "]".join(
        [build(world, "whimsicott", guard), build(world, "milotic", guard), build(world, "primarina", guard), build(world, "sinistcha", guard)]
    )
    battle = Battle(sim, FORMAT, seed_from_int(1, "mirror-restore"), ("A", mine), ("B", theirs))
    battle.start()
    battle.choose("p1", "team 1234")
    battle.choose("p2", "team 1234")
    state = battle.state()
    battle.close()
    holder = state["sides"][0]["pokemon"][0]
    assert holder["item"] == "mirrorherb" and holder["itemState"] == {}, holder
    holder["itemState"] = {"ready": True, "mirrorBoosts": [["spe", 2], ["atk", 1]]}
    eng = ninjask.Battle.from_projection(d, json.dumps(state), 7)
    assert restore_diff(state, json.loads(eng.projection())) == []
    eng.set_logging(True)
    eng.choose("p1", "move 1, move 1")
    eng.choose("p2", "move 1, move 1")
    log = [line for line in eng.log("omniscient", 0) if "Mirror Herb" in line]
    assert log[:3] == [
        "|-enditem|p1a: Garchomp|Mirror Herb",
        "|-boost|p1a: Garchomp|spe|2|[from] item: Mirror Herb",
        "|-boost|p1a: Garchomp|atk|1|[from] item: Mirror Herb",
    ], log
    after = json.loads(eng.projection())["sides"][0]["pokemon"][0]
    assert after["item"] is None and after["itemState"] == {} and after["boosts"]["spe"] == 2, after
