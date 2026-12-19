#!/usr/bin/env python3
"""The hand-built scenarios of tests/fixtures/areneon/scenarios.jsonl.gz: small battles that provoke one `|-hint|` line of
the pinned Showdown (or show that a nearby situation prints none), recorded with scenario.cjs together with the calls
Showdown made on its random source. tests/python/test_n1_scenarios.py replays each through the engine and requires
every channel, request hash and draw to equal Showdown's.

    NINJASK_SHOWDOWN=/path/to/pokemon-showdown python3 scripts/areneon/make_scenarios.py

writes tests/fixtures/areneon/scenarios.jsonl.gz (the rows, the format of battles.jsonl.gz) and scenarios-draws.jsonl.gz
(the draw traces). Needs node and a built Showdown checkout at the pin.

A scenario is a pair of four-Pokémon teams (the first two lead) and the choices to play, in order: `rounds(...)` gives
each turn as a (p1 choice, p2 choice) pair. `must_contain` / `must_not_contain` are lines the omniscient log has to
hold or not hold: a scenario that stops provoking its hint fails when it is recorded here, so the fixture cannot
silently stop testing what its name says.
"""
import json
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
OUT = ROOT / "tests" / "fixtures" / "areneon"


def mon(species, moves, ability="Pickup", item="", spe=0, hp=4, nature="Hardy"):
    return {
        "name": species, "species": species, "item": item, "ability": ability, "moves": moves, "nature": nature,
        "gender": "", "evs": {"hp": hp, "atk": 0, "def": 0, "spa": 0, "spd": 0, "spe": spe},
        "ivs": {"hp": 31, "atk": 31, "def": 31, "spa": 31, "spd": 31, "spe": 31}, "level": 50,
    }


def rounds(*pairs, start=None):
    """[(p1 choice, p2 choice), ...] as choices, after Team Preview (`team 1234` each, the first two lead)."""
    out = [{"player": "p1", "choice": "team 1234"}, {"player": "p2", "choice": "team 1234"}]
    for a, b in pairs:
        # None: that player has nothing to choose this round (the other must switch a fainted Pokémon in).
        if a is not None:
            out.append({"player": "p1", "choice": a})
        if b is not None:
            out.append({"player": "p2", "choice": b})
    return out


# Moves with no target to choose, so a filler Pokémon's choices are the same whoever it faces.
FILLER = ["Protect", "Swords Dance", "Recover", "Rest"]
STALL = ("move 3, move 3")
HINT = "|-hint|"


def team(*mons):
    return list(mons)


def fillers(*species):
    return [mon(s, FILLER) for s in species]


scenarios = [
    {
        "id": "fakeout-copycat",
        "purpose": "Copycat copies Fake Out after the Copycat user's first action: Showdown says Fake Out only works on the first turn out",
        "seed": "sodium,01010101010101010101010101010101",
        "teams": {
            "p1": team(mon("Florges", ["Copycat", "Protect", "Moonblast", "Rest"]), mon("Umbreon", FILLER), *fillers("Snorlax", "Clefable")),
            "p2": team(*fillers("Kingambit", "Incineroar"), mon("Rillaboom", ["Fake Out", "Protect", "Swords Dance", "Rest"]),
                       mon("Tinkaton", ["Gigaton Hammer", "Protect", "Swords Dance", "Rest"])),
        },
        "choices": rounds(("move 2, move 1", "switch 3, switch 4"), ("move 1, move 1", "move 1 2, move 2")),
        "must_contain": [HINT + "Fake Out only works on your first turn out."],
    },
    {
        "id": "fakeout-instruct",
        "purpose": "Instruct makes the user use Fake Out a second time; its first use hints nothing",
        "seed": "sodium,02020202020202020202020202020202",
        "teams": {
            "p1": team(mon("Kangaskhan", ["Fake Out", "Protect", "Swords Dance", "Rest"]), mon("Oranguru", ["Instruct", "Protect", "Recover", "Rest"]),
                       *fillers("Snorlax", "Clefable")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Umbreon", "Garchomp")),
        },
        "choices": rounds(("move 1 1, move 1 -1", STALL), ("move 2, move 2", STALL)),
        "must_contain": [HINT + "Fake Out only works on your first turn out."],
    },
    {
        "id": "fakeout-first-turn",
        "purpose": "Fake Out on its first turn out prints no hint (the control of the two scenarios above)",
        "seed": "sodium,12121212121212121212121212121212",
        "teams": {
            "p1": team(mon("Kangaskhan", ["Fake Out", "Protect", "Swords Dance", "Rest"]), mon("Oranguru", FILLER), *fillers("Snorlax", "Clefable")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Umbreon", "Garchomp")),
        },
        "choices": rounds(("move 1 1, move 3", STALL), ("move 2, move 2", STALL)),
        "must_not_contain": [HINT + "Fake Out only works on your first turn out."],
    },
    {
        "id": "fakeout-after-switch-in",
        "purpose": "Fake Out after the user switched out and in again is a first turn out: no hint",
        "seed": "sodium,13131313131313131313131313131313",
        "teams": {
            "p1": team(mon("Kangaskhan", ["Fake Out", "Protect", "Swords Dance", "Rest"]), mon("Oranguru", FILLER), *fillers("Snorlax", "Clefable")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Umbreon", "Garchomp")),
        },
        "choices": rounds(("move 3, move 3", STALL), ("switch 3, move 3", STALL), ("switch 3, move 3", STALL), ("move 1 1, move 3", STALL)),
        "must_not_contain": [HINT + "Fake Out only works on your first turn out."],
    },
    {
        "id": "firstimpression-instruct",
        "purpose": "Instruct makes the user use First Impression a second time",
        "seed": "sodium,03030303030303030303030303030303",
        "teams": {
            "p1": team(mon("Golisopod", ["First Impression", "Protect", "Swords Dance", "Rest"]), mon("Oranguru", ["Instruct", "Protect", "Recover", "Rest"]),
                       *fillers("Snorlax", "Clefable")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Umbreon", "Garchomp")),
        },
        "choices": rounds(("move 1 1, move 1 -1", STALL), ("move 2, move 2", STALL)),
        "must_contain": [HINT + "First Impression only works on your first turn out."],
    },
    {
        "id": "gigatonhammer-instruct",
        "purpose": "Instruct makes the user use Gigaton Hammer twice in a row: Showdown hints that effects can force that",
        "seed": "sodium,04040404040404040404040404040404",
        "teams": {
            "p1": team(mon("Tinkaton", ["Gigaton Hammer", "Protect", "Swords Dance", "Rest"]), mon("Oranguru", ["Instruct", "Protect", "Recover", "Rest"]),
                       *fillers("Snorlax", "Clefable")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Umbreon", "Garchomp")),
        },
        "choices": rounds(("move 1 1, move 1 -1", STALL), ("move 2, move 2", STALL)),
        "must_contain": [HINT + "Some effects can force a Pokemon to use Gigaton Hammer again in a row."],
    },
    {
        "id": "gigatonhammer-once",
        "purpose": "Gigaton Hammer used once prints no hint (the control)",
        "seed": "sodium,14141414141414141414141414141414",
        "teams": {
            "p1": team(mon("Tinkaton", ["Gigaton Hammer", "Protect", "Swords Dance", "Rest"]), mon("Oranguru", FILLER), *fillers("Snorlax", "Clefable")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Umbreon", "Garchomp")),
        },
        "choices": rounds(("move 1 1, move 3", STALL), ("move 2, move 2", STALL)),
        "must_not_contain": [HINT + "Some effects can force a Pokemon to use Gigaton Hammer again in a row."],
    },
    {
        "id": "aurawheel-copycat",
        "purpose": "Copycat copies Aura Wheel, which only a Morpeko can use",
        "seed": "sodium,05050505050505050505050505050505",
        "teams": {
            "p1": team(mon("Clefable", ["Copycat", "Protect", "Moonblast", "Rest"], spe=16), mon("Umbreon", FILLER), *fillers("Snorlax", "Garchomp")),
            "p2": team(mon("Morpeko", ["Aura Wheel", "Protect", "Swords Dance", "Rest"], spe=32), *fillers("Incineroar", "Kingambit", "Dragonite")),
        },
        "choices": rounds(("move 1, move 1", "move 1 2, move 3")),
        "must_contain": [HINT + "Only a Pokemon whose form is Morpeko or Morpeko-Hangry can use this move."],
    },
    {
        "id": "wonderroom-bodypress",
        "purpose": "Body Press under Wonder Room says it uses the other defence",
        "seed": "sodium,06060606060606060606060606060606",
        "teams": {
            "p1": team(mon("Snorlax", ["Body Press", "Protect", "Recover", "Rest"]), mon("Slowbro-Galar", ["Wonder Room", "Protect", "Recover", "Rest"]),
                       *fillers("Clefable", "Garchomp")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 2, move 1", STALL), ("move 1 1, move 3", STALL)),
        "must_contain": [HINT + "Body Press uses Def boosts when Wonder Room is active."],
    },
    {
        "id": "mimicry-transformed-terrain-ends",
        "purpose": "A Ditto transformed into a Mimicry holder changes type back when the terrain ends: the hint that Transform Mimicry does",
        "seed": "sodium,07070707070707070707070707070707",
        "teams": {
            "p1": team(mon("Slowbro-Galar", ["Psychic Terrain", "Protect", "Recover", "Rest"]), mon("Stunfisk-Galar", FILLER, ability="Mimicry"),
                       *fillers("Clefable", "Garchomp")),
            "p2": team(*fillers("Kingambit", "Incineroar"), mon("Ditto", ["Transform", "Protect", "Recover", "Rest"], ability="Imposter"), mon("Garchomp", FILLER)),
        },
        "choices": rounds(("move 1, move 3", STALL), ("move 3, move 3", "switch 3, move 3"), ("move 3, move 3", STALL), ("move 3, move 3", STALL),
                          ("move 3, move 3", STALL), ("move 3, move 3", STALL)),
        "must_contain": [HINT + "Transform Mimicry changes you to your original un-transformed types."],
    },
    {
        "id": "shellsidearm-foe",
        "purpose": "Shell Side Arm hits a foe: Showdown says which category it used (against an immune foe it says nothing)",
        "seed": "sodium,08080808080808080808080808080808",
        "teams": {
            "p1": team(mon("Slowbro-Galar", ["Shell Side Arm", "Protect", "Recover", "Rest"]), mon("Clefable", FILLER), *fillers("Snorlax", "Garchomp")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 1 1, move 3", STALL), ("move 1 2, move 3", STALL)),
        "must_contain": [HINT + "Physical Shell Side Arm"],
    },
    {
        "id": "shellsidearm-substitute",
        "purpose": "Shell Side Arm that hits a Substitute: the category hint comes from onAfterSubDamage",
        "seed": "sodium,17171717171717171717171717171717",
        "teams": {
            "p1": team(mon("Slowbro-Galar", ["Shell Side Arm", "Protect", "Recover", "Rest"]), mon("Clefable", FILLER), *fillers("Snorlax", "Garchomp")),
            "p2": team(mon("Kingambit", FILLER), mon("Incineroar", ["Substitute", "Protect", "Recover", "Rest"]), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 3, move 3", "move 3, move 1"), ("move 1 2, move 3", STALL)),
        "must_contain": [HINT + "Special Shell Side Arm"],
    },
    {
        "id": "shellsidearm-ally",
        "purpose": "Shell Side Arm at an ally prints no category hint",
        "seed": "sodium,18181818181818181818181818181818",
        "teams": {
            "p1": team(mon("Slowbro-Galar", ["Shell Side Arm", "Protect", "Recover", "Rest"]), mon("Clefable", FILLER), *fillers("Snorlax", "Garchomp")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 1 -2, move 3", STALL)),
        "must_not_contain": [HINT + "Special Shell Side Arm", HINT + "Physical Shell Side Arm"],
    },
    {
        "id": "prankster-dark-target",
        "purpose": "A Prankster status move at a Dark-type foe is immune: Showdown says Dark is immune to Prankster moves",
        "seed": "sodium,09090909090909090909090909090909",
        "teams": {
            "p1": team(mon("Sableye", ["Thunder Wave", "Protect", "Recover", "Rest"], ability="Prankster"), mon("Clefable", FILLER), *fillers("Snorlax", "Garchomp")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 1 1, move 3", STALL)),
        "must_contain": [HINT + "Since gen 7, Dark is immune to Prankster moves."],
    },
    {
        "id": "prankster-dark-electric-target",
        "purpose": "The same move at a Dark/Electric foe, which paralysis cannot touch anyway: no hint",
        "seed": "sodium,19191919191919191919191919191919",
        "teams": {
            "p1": team(mon("Sableye", ["Thunder Wave", "Protect", "Recover", "Rest"], ability="Prankster"), mon("Clefable", FILLER), *fillers("Snorlax", "Garchomp")),
            "p2": team(mon("Morpeko", FILLER), *fillers("Incineroar", "Kingambit", "Dragonite")),
        },
        "choices": rounds(("move 1 1, move 3", STALL)),
        "must_not_contain": [HINT + "Since gen 7, Dark is immune to Prankster moves."],
    },
    {
        "id": "turn-overflow-wish-futuresight",
        "purpose": "From the 255th turn on the engine's turn count (an 8-bit counter since Gen 8) overflows: a Future Sight used on turn 255 and a Wish used on turn 256 never resolve, and Showdown says so. The first 254 turns are both sides swapping their two active Pokémon",
        "seed": "sodium,0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a",
        "turn_limit": 400,
        "teams": {
            "p1": team(mon("Slowbro-Galar", ["Future Sight", "Protect", "Recover", "Rest"]), mon("Clefable", ["Wish", "Protect", "Recover", "Rest"]),
                       *fillers("Umbreon", "Snorlax")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Dragonite", "Garchomp")),
        },
        "choices": rounds(*[("switch 3, switch 4", "switch 3, switch 4")] * 254, ("move 1 1, move 3", "move 3, move 3"),
                          ("move 3, move 1", "move 3, move 3")),
        "must_contain": [HINT + "In Gen 8+, Future attacks will never resolve when used on the 255th turn or later.",
                         HINT + "In Gen 8+, Wish will never resolve when used on the 256th turn."],
    },
    {
        "id": "wish-late",
        "purpose": "Wish used on an ordinary turn prints no hint (the control)",
        "seed": "sodium,1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a",
        "teams": {
            "p1": team(mon("Clefable", ["Wish", "Protect", "Recover", "Rest"]), *fillers("Umbreon", "Snorlax", "Garchomp")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Dragonite", "Garchomp")),
        },
        "choices": rounds(("move 1, move 3", STALL), ("move 2, move 3", STALL)),
        "must_not_contain": [HINT + "In Gen 8+, Wish will never resolve when used on the 256th turn."],
    },
    {
        "id": "futuresight-target-fainted",
        "purpose": "Future Sight lands on a slot whose Pokémon fainted: Showdown says the move did not hit",
        "seed": "sodium,0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c0c",
        "teams": {
            "p1": team(mon("Slowbro-Galar", ["Future Sight", "Protect", "Recover", "Rest"]), *fillers("Umbreon", "Snorlax", "Garchomp")),
            "p2": team(mon("Kingambit", ["Explosion", "Protect", "Recover", "Rest"]), *fillers("Incineroar", "Dragonite", "Garchomp")),
        },
        "choices": rounds(("move 1 1, move 3", STALL), ("move 3, move 3", STALL), ("move 2, move 3", "move 1, move 3"), (None, "switch 3, pass")),
        "must_contain": [HINT + "Future Sight did not hit because the target is fainted."],
    },
    {
        "id": "skillswap-ally",
        "purpose": "Skill Swap between allies is not announced: Showdown says so",
        "seed": "sodium,0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d",
        "teams": {
            "p1": team(mon("Clefable", ["Skill Swap", "Protect", "Recover", "Rest"]), mon("Umbreon", FILLER), *fillers("Snorlax", "Garchomp")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Dragonite", "Garchomp")),
        },
        "choices": rounds(("move 1 -2, move 3", STALL)),
        "must_contain": [HINT + "Skill Swap does not announce the abilities of the Pokémon when used between allies."],
    },
    {
        "id": "skillswap-foe",
        "purpose": "Skill Swap with a foe is announced and hints nothing (the control)",
        "seed": "sodium,1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d",
        "teams": {
            "p1": team(mon("Clefable", ["Skill Swap", "Protect", "Recover", "Rest"]), mon("Umbreon", FILLER), *fillers("Snorlax", "Garchomp")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Dragonite", "Garchomp")),
        },
        "choices": rounds(("move 1 1, move 3", STALL)),
        "must_not_contain": [HINT + "Skill Swap does not announce the abilities of the Pokémon when used between allies."],
    },
    {
        "id": "risingvoltage-grounded",
        "purpose": "Rising Voltage with Electric Terrain up at a grounded foe says its power doubled",
        "seed": "sodium,0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e0e",
        "teams": {
            "p1": team(mon("Pikachu", ["Rising Voltage", "Protect", "Recover", "Rest"]), mon("Jolteon", ["Electric Terrain", "Protect", "Recover", "Rest"]),
                       *fillers("Snorlax", "Garchomp")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Dragonite", "Umbreon")),
        },
        "choices": rounds(("move 3, move 1", STALL), ("move 1 1, move 3", STALL)),
        "must_contain": [HINT + "Rising Voltage's BP doubled on grounded target."],
    },
    {
        "id": "risingvoltage-ally",
        "purpose": "Rising Voltage at an ally prints no hint",
        "seed": "sodium,1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e1e",
        "teams": {
            "p1": team(mon("Pikachu", ["Rising Voltage", "Protect", "Recover", "Rest"]), mon("Jolteon", ["Electric Terrain", "Protect", "Recover", "Rest"]),
                       *fillers("Snorlax", "Garchomp")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Dragonite", "Umbreon")),
        },
        "choices": rounds(("move 3, move 1", STALL), ("move 1 -2, move 3", STALL)),
        "must_not_contain": [HINT + "Rising Voltage's BP doubled on grounded target."],
    },
    {
        "id": "keeneye-gravity-wonderroom",
        "purpose": "Not a hint: Gravity and Wonder Room tie in the ModifyMove list of a move, and Keen Eye is in it too, so Showdown's shuffle is shuffle(3, 1, 3) where a list without Keen Eye gives shuffle(2, 0, 2). The scenario's draws pin the framing (the first of two gaps the 3,200-battle run found)",
        "seed": "sodium,20202020202020202020202020202020",
        "teams": {
            "p1": team(mon("Sableye", FILLER, ability="Keen Eye"), mon("Clefable", ["Gravity", "Protect", "Recover", "Rest"]), *fillers("Snorlax", "Garchomp")),
            "p2": team(mon("Kingambit", FILLER), mon("Hatterene", ["Wonder Room", "Protect", "Recover", "Rest"]), *fillers("Incineroar", "Dragonite")),
        },
        "choices": rounds(("move 3, move 1", "move 3, move 1"), ("move 3, move 3", STALL), ("move 3, move 3", STALL)),
        "must_contain": ["|-fieldstart|move: Gravity", "|-fieldstart|move: Wonder Room|[of] p2b: Hatterene"],
    },
    {
        "id": "switchin-already-in-emergency-exit",
        "purpose": "A switch chosen for a Pokemon whose own switch is still queued: Stealth Rock takes Golisopod (Emergency Exit) below half on its way in, Showdown asks for a switch in the middle of the switch phase, and the player names the Pokemon whose switch is still queued for the other slot; the choice is refused (it can only switch in once), where it was accepted and failed with a hint before the pin of Regulation M-D, and the slot stays as it was",
        "seed": "sodium,0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a",
        "teams": {
            "p1": team(mon("Talonflame", FILLER, spe=252), mon("Golisopod", FILLER, ability="Emergency Exit"), mon("Snorlax", FILLER), mon("Clefable", FILLER)),
            "p2": team(mon("Garchomp", ["Stealth Rock", "Protect", "Swords Dance", "Rest"]), mon("Gengar", ["Night Shade", "Protect", "Swords Dance", "Rest"]),
                       *fillers("Kingambit", "Incineroar")),
        },
        # T1: Golisopod takes a Night Shade, Stealth Rock goes up. T2: Golisopod out for Snorlax.
        # T3: a double switch, Golisopod in first, Clefable second; then the forced switch names Clefable.
        "choices": rounds(("move 2, move 2", "move 1, move 1 2"), ("move 2, switch 3", "move 2, move 3"), ("switch 3, switch 4", "move 2, move 3"), ("switch 4", None)),
        "must_contain": ["|-activate|p1a: Golisopod|ability: Emergency Exit"],
        "must_not_contain": [HINT + "A switch failed because the Pok\u00e9mon trying to switch in is already in.",
                             "|switch|p1b: Golisopod|Golisopod, L50, M|66/154", "|switch|p1b: Golisopod|Golisopod, L50, F|66/154"],
    },
    {
        "id": "stockpile-def-capped",
        "purpose": "Stockpile used with Defense and Special Defense already at +6: the layers end with less boost than layers, and Showdown's hint (no generation check) comes with the end of the stockpile",
        "seed": "sodium,0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b",
        "teams": {
            "p1": team(mon("Swalot", ["Acid Armor", "Stockpile", "Swallow", "Protect"]), *fillers("Snorlax", "Clefable", "Umbreon")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Garchomp", "Gengar")),
        },
        "choices": rounds(("move 1, move 2", "move 3, move 3"), ("move 1, move 2", "move 3, move 3"), ("move 1, move 2", "move 3, move 3"),
                          ("move 2, move 2", "move 3, move 3"), ("move 3, move 2", "move 3, move 3")),
        "must_contain": [HINT + "In Gen 7, Stockpile keeps track of how many times it successfully altered each stat individually."],
    },
    {
        "id": "psychicterrain-airborne",
        "purpose": "A priority move at an airborne target under Psychic Terrain gets through: Showdown says the terrain does not protect it",
        "seed": "sodium,0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f0f",
        "teams": {
            "p1": team(mon("Corviknight", FILLER), mon("Slowbro-Galar", ["Psychic Terrain", "Protect", "Recover", "Rest"]), *fillers("Snorlax", "Garchomp")),
            "p2": team(mon("Persian", ["Quick Attack", "Protect", "Recover", "Rest"]), *fillers("Kingambit", "Incineroar", "Dragonite")),
        },
        "choices": rounds(("move 3, move 1", STALL), ("move 3, move 3", "move 1 1, move 3")),
        "must_contain": [HINT + "Psychic Terrain doesn't affect airborne Pokémon."],
    },
    {
        "id": "psychicterrain-grounded",
        "purpose": "The same priority move at a grounded target is blocked by the terrain, with no hint",
        "seed": "sodium,1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f",
        "teams": {
            "p1": team(mon("Snorlax", FILLER), mon("Slowbro-Galar", ["Psychic Terrain", "Protect", "Recover", "Rest"]), *fillers("Corviknight", "Garchomp")),
            "p2": team(mon("Persian", ["Quick Attack", "Protect", "Recover", "Rest"]), *fillers("Kingambit", "Incineroar", "Dragonite")),
        },
        "choices": rounds(("move 3, move 1", STALL), ("move 3, move 3", "move 1 1, move 3")),
        "must_not_contain": [HINT + "Psychic Terrain doesn't affect airborne Pokémon."],
    },
    {
        "id": "trapped-update-mega",
        "purpose": "A Mega Gengar's Shadow Tag traps the last active hidden: its request says maybeTrapped, the refused switch tells the player it is trapped, and the UPDATE request carries `trapped` AFTER `canMegaEvo` (the update sets the key on the request object that already holds canMegaEvo; the first request has them the other way round)",
        "seed": "sodium,21212121212121212121212121212121",
        "teams": {
            "p1": team(mon("Kingambit", FILLER), mon("Venusaur", ["Giga Drain", "Protect", "Swords Dance", "Rest"], ability="Overgrow", item="Venusaurite"), *fillers("Snorlax", "Clefable")),
            "p2": team(mon("Gengar", ["Night Shade", "Protect", "Swords Dance", "Rest"], ability="Cursed Body", item="Gengarite"), mon("Incineroar", FILLER), *fillers("Garchomp", "Umbreon")),
        },
        "choices": rounds(("move 3, move 3", "move 1 1 mega, move 3"), ("move 3, switch 3", STALL), ("move 3, move 3", STALL)),
        "must_contain": ["|-mega|p2a: Gengar|Gengar|Gengarite"],
    },
    {
        "id": "trapped-update-no-mega",
        "purpose": "The same refused switch without a Mega Evolution to offer: the update request has `trapped` last, which is also where the first request puts it; the control of the scenario above",
        "seed": "sodium,22222222222222222222222222222222",
        "teams": {
            "p1": team(mon("Kingambit", FILLER), mon("Venusaur", ["Giga Drain", "Protect", "Swords Dance", "Rest"], ability="Overgrow"), *fillers("Snorlax", "Clefable")),
            "p2": team(mon("Gengar", ["Night Shade", "Protect", "Swords Dance", "Rest"], ability="Cursed Body", item="Gengarite"), mon("Incineroar", FILLER), *fillers("Garchomp", "Umbreon")),
        },
        "choices": rounds(("move 3, move 3", "move 1 1 mega, move 3"), ("move 3, switch 3", STALL), ("move 3, move 3", STALL)),
        "must_contain": ["|-mega|p2a: Gengar|Gengar|Gengarite"],
    },
    {
        "id": "residual-side-condition-order",
        "purpose": "Showdown collects a side's side conditions for the Residual event in the order they were added (Safeguard, then Tailwind on p1), and its selection sort moves later handlers by swaps, so which of two tied Safeguards ends first depends on that collection order; the engine kept Safeguard apart from the other side conditions and collected it last",
        "seed": "sodium,23232323232323232323232323232323",
        "teams": {
            "p1": team(mon("Snorlax", ["Safeguard", "Protect", "Recover", "Rest"]), mon("Corviknight", ["Tailwind", "Protect", "Recover", "Rest"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Incineroar", ["Safeguard", "Protect", "Recover", "Rest"], item="Leftovers"), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 1, move 3", "move 1, move 3"), ("move 3, move 1", STALL), ("move 3, move 3", STALL), ("move 3, move 3", STALL), ("move 3, move 3", STALL)),
        "must_contain": ["|-sideend|p1: p1|Safeguard", "|-sideend|p2: p2|Safeguard", "|-sideend|p1: p1|move: Tailwind"],
    },    {
        "id": "residual-slot-condition-order",
        "purpose": "Showdown collects a slot's conditions in the order they were added (Wish, then Future Sight, on each slot here), and its selection sort moves later handlers by swaps, so where two mirrored Pokémon of equal speed tie depends on the list; the engine always collected Future Sight before Wish",
        "seed": "sodium,24242424242424242424242424242424",
        "teams": {
            "p1": team(mon("Incineroar", ["Wish", "Future Sight", "Protect", "Recover"]), mon("Garchomp", ["Dragon Claw", "Protect", "Recover", "Rest"]), *fillers("Snorlax", "Clefable")),
            "p2": team(mon("Incineroar", ["Wish", "Future Sight", "Protect", "Recover"]), mon("Garchomp", ["Dragon Claw", "Protect", "Recover", "Rest"]), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 1, move 1 1", "move 1, move 1 1"), ("move 2 1, move 2", "move 2 1, move 2"), ("move 3, move 3", "move 3, move 3")),
        "must_contain": ["|-start|p1a: Incineroar|move: Future Sight", "|-start|p2a: Incineroar|move: Future Sight"],
    },    {
        "id": "fling-mental-herb-ko-disable",
        "purpose": "Showdown's removeVolatile does nothing to a Pokemon with no hit points, so a Mental Herb thrown at a target the Fling knocks out leaves its Disable (no -end line); the engine cured it and printed -end",
        "seed": "sodium,31313131313131313131313131313131",
        "teams": {
            "p1": team(mon("Machamp", ["Fling", "Close Combat", "Recover", "Rest"], item="Mental Herb"), mon("Snorlax", ["Disable", "Taunt", "Encore", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Pikachu", ["Endure", "Thunderbolt", "Recover", "Rest"]), mon("Incineroar", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 2 1, move 1 1", "move 1, move 3"), ("move 1 1, move 4", "move 2 1, move 3")),
        "must_contain": ["|-enditem|p1a: Machamp|Mental Herb|[from] move: Fling", "|faint|p2a: Pikachu"],
    },
    {
        "id": "fling-mental-herb-ko-taunt",
        "purpose": "The same with Taunt",
        "seed": "sodium,32323232323232323232323232323232",
        "teams": {
            "p1": team(mon("Machamp", ["Fling", "Close Combat", "Recover", "Rest"], item="Mental Herb"), mon("Snorlax", ["Disable", "Taunt", "Encore", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Pikachu", ["Endure", "Thunderbolt", "Recover", "Rest"]), mon("Incineroar", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 2 1, move 2 1", "move 1, move 3"), ("move 1 1, move 4", "move 2 1, move 3")),
        "must_contain": ["|-enditem|p1a: Machamp|Mental Herb|[from] move: Fling", "|faint|p2a: Pikachu"],
    },
    {
        "id": "fling-mental-herb-ko-encore",
        "purpose": "The same with Encore",
        "seed": "sodium,33333333333333333333333333333333",
        "teams": {
            "p1": team(mon("Machamp", ["Fling", "Close Combat", "Recover", "Rest"], item="Mental Herb"), mon("Snorlax", ["Disable", "Taunt", "Encore", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Pikachu", ["Endure", "Thunderbolt", "Recover", "Rest"]), mon("Incineroar", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 2 1, move 3 1", "move 1, move 3"), ("move 1 1, move 4", "move 1, move 3")),
        "must_contain": ["|-enditem|p1a: Machamp|Mental Herb|[from] move: Fling", "|faint|p2a: Pikachu"],
    },
    {
        "id": "fling-white-herb-ko-lowered",
        "purpose": "A White Herb thrown at a knocked-out target whose stat was lowered",
        "seed": "sodium,34343434343434343434343434343434",
        "teams": {
            "p1": team(mon("Machamp", ["Fling", "Cross Chop", "Recover", "Rest"], item="White Herb"), mon("Snorlax", ["Screech", "Taunt", "Encore", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Pikachu", ["Endure", "Thunderbolt", "Recover", "Rest"]), mon("Incineroar", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 2 1, move 1 1", "move 1, move 3"), ("move 1 1, move 4", "move 2 1, move 3")),
        "must_contain": ["|-enditem|p1a: Machamp|White Herb|[from] move: Fling", "|faint|p2a: Pikachu"],
    },
    {
        "id": "fling-sitrus-ko",
        "purpose": "A Sitrus Berry thrown at a knocked-out target",
        "seed": "sodium,35353535353535353535353535353535",
        "teams": {
            "p1": team(mon("Machamp", ["Fling", "Close Combat", "Recover", "Rest"], item="Sitrus Berry"), mon("Snorlax", ["Disable", "Taunt", "Encore", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Pikachu", ["Endure", "Thunderbolt", "Recover", "Rest"]), mon("Incineroar", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 2 1, move 4", "move 1, move 3"), ("move 1 1, move 4", "move 2 1, move 3")),
        "must_contain": ["|-enditem|p1a: Machamp|Sitrus Berry|[from] move: Fling", "|faint|p2a: Pikachu"],
    },
    {
        "id": "fling-poison-barb-ko",
        "purpose": "A Poison Barb thrown at a knocked-out target (a status secondary)",
        "seed": "sodium,36363636363636363636363636363636",
        "teams": {
            "p1": team(mon("Machamp", ["Fling", "Close Combat", "Recover", "Rest"], item="Poison Barb"), mon("Snorlax", ["Disable", "Taunt", "Encore", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Pikachu", ["Endure", "Thunderbolt", "Recover", "Rest"]), mon("Incineroar", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 2 1, move 4", "move 1, move 3"), ("move 1 1, move 4", "move 2 1, move 3")),
        "must_contain": ["|-enditem|p1a: Machamp|Poison Barb|[from] move: Fling", "|faint|p2a: Pikachu"],
    },
    {
        "id": "fling-kings-rock-ko",
        "purpose": "A King's Rock thrown at a knocked-out target (a volatile secondary)",
        "seed": "sodium,37373737373737373737373737373737",
        "teams": {
            "p1": team(mon("Machamp", ["Fling", "Close Combat", "Recover", "Rest"], item="King's Rock"), mon("Snorlax", ["Disable", "Taunt", "Encore", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Pikachu", ["Endure", "Thunderbolt", "Recover", "Rest"]), mon("Incineroar", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 2 1, move 4", "move 1, move 3"), ("move 1 1, move 4", "move 2 1, move 3")),
        "must_contain": ["|-enditem|p1a: Machamp|King\'s Rock|[from] move: Fling", "|faint|p2a: Pikachu"],
    },
    {
        "id": "knockoff-ko-target",
        "purpose": "Knock Off takes the item of a target the same hit knocks out (takeItem asks only whether the Pokemon is on the field, not for its hit points): the item line before the faint",
        "seed": "sodium,38383838383838383838383838383838",
        "teams": {
            "p1": team(mon("Machamp", ["Knock Off", "Close Combat", "Recover", "Rest"]), mon("Snorlax", ["Disable", "Taunt", "Encore", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Pikachu", ["Endure", "Thunderbolt", "Recover", "Rest"], item="Light Ball"), mon("Incineroar", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 2 1, move 4", "move 1, move 3"), ("move 1 1, move 4", "move 2 1, move 3")),
        "must_contain": ["|-enditem|p2a: Pikachu|Light Ball|[from] move: Knock Off|[of] p1a: Machamp", "|faint|p2a: Pikachu"],
    },
    {
        "id": "fling-mental-herb-ko-attract",
        "purpose": "The Mental Herb thrown at a target the Fling knocks out while it is infatuated: removeVolatile does nothing, but the effect adds its own Attract line",
        "seed": "sodium,39393939393939393939393939393939",
        "teams": {
            "p1": team(mon("Machamp", ["Fling", "Close Combat", "Recover", "Rest"], item="Mental Herb") | {"gender": "M"}, mon("Snorlax", ["Attract", "Taunt", "Encore", "Protect"]) | {"gender": "M"}, *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Pikachu", ["Endure", "Thunderbolt", "Recover", "Rest"]) | {"gender": "F"}, mon("Incineroar", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 2 1, move 1 1", "move 1, move 3"), ("move 1 1, move 4", "move 2 1, move 3")),
        "must_contain": ["|-enditem|p1a: Machamp|Mental Herb|[from] move: Fling", "|faint|p2a: Pikachu", "|-end|p2a: Pikachu|move: Attract|[from] item: Mental Herb"],
    },
    {
        "id": "fling-lum-ko-confused",
        "purpose": "A Lum Berry thrown at a confused target the Fling knocks out: Lum's onEat removes the confusion through removeVolatile, which does nothing at 0 HP, so no -end line",
        "seed": "sodium,41414141414141414141414141414141",
        "teams": {
            "p1": team(mon("Machamp", ["Fling", "Close Combat", "Recover", "Rest"], item="Lum Berry"), mon("Snorlax", ["Confuse Ray", "Taunt", "Encore", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Pikachu", ["Endure", "Thunderbolt", "Recover", "Rest"]), mon("Incineroar", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 2 1, move 1 1", "move 1, move 3"), ("move 1 1, move 4", "move 2 1, move 3")),
        "must_contain": ["|-enditem|p1a: Machamp|Lum Berry|[from] move: Fling", "|faint|p2a: Pikachu"],
    },
    {
        "id": "fling-persim-ko-confused",
        "purpose": "The same with a Persim Berry",
        "seed": "sodium,42424242424242424242424242424242",
        "teams": {
            "p1": team(mon("Machamp", ["Fling", "Close Combat", "Recover", "Rest"], item="Persim Berry"), mon("Snorlax", ["Confuse Ray", "Taunt", "Encore", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Pikachu", ["Endure", "Thunderbolt", "Recover", "Rest"]), mon("Incineroar", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 2 1, move 1 1", "move 1, move 3"), ("move 1 1, move 4", "move 2 1, move 3")),
        "must_contain": ["|-enditem|p1a: Machamp|Persim Berry|[from] move: Fling", "|faint|p2a: Pikachu"],
    },
    {
        "id": "fling-leppa-ko",
        "purpose": "A Leppa Berry thrown at a knocked-out target",
        "seed": "sodium,43434343434343434343434343434343",
        "teams": {
            "p1": team(mon("Machamp", ["Fling", "Close Combat", "Recover", "Rest"], item="Leppa Berry"), mon("Snorlax", ["Confuse Ray", "Taunt", "Encore", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Pikachu", ["Endure", "Thunderbolt", "Recover", "Rest"]), mon("Incineroar", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 2 1, move 4", "move 1, move 3"), ("move 1 1, move 4", "move 2 1, move 3")),
        "must_contain": ["|-enditem|p1a: Machamp|Leppa Berry|[from] move: Fling", "|faint|p2a: Pikachu"],
    },
    {
        "id": "flashfire-ko-end",
        "purpose": "A Pokemon holding the Flash Fire boost is knocked out: Flash Fire's onEnd removes the volatile through removeVolatile, which does nothing at 0 HP, so the faint prints no -end line",
        "seed": "sodium,45454545454545454545454545454545",
        "teams": {
            "p1": team(mon("Incineroar", ["Flamethrower", "Protect", "Recover", "Rest"]), mon("Machamp", ["Close Combat", "Knock Off", "Recover", "Rest"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Arcanine", ["Endure", "Flare Blitz", "Recover", "Rest"], ability="Flash Fire"), mon("Umbreon", FILLER), *fillers("Dragonite", "Snorlax")),
        },
        "choices": rounds(("move 1 1, move 1 1", "move 1, move 3"), ("move 2, move 1 1", "move 2 1, move 3")),
        "must_contain": ["|faint|p2a: Arcanine"],
    },
    {
        "id": "tav-flatter-owntempo-safeguard-trickroom",
        "purpose": "Flatter into Own Tempo under Safeguard in Trick Room: the handlers sort by speed (the ability's is negative, Safeguard's none), so Safeguard blocks first and its Move line prints, then Own Tempo's onHit immune line",
        "seed": "sodium,51515151515151515151515151515151",
        "teams": {
            "p1": team(mon("Slowbro", ["Safeguard", "Protect", "Recover", "Rest"], ability="Own Tempo"), mon("Incineroar", ["Trick Room", "Misty Terrain", "Electric Terrain", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Sableye", ["Protect", "Flatter", "Yawn", "Thunder Wave"]), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 1, move 1", "move 1, move 3"), ("move 3, move 4", "move 2 1, move 3")),
        "must_contain": ["|move|p2a: Sableye|Flatter|p1a: Slowbro", "|-activate|p1a: Slowbro|move: Safeguard", "|-immune|p1a: Slowbro|confusion|[from] ability: Own Tempo"],
    },
    {
        "id": "tav-swagger-owntempo-safeguard-trickroom",
        "purpose": "The same with Swagger",
        "seed": "sodium,52525252525252525252525252525252",
        "teams": {
            "p1": team(mon("Slowbro", ["Safeguard", "Protect", "Recover", "Rest"], ability="Own Tempo"), mon("Incineroar", ["Trick Room", "Misty Terrain", "Electric Terrain", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Sableye", ["Protect", "Swagger", "Yawn", "Thunder Wave"]), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 1, move 1", "move 1, move 3"), ("move 3, move 4", "move 2 1, move 3")),
        "must_contain": ["|move|p2a: Sableye|Swagger|p1a: Slowbro", "|-activate|p1a: Slowbro|move: Safeguard", "|-immune|p1a: Slowbro|confusion|[from] ability: Own Tempo"],
    },
    {
        "id": "tav-flatter-owntempo-safeguard-normal",
        "purpose": "The same without Trick Room: the ability (positive speed) goes first and no Safeguard line prints (control)",
        "seed": "sodium,53535353535353535353535353535353",
        "teams": {
            "p1": team(mon("Slowbro", ["Safeguard", "Protect", "Recover", "Rest"], ability="Own Tempo"), mon("Incineroar", ["Trick Room", "Misty Terrain", "Electric Terrain", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Sableye", ["Protect", "Flatter", "Yawn", "Thunder Wave"]), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 1, move 4", "move 1, move 3"), ("move 3, move 4", "move 2 1, move 3")),
        "must_contain": ["|move|p2a: Sableye|Flatter|p1a: Slowbro", "|-immune|p1a: Slowbro|confusion|[from] ability: Own Tempo"],
        "must_not_contain": ["|-activate|p1a: Slowbro|move: Safeguard"],
    },
    {
        "id": "tav-flatter-owntempo-misty-trickroom",
        "purpose": "Flatter into Own Tempo under Misty Terrain in Trick Room: the terrain blocks first (and prints), then Own Tempo's immune line",
        "seed": "sodium,54545454545454545454545454545454",
        "teams": {
            "p1": team(mon("Slowbro", ["Safeguard", "Protect", "Recover", "Rest"], ability="Own Tempo"), mon("Incineroar", ["Trick Room", "Misty Terrain", "Electric Terrain", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Sableye", ["Protect", "Flatter", "Yawn", "Thunder Wave"]), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 3, move 1", "move 1, move 3"), ("move 3, move 2", "move 1, move 3"), ("move 3, move 4", "move 2 1, move 3")),
        "must_contain": ["|move|p2a: Sableye|Flatter|p1a: Slowbro", "|-activate|p1a: Slowbro|move: Misty Terrain", "|-immune|p1a: Slowbro|confusion|[from] ability: Own Tempo"],
    },
    {
        "id": "tav-yawn-insomnia-safeguard-trickroom",
        "purpose": "Yawn into Insomnia under Safeguard in Trick Room",
        "seed": "sodium,55555555555555555555555555555555",
        "teams": {
            "p1": team(mon("Slowbro", ["Safeguard", "Protect", "Recover", "Rest"], ability="Insomnia"), mon("Incineroar", ["Trick Room", "Misty Terrain", "Electric Terrain", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Sableye", ["Protect", "Flatter", "Yawn", "Thunder Wave"]), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 1, move 1", "move 1, move 3"), ("move 3, move 4", "move 3 1, move 3")),
        "must_contain": ["|move|p2a: Sableye|Yawn|p1a: Slowbro", "|-activate|p1a: Slowbro|move: Safeguard"],
        "must_not_contain": ["|-immune|p1a: Slowbro|[from] ability: Insomnia"],
    },
    {
        "id": "tav-yawn-vitalspirit-electric-trickroom",
        "purpose": "Yawn into Vital Spirit under Electric Terrain in Trick Room",
        "seed": "sodium,56565656565656565656565656565656",
        "teams": {
            "p1": team(mon("Slowbro", ["Safeguard", "Protect", "Recover", "Rest"], ability="Vital Spirit"), mon("Incineroar", ["Trick Room", "Misty Terrain", "Electric Terrain", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Sableye", ["Protect", "Flatter", "Yawn", "Thunder Wave"]), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 3, move 1", "move 1, move 3"), ("move 3, move 3", "move 1, move 3"), ("move 3, move 4", "move 3 1, move 3")),
        "must_contain": ["|move|p2a: Sableye|Yawn|p1a: Slowbro", "|-activate|p1a: Slowbro|move: Electric Terrain"],
        "must_not_contain": ["|-immune|p1a: Slowbro|[from] ability: Vital Spirit"],
    },
    {
        "id": "tav-thunderwave-limber-safeguard-trickroom",
        "purpose": "Thunder Wave into Limber under Safeguard in Trick Room (the SetStatus order)",
        "seed": "sodium,57575757575757575757575757575757",
        "teams": {
            "p1": team(mon("Slowbro", ["Safeguard", "Protect", "Recover", "Rest"], ability="Limber"), mon("Incineroar", ["Trick Room", "Misty Terrain", "Electric Terrain", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Sableye", ["Protect", "Flatter", "Yawn", "Thunder Wave"]), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 1, move 1", "move 1, move 3"), ("move 3, move 4", "move 4 1, move 3")),
        "must_contain": ["|move|p2a: Sableye|Thunder Wave|p1a: Slowbro", "|-activate|p1a: Slowbro|move: Safeguard"],
        "must_not_contain": ["|-immune|p1a: Slowbro|[from] ability: Limber"],
    },
    {
        "id": "tav-thunderwave-limber-misty-trickroom",
        "purpose": "Thunder Wave into Limber under Misty Terrain in Trick Room",
        "seed": "sodium,58585858585858585858585858585858",
        "teams": {
            "p1": team(mon("Slowbro", ["Safeguard", "Protect", "Recover", "Rest"], ability="Limber"), mon("Incineroar", ["Trick Room", "Misty Terrain", "Electric Terrain", "Protect"]), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Sableye", ["Protect", "Flatter", "Yawn", "Thunder Wave"]), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 3, move 1", "move 1, move 3"), ("move 3, move 2", "move 1, move 3"), ("move 3, move 4", "move 4 1, move 3")),
        "must_contain": ["|move|p2a: Sableye|Thunder Wave|p1a: Slowbro", "|-activate|p1a: Slowbro|move: Misty Terrain"],
        "must_not_contain": ["|-immune|p1a: Slowbro|[from] ability: Limber"],
    },
    {
        "id": "tav-yawn-tied-abilities-trickroom",
        "purpose": "Two TryAddVolatile abilities of equal Speed (Insomnia on the target, Sweet Veil on its ally) tie, and the engine's shuffle of the tie follows the order the handlers were collected in: Showdown collects the side's Safeguard before the terrain; with both present (an Infiltrator source skips Safeguard, the target is airborne so the terrain does not act) in Trick Room, the swaps of the sort leave the tied pair in another order than the engine's list gave",
        "seed": "sodium,6c6c6c6c6c6c6c6c6c6c6c6c6c6c6c6c",
        "teams": {
            "p1": team(mon("Pidgeot", ["Safeguard", "Protect", "Recover", "Rest"], ability="Insomnia"), mon("Dedenne", ["Trick Room", "Electric Terrain", "Recover", "Protect"], ability="Sweet Veil"), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Sableye", ["Protect", "Flatter", "Yawn", "Thunder Wave"], ability="Infiltrator"), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 1, move 1", "move 1, move 3"), ("move 3, move 2", "move 1, move 3"), ("move 3, move 3", "move 3 1, move 3")),
        "must_contain": ["|move|p2a: Sableye|Yawn|p1a: Pidgeot", "|-block|p1a: Pidgeot|ability: Sweet Veil|[of] p1b: Dedenne"],
    },
    {
        "id": "tav-focuspunch-flinch-blocked",
        "purpose": "A Focus Punch user keeps its volatile through a Fake Out: the volatile's onTryAddVolatile refuses the flinch, and the damage makes it lose focus instead",
        "seed": "sodium,62626262626262626262626262626262",
        "teams": {
            "p1": team(mon("Machamp", ["Focus Punch", "Protect", "Recover", "Rest"]), mon("Snorlax", FILLER), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Incineroar", ["Fake Out", "Protect", "Recover", "Rest"]), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 1 1, move 3", "move 1 1, move 3")),
        "must_contain": ["|move|p2a: Incineroar|Fake Out|p1a: Machamp", "|cant|p1a: Machamp|Focus Punch|Focus Punch"],
    },
    {
        "id": "expertbelt-symbiosis-chople",
        "purpose": "Brick Break at a faster ally holding a Chople Berry (so the berry's handler runs before the user's Expert Belt): the berry is eaten during the damage event and Symbiosis passes the user's Expert Belt to the ally mid-event; Showdown collected the Expert Belt handler up front (it rechecks only ignoringItem), so its x4915/4096 still applies to this hit",
        "seed": "sodium,71717171717171717171717171717171",
        "teams": {
            "p1": team(mon("Crabominable", FILLER, item="Chople Berry", spe=252), mon("Oranguru", ["Brick Break", "Protect", "Recover", "Rest"], ability="Symbiosis", item="Expert Belt"), *fillers("Snorlax", "Clefable")),
            "p2": team(*fillers("Kingambit", "Incineroar", "Umbreon", "Garchomp")),
        },
        "choices": rounds(("move 3, move 1 -1", STALL)),
        "must_contain": ["|move|p1b: Oranguru|Brick Break|p1a: Crabominable", "|-enditem|p1a: Crabominable|Chople Berry|[eat]"],
    },
    {
        "id": "noguard-selfdestruct-dig",
        "purpose": "Self-Destruct by a No Guard user at a target in the semi-invulnerable turn of Dig: the user faints before the hit, so its onAnyInvulnerability handler is no longer collected (only living Pokemon's are) and the move misses",
        "seed": "sodium,72727272727272727272727272727272",
        "teams": {
            "p1": team(mon("Golurk", ["Self-Destruct", "Protect", "Recover", "Rest"], ability="No Guard", spe=252), mon("Clefable", FILLER), *fillers("Snorlax", "Umbreon")),
            "p2": team(mon("Snorlax", ["Dig", "Protect", "Recover", "Rest"]), mon("Kingambit", FILLER), *fillers("Incineroar", "Garchomp")),
        },
        "choices": rounds(("move 3, move 3", "move 1 1, move 3"), ("move 1, move 3", "move 1, move 3"), ("switch 3, pass", None)),
        "must_contain": ["|move|p1a: Golurk|Self-Destruct|p2b: Kingambit|[spread] p1b,p2b", "|-miss|p1a: Golurk|p2a: Snorlax", "|faint|p1a: Golurk"],
    },
    {
        "id": "accuracy-order-wide-lens-bright-powder",
        "purpose": "Poison Powder (75) from a Compound Eyes Wide Lens holder at a Bright Powder holder that is slower: ModifyAccuracy handlers sort by priority, then Speed, so Compound Eyes (-1), Wide Lens (-2, faster) then Bright Powder (-2): the chain rounds to 5271 and the roll is randomChance(97, 100)",
        "seed": "sodium,73737373737373737373737373737373",
        "teams": {
            "p1": team(mon("Vivillon", ["Poison Powder", "Protect", "Recover", "Rest"], ability="Compound Eyes", item="Wide Lens"), mon("Clefable", FILLER), *fillers("Snorlax", "Umbreon")),
            "p2": team(mon("Skarmory", FILLER, item="Bright Powder"), mon("Kingambit", FILLER), *fillers("Incineroar", "Garchomp")),
        },
        "choices": rounds(("move 1 1, move 3", STALL)),
        "must_contain": ["|move|p1a: Vivillon|Poison Powder|p2a: Skarmory", "|-immune|p2a: Skarmory"],
    },
    {
        "id": "accuracy-order-bright-powder-first",
        "purpose": "The same with the Bright Powder holder faster: Bright Powder then Wide Lens (the control, the order the fixed chain had): the roll is randomChance(96, 100)",
        "seed": "sodium,74747474747474747474747474747474",
        "teams": {
            "p1": team(mon("Vivillon", ["Poison Powder", "Protect", "Recover", "Rest"], ability="Compound Eyes", item="Wide Lens"), mon("Clefable", FILLER), *fillers("Snorlax", "Umbreon")),
            "p2": team(mon("Skarmory", FILLER, item="Bright Powder", spe=252), mon("Kingambit", FILLER), *fillers("Incineroar", "Garchomp")),
        },
        "choices": rounds(("move 1 1, move 3", STALL)),
        "must_contain": ["|move|p1a: Vivillon|Poison Powder|p2a: Skarmory", "|-immune|p2a: Skarmory"],
    },
    {
        "id": "accuracy-tie-wide-lens-first",
        "purpose": "Poison Powder from a Compound Eyes Wide Lens Vivillon at an equal-Speed Vivillon with Bright Powder: Wide Lens and Bright Powder tie (priority -2, Speed, subOrder), the sort's shuffle of the tie decides which applies first and the chain applies them in the drawn order: Wide Lens first, randomChance(97, 100)",
        "seed": "sodium,a6a6a6a6a6a6a6a6a6a6a6a6a6a6a6a6",
        "teams": {
            "p1": team(mon("Vivillon", ["Poison Powder", "Protect", "Recover", "Rest"], ability="Compound Eyes", item="Wide Lens"), mon("Clefable", FILLER), *fillers("Snorlax", "Umbreon")),
            "p2": team(mon("Vivillon", FILLER, item="Bright Powder"), mon("Kingambit", FILLER), *fillers("Incineroar", "Garchomp")),
        },
        "choices": rounds(("move 1 1, move 3", STALL)),
        "must_contain": ["|move|p1a: Vivillon|Poison Powder|p2a: Vivillon"],
    },
    {
        "id": "accuracy-tie-bright-powder-first",
        "purpose": "Poison Powder from a Compound Eyes Wide Lens Vivillon at an equal-Speed Vivillon with Bright Powder: Wide Lens and Bright Powder tie (priority -2, Speed, subOrder), the sort's shuffle of the tie decides which applies first and the chain applies them in the drawn order: Bright Powder first, randomChance(96, 100)",
        "seed": "sodium,a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0",
        "teams": {
            "p1": team(mon("Vivillon", ["Poison Powder", "Protect", "Recover", "Rest"], ability="Compound Eyes", item="Wide Lens"), mon("Clefable", FILLER), *fillers("Snorlax", "Umbreon")),
            "p2": team(mon("Vivillon", FILLER, item="Bright Powder"), mon("Kingambit", FILLER), *fillers("Incineroar", "Garchomp")),
        },
        "choices": rounds(("move 1 1, move 3", STALL)),
        "must_contain": ["|move|p1a: Vivillon|Poison Powder|p2a: Vivillon"],
    },
    {
        "id": "round-moldbreaker-source",
        "purpose": "The first Round user has Mold Breaker: its Round moves the partner's queued Round up with prioritizeAction(action, move), and useMove copies the source move's ignoreAbility, so the partner's Round (Refrigerate: Ice) ignores the target's Thick Fat",
        "seed": "sodium,81818181818181818181818181818181",
        "teams": {
            "p1": team(mon("Excadrill", ["Round", "Protect", "Recover", "Rest"], ability="Mold Breaker"), mon("Aurorus", ["Round", "Protect", "Recover", "Rest"], ability="Refrigerate"), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Snorlax", FILLER, ability="Thick Fat"), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 1 1, move 1 1", STALL)),
        "must_contain": ["|move|p1a: Excadrill|Round|p2a: Snorlax", "|move|p1b: Aurorus|Round|p2a: Snorlax|[from] move: Round", "|-damage|p2a: Snorlax|139/239"],
    },
    {
        "id": "round-no-breaker-source",
        "purpose": "The control: the first Round user has no ability that ignores abilities, so the partner's Ice Round meets Thick Fat",
        "seed": "sodium,82828282828282828282828282828282",
        "teams": {
            "p1": team(mon("Excadrill", ["Round", "Protect", "Recover", "Rest"], ability="Pickup"), mon("Aurorus", ["Round", "Protect", "Recover", "Rest"], ability="Refrigerate"), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Snorlax", FILLER, ability="Thick Fat"), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 1 1, move 1 1", STALL)),
        "must_contain": ["|move|p1a: Excadrill|Round|p2a: Snorlax", "|move|p1b: Aurorus|Round|p2a: Snorlax|[from] move: Round", "|-damage|p2a: Snorlax|186/239"],
    },
    {
        "id": "hungerswitch-opportunist-tie",
        "purpose": "Hunger Switch has onResidualOrder 29 and no onResidualSubOrder (the default 7 for an ability), like Opportunist: at equal Speed, with Blaziken's Speed Boost in the same Residual list, the two tie and the end of turn draws a shuffle",
        "seed": "sodium,83838383838383838383838383838383",
        "teams": {
            "p1": team(mon("Morpeko", FILLER, ability="Hunger Switch", spe=8), mon("Blaziken", FILLER, ability="Speed Boost"), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Espathra", FILLER, ability="Opportunist"), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 3, move 3", STALL)),
        "must_contain": ["|-formechange|p1a: Morpeko|Morpeko-Hangry|"],
    },
    {
        "id": "hungerswitch-opportunist-speed-differs",
        "purpose": "The control: the same Pokemon with Espathra slower, so Hunger Switch and Opportunist do not tie and the end of turn draws no shuffle for them",
        "seed": "sodium,84848484848484848484848484848484",
        "teams": {
            "p1": team(mon("Morpeko", FILLER, ability="Hunger Switch"), mon("Blaziken", FILLER, ability="Speed Boost"), *fillers("Garchomp", "Clefable")),
            "p2": team(mon("Espathra", FILLER, ability="Opportunist"), mon("Kingambit", FILLER), *fillers("Umbreon", "Dragonite")),
        },
        "choices": rounds(("move 3, move 3", STALL)),
        "must_contain": ["|-formechange|p1a: Morpeko|Morpeko-Hangry|"],
    },
    {
        "id": "triple-axel-sub-miss-red-card",
        "purpose": "Triple Axel hits Appletun's Substitute and a later hit misses: the hit that missed breaks before spreadMoveHit, so targetsCopy (a fresh list of every target) still holds the Substitute's holder and AfterMoveSecondary runs for it: Red Card fires",
        "seed": "sodium,00000000000000001818181818181830",
        "teams": {
            "p1": team(*fillers("Snorlax", "Clefable", "Kingambit", "Incineroar")),
            "p2": team(mon("Froslass", ["Triple Axel", "Protect", "Swords Dance", "Rest"], ability="Snow Cloak"),
                       mon("Appletun", ["Substitute", "Protect", "Swords Dance", "Rest"], item="Red Card"), *fillers("Kingambit", "Incineroar")),
        },
        "choices": rounds(("move 3, move 3", "move 2, move 1"), ("move 3, move 3", "move 1 -2, move 3")),
        "must_contain": ["|-hitcount|p2b: Appletun|1", "|-enditem|p2b: Appletun|Red Card|[of] p2a: Froslass"],
    },
    {
        "id": "triple-axel-sub-hits-red-card",
        "purpose": "The control: the same teams and choices with a seed where the second hit lands, so the Substitute is hit twice and Red Card fires",
        "seed": "sodium,00000000000000000303030303030306",
        "teams": {
            "p1": team(*fillers("Snorlax", "Clefable", "Kingambit", "Incineroar")),
            "p2": team(mon("Froslass", ["Triple Axel", "Protect", "Swords Dance", "Rest"], ability="Snow Cloak"),
                       mon("Appletun", ["Substitute", "Protect", "Swords Dance", "Rest"], item="Red Card"), *fillers("Kingambit", "Incineroar")),
        },
        "choices": rounds(("move 3, move 3", "move 2, move 1"), ("move 3, move 3", "move 1 -2, move 3")),
        "must_contain": ["|-hitcount|p2b: Appletun|2", "|-enditem|p2b: Appletun|Red Card|[of] p2a: Froslass"],
    },
    {
        "id": "rattled-intimidate-at-minus-6",
        "purpose": "Intimidate's Attack drop is capped to 0 at -6: Rattled's onAfterBoost tests boost.atk (the capped table), so it does not trigger",
        "seed": "sodium,0a0b0c0d0e0f10111213141516171819",
        "teams": {
            "p1": team(mon("Alcremie", ["Charm", "Protect", "Recover", "Rest"]), mon("Clefable", ["Charm", "Protect", "Recover", "Rest"]),
                       mon("Scrafty", FILLER, ability="Intimidate"), *fillers("Snorlax")),
            "p2": team(mon("Persian-Alola", ["Sleep Talk", "Protect", "Rest", "Swords Dance"], ability="Rattled"), *fillers("Kingambit", "Incineroar", "Snorlax")),
        },
        "choices": rounds(("move 1 1, move 1 1", "move 1, move 1"), ("move 1 1, move 1 1", "move 1, move 1"), ("move 2, switch 3", "move 1, move 1")),
        "must_contain": ["|-unboost|p2a: Persian|atk|0", "|-ability|p1b: Scrafty|Intimidate|boost"],
        "must_not_contain": ["|-ability|p2a: Persian|Rattled|boost"],
    },
    {
        "id": "rattled-intimidate-at-minus-4",
        "purpose": "The control: the same Pokemon at -4, so Intimidate's drop is capped to -1 (not 0) and Rattled raises Speed",
        "seed": "sodium,0a0b0c0d0e0f10111213141516171819",
        "teams": {
            "p1": team(mon("Alcremie", ["Charm", "Protect", "Recover", "Rest"]), mon("Clefable", ["Charm", "Protect", "Recover", "Rest"]),
                       mon("Scrafty", FILLER, ability="Intimidate"), *fillers("Snorlax")),
            "p2": team(mon("Persian-Alola", ["Sleep Talk", "Protect", "Rest", "Swords Dance"], ability="Rattled"), *fillers("Kingambit", "Incineroar", "Snorlax")),
        },
        "choices": rounds(("move 1 1, move 1 1", "move 1, move 1"), ("move 2, switch 3", "move 1, move 1")),
        "must_contain": ["|-unboost|p2a: Persian|atk|1", "|-ability|p2a: Persian|Rattled|boost", "|-boost|p2a: Persian|spe|1"],
    },
    {
        "id": "rapidspin-user-faints-to-helmet",
        "purpose": "Rapid Spin's user faints to the target's Rocky Helmet after several spins: the champions mod runs onAfterHit even if the source fainted, so the Stealth Rock set again that turn is still cleared after the faint damage",
        "seed": "sodium,15151515151515151515151515151515",
        "teams": {
            "p1": team(mon("Starmie", ["Rapid Spin", "Protect", "Swords Dance", "Rest"], hp=0, spe=252), mon("Umbreon", FILLER), *fillers("Snorlax", "Clefable")),
            "p2": team(mon("Avalugg-Hisui", ["Stealth Rock", "Protect", "Swords Dance", "Rest"]),
                       mon("Barbaracle", FILLER, item="Rocky Helmet", hp=252), *fillers("Garchomp", "Kingambit")),
        },
        "choices": rounds(*[("move 1 2, move 1", "move 1, move 2")] * 7),
        "must_contain": ['|-damage|p1a: Starmie|0 fnt|[from] item: Rocky Helmet|[of] p2b: Barbaracle', '|-sideend|p1: p1|Stealth Rock|[from] move: Rapid Spin|[of] p1a: Starmie'],
    },
    {
        "id": "rapidspin-user-survives-control",
        "purpose": "The control: the same battle without Rocky Helmet, the user stands and Stealth Rock is cleared",
        "seed": "sodium,16161616161616161616161616161616",
        "teams": {
            "p1": team(mon("Starmie", ["Rapid Spin", "Protect", "Swords Dance", "Rest"], hp=0, spe=252), mon("Umbreon", FILLER), *fillers("Snorlax", "Clefable")),
            "p2": team(mon("Avalugg-Hisui", ["Stealth Rock", "Protect", "Swords Dance", "Rest"]),
                       mon("Barbaracle", FILLER, item="", hp=252), *fillers("Garchomp", "Kingambit")),
        },
        "choices": rounds(*[("move 1 2, move 1", "move 1, move 2")] * 7),
        "must_contain": ['|-sideend|p1: p1|Stealth Rock|[from] move: Rapid Spin|[of] p1a: Starmie'],
        "must_not_contain": ['|faint|p1a: Starmie'],
    },
    {
        "id": "fling-symbiosis-sitrus-after-tearfullook",
        "purpose": "Fling of a Colbur Berry into Protect with Symbiosis passing a Sitrus Berry to the HP<=50% flinger: Showdown's Update handler list was built before the pass, so the thrower eats the Sitrus Berry only at the next Update, after the partner's move",
        "seed": "sodium,23232323232323232323232323232323",
        "teams": {
            "p1": team(mon("Pinsir", ["Fling", "Protect", "Swords Dance", "Rest"], ability="Hyper Cutter", item="Colbur Berry", spe=32, hp=0),
                       mon("Floette-Eternal", ["Tearful Look", "Protect", "Swords Dance", "Rest"], ability="Symbiosis", item="Sitrus Berry", nature="Brave", hp=0), *fillers("Snorlax", "Clefable")),
            "p2": team(mon("Garchomp", ["Stone Edge", "Protect", "Swords Dance", "Rest"], spe=0), mon("Umbreon", ["Protect", "Swords Dance", "Recover", "Rest"]), *fillers("Kingambit", "Incineroar")),
        },
        "choices": rounds(("move 3, move 3", "move 1 1, move 1"), ("move 3, move 3", "move 3, move 3"), ("move 1 1, move 1 2", "move 2, move 3")),
        "must_contain": ["|-activate|p1b: Floette|ability: Symbiosis|Sitrus Berry|[of] p1a: Pinsir", "|-enditem|p1a: Pinsir|Sitrus Berry|[eat]", "|-enditem|p1a: Pinsir|Colbur Berry|[from] move: Fling", "|-heal|p1a: Pinsir|69/140|[from] item: Sitrus Berry"],
    },
    {
        "id": "fling-symbiosis-full-hp-control",
        "purpose": "The same with a Pinsir above half HP (Garchomp sets up instead of Stone Edge): no Sitrus Berry is eaten (the control)",
        "seed": "sodium,18181818181818181818181818181818",
        "teams": {
            "p1": team(mon("Pinsir", ["Fling", "Protect", "Swords Dance", "Rest"], ability="Hyper Cutter", item="Colbur Berry", spe=32, hp=0),
                       mon("Floette-Eternal", ["Tearful Look", "Protect", "Swords Dance", "Rest"], ability="Symbiosis", item="Sitrus Berry", nature="Brave", hp=0), *fillers("Snorlax", "Clefable")),
            "p2": team(mon("Garchomp", ["Stone Edge", "Protect", "Swords Dance", "Rest"], spe=0), mon("Umbreon", ["Protect", "Swords Dance", "Recover", "Rest"]), *fillers("Kingambit", "Incineroar")),
        },
        "choices": rounds(("move 3, move 3", "move 3, move 3"), ("move 3, move 3", "move 3, move 3"), ("move 1 1, move 1 2", "move 2, move 3")),
        "must_contain": ["|-activate|p1b: Floette|ability: Symbiosis|Sitrus Berry|[of] p1a: Pinsir"],
        "must_not_contain": ["|-enditem|p1a: Pinsir|Sitrus Berry|[eat]"],
    },
    {
        "id": "fling-symbiosis-lum-after-tearfullook",
        "purpose": "The same with a Lum Berry passed to a poisoned flinger: the cure berry's Update handler was not in the list either, so the Lum Berry is eaten only at the next Update",
        "seed": "sodium,23232323232323232323232323232323",
        "teams": {
            "p1": team(mon("Pinsir", ["Fling", "Protect", "Swords Dance", "Rest"], ability="Hyper Cutter", item="Colbur Berry", spe=32, hp=0),
                       mon("Floette-Eternal", ["Tearful Look", "Protect", "Swords Dance", "Rest"], ability="Symbiosis", item="Lum Berry", nature="Brave", hp=0), *fillers("Snorlax", "Clefable")),
            "p2": team(mon("Garchomp", ["Stone Edge", "Protect", "Swords Dance", "Rest"], spe=0), mon("Umbreon", ["Toxic", "Protect", "Recover", "Rest"]), *fillers("Kingambit", "Incineroar")),
        },
        "choices": rounds(("move 3, move 3", "move 3, move 1 1"), ("move 3, move 3", "move 3, move 3"), ("move 1 1, move 1 2", "move 2, move 3")),
        "must_contain": ["|-activate|p1b: Floette|ability: Symbiosis|Lum Berry|[of] p1a: Pinsir", "|-enditem|p1a: Pinsir|Lum Berry|[eat]", "|-enditem|p1a: Pinsir|Colbur Berry|[from] move: Fling"],
    },
    {
        "id": "trace-own-tempo-cure-next-update",
        "purpose": "A seeking Trace copies Own Tempo in an Update while confused: Showdown's handler list for that Update was built before the copy, so the confusion ends only at the next Update, after the other Trace holder's copy in the same pass",
        "seed": "sodium,24242424242424242424242424242424",
        "teams": {
            "p1": team(mon("Gardevoir", FILLER, ability="Trace"), mon("Mimikyu", FILLER, ability="Disguise"), *fillers("Snorlax", "Clefable")),
            "p2": team(mon("Mimikyu", ["Confuse Ray", "Protect", "Swords Dance", "Rest"], ability="Disguise"), mon("Gardevoir", FILLER, ability="Trace"), mon("Slowbro", FILLER, ability="Own Tempo"), *fillers("Kingambit")),
        },
        "choices": rounds(("move 3, move 3", "move 1 1, move 3"), ("move 3, move 3", "switch 3, move 3")),
        "must_contain": ["|-start|p1a: Gardevoir|confusion", "|-ability|p1a: Gardevoir|Own Tempo|Trace|[from] ability: Trace|[of] p2a: Slowbro", "|-activate|p1a: Gardevoir|ability: Own Tempo", "|-end|p1a: Gardevoir|confusion"],
    },
    {
        "id": "trace-own-tempo-unconfused-control",
        "purpose": "The control: the same without the confusion, the copy of Own Tempo ends nothing",
        "seed": "sodium,24242424242424242424242424242424",
        "teams": {
            "p1": team(mon("Gardevoir", FILLER, ability="Trace"), mon("Mimikyu", FILLER, ability="Disguise"), *fillers("Snorlax", "Clefable")),
            "p2": team(mon("Mimikyu", ["Confuse Ray", "Protect", "Swords Dance", "Rest"], ability="Disguise"), mon("Gardevoir", FILLER, ability="Trace"), mon("Slowbro", FILLER, ability="Own Tempo"), *fillers("Kingambit")),
        },
        "choices": rounds(("move 3, move 3", "move 3, move 3"), ("move 3, move 3", "switch 3, move 3")),
        "must_contain": ["|-ability|p1a: Gardevoir|Own Tempo|Trace|[from] ability: Trace|[of] p2a: Slowbro"],
        "must_not_contain": ["|-activate|p1a: Gardevoir|ability: Own Tempo"],
    },
    {
        "id": "tryhit-priority-sapsipper-before-telepathy",
        "purpose": "A spread Grass move hits an ally with Telepathy and a foe with Sap Sipper: Showdown runs TryHit handlers sorted by priority across all targets (Sap Sipper's onTryHitPriority 1 before Telepathy's 0), not target by target, so the foe's Sap Sipper line comes before the ally's Telepathy line",
        "seed": "sodium,43434343434343434343434343434343",
        "teams": {
            "p1": team(mon("Meganium", ["Petal Blizzard", "Protect", "Swords Dance", "Recover"], ability="Overgrow"), mon("Medicham", FILLER, ability="Telepathy"), *fillers("Snorlax", "Clefable")),
            "p2": team(mon("Wyrdeer", FILLER, ability="Sap Sipper"), mon("Diggersby", FILLER, ability="Pickup"), *fillers("Garchomp", "Kingambit")),
        },
        "choices": rounds(("move 1, move 2", "move 2, move 2")),
        "must_contain": ["|-ability|p2a: Wyrdeer|Sap Sipper|boost", "|-activate|p1b: Medicham|ability: Telepathy"],
    },
    {
        "id": "tryhit-priority-telepathy-alone-control",
        "purpose": "The control: the foe has no Sap Sipper, so only Telepathy's line is printed before the damage",
        "seed": "sodium,42424242424242424242424242424242",
        "teams": {
            "p1": team(mon("Meganium", ["Petal Blizzard", "Protect", "Swords Dance", "Recover"], ability="Overgrow"), mon("Medicham", FILLER, ability="Telepathy"), *fillers("Snorlax", "Clefable")),
            "p2": team(mon("Wyrdeer", FILLER, ability="Frisk"), mon("Diggersby", FILLER, ability="Pickup"), *fillers("Garchomp", "Kingambit")),
        },
        "choices": rounds(("move 1, move 2", "move 2, move 2")),
        "must_contain": ["|-activate|p1b: Medicham|ability: Telepathy"],
        "must_not_contain": ["|-ability|p2a: Wyrdeer|Sap Sipper|boost"],
    },
]


# A semi-invulnerable target is exempt from Psychic Terrain's priority block (its onTryHit returns before the grounded
# test), so a priority move from a No Guard user that can reach it lands. One battle per two-turn move: turn one sets the
# terrain (Machamp protects), turn two has the target locked into its move and Machamp's Bullet Punch comes first.
for _i, (_move, _species) in enumerate([("Dig", "Tauros-Paldea-Combat"), ("Fly", "Snorlax"), ("Phantom Force", "Snorlax"), ("Dive", "Snorlax")]):
    _slug = _move.lower().replace(" ", "")
    scenarios.append({
        "id": "psychicterrain-semiinvulnerable-" + _slug,
        "purpose": "Bullet Punch from a No Guard user at a target in the semi-invulnerable turn of " + _move + " under Psychic Terrain: Showdown's terrain returns before it blocks, so the move hits",
        "seed": "sodium,2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a%02x" % (0x10 + _i),
        "teams": {
            "p1": team(mon("Machamp", ["Bullet Punch", "Protect", "Recover", "Rest"], ability="No Guard"),
                       mon("Slowbro-Galar", ["Psychic Terrain", "Protect", "Recover", "Rest"]), *fillers("Clefable", "Garchomp")),
            "p2": team(mon(_species, [_move, "Protect", "Recover", "Rest"]), *fillers("Kingambit", "Incineroar", "Dragonite")),
        },
        "choices": rounds(("move 2, move 1", "move 1 1, move 3"), ("move 1 1, move 3", "move 1, move 3")),
        "must_contain": ["|-fieldstart|move: Psychic Terrain", "|move|p1a: Machamp|Bullet Punch|p2a: " + _species.split("-")[0]],
        "must_not_contain": ["|-activate|p2a: " + _species.split("-")[0] + "|move: Psychic Terrain"],
    })


# A Future Sight hit is a fresh move (`futuremove`'s onEnd builds a new ActiveMove), so nothing of the turn's earlier moves
# is on it: Unseen Fist's protect-break on the target (`getMoveHitData(move).bypassProtect`) belongs to the Fire Punch that
# set it, and Future Sight has no `protect` flag to begin with. Turn one: Chimecho (Levitate; Latias is not in the format) casts Future Sight at Gliscor.
# Turn two: nothing. Turn three (a Future Sight lands at the end of the second turn after it): Gliscor protects, Golurk's Fire Punch (Unseen Fist, or not) goes at it, Chimecho flies (semi-invulnerable when
# the hit comes at the end of the turn) or protects; the hit lands on Gliscor at the end of the turn. Golurk is the slowest, so its Fire Punch is the last move of the turn (a later `useMove` would reset the engine's move data and hide the leak).
for _i, (_ability, _latias) in enumerate([("Unseen Fist", "move 2 1"), ("Unseen Fist", "move 3"), ("Iron Fist", "move 2 1"), ("Iron Fist", "move 3")]):
    _slug = ("unseenfist" if _ability == "Unseen Fist" else "plain") + ("-latias-fly" if _latias == "move 2 1" else "-latias-protect")
    scenarios.append({
        "id": "futuresight-protect-" + _slug,
        "purpose": "Future Sight lands on a Gliscor that protected this turn (Golurk's Fire Punch, " + _ability + ", at it; Chimecho " + ("mid-Fly" if _latias == "move 2 1" else "protecting") + "): Showdown's hit is a fresh move, Protect and an earlier protect-break are not on it",
        "seed": "sodium,2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b%02x" % (0x10 + _i),
        "teams": {
            "p1": team(mon("Golurk", ["Fire Punch", "Protect", "Swords Dance", "Rest"], ability=_ability),
                       mon("Chimecho", ["Future Sight", "Fly", "Protect", "Recover"], ability="Levitate", spe=252), *fillers("Clefable", "Garchomp")),
            "p2": team(mon("Gliscor", ["Protect", "Recover", "Swords Dance", "Rest"], ability="Poison Heal"), mon("Kingambit", FILLER, spe=252), *fillers("Incineroar", "Dragonite")),
        },
        "choices": rounds(("move 2, move 1 1", "move 3, move 2"), ("move 3, move 4", "move 3, move 2"), ("move 1 1, " + _latias, "move 1, move 2")),
        "must_contain": ["|-start|p1b: Chimecho|move: Future Sight", "|-end|p2a: Gliscor|move: Future Sight"],
    })


# Whole battles the mirror and cross fuzz (fuzz_replay.py) found with a different framing of a shuffle: the
# engine's choices, replayed on Showdown here. `explain_framing.py` says where they differed.
scenarios += json.loads((HERE / "fuzz_games.json").read_text())


def main():
    with tempfile.NamedTemporaryFile("w", suffix=".json") as f:
        json.dump(scenarios, f)
        f.flush()
        rows, draws = OUT / "scenarios.jsonl.gz", OUT / "scenarios-draws.jsonl.gz"
        out = subprocess.run(["node", str(HERE / "scenario.cjs"), f.name, str(rows), str(draws)], capture_output=True, text=True)
    sys.stderr.write(out.stderr)
    return out.returncode


if __name__ == "__main__":
    sys.exit(main())
