"""The damage calculation names its attacker as the active Pokémon, whose Mega Sol makes its own moves see sun."""

from __future__ import annotations

import json

import pytest

ninjask = pytest.importorskip("ninjask")

from ninjask.paths import SHOWDOWN_DIR  # noqa: E402

pytestmark = pytest.mark.skipif(
    not (SHOWDOWN_DIR / "dist").exists(),
    reason="Pokémon Showdown not built (scripts/setup_showdown.sh)",
)

REST = "Umbreon||||moonlight|Hardy|||||50|]Garganacl||||recover|Hardy|||||50|"


def rolls(attacker_ability: str, weather_ability: str) -> list:
    """The rolls of Typhlosion's Flamethrower against Snorlax, in the weather that the ability of its partner brings."""
    attacker = f"Typhlosion|||{attacker_ability}|flamethrower|Hardy|||||50|"
    partner = f"Pelipper|||{weather_ability}|roost|Hardy|||||50|"
    foes = "Snorlax|||Immunity|rest|Hardy|||||50|]Aggron|||Sturdy|protect|Hardy|||||50|"
    batch = ninjask.Batch(ninjask.dex("gen9championsvgc2026regmd"), 1, names=("p1", "p2"), channels=True)
    batch.reset(0, f"{attacker}]{partner}]{REST}", f"{foes}]{REST}", "sodium,00000000000000000000000000009501")
    for side in (0, 1):
        assert batch.choose([(0, side, "team 1234")])[0] & 5 == 0
    return json.loads(batch.battle(0).damage("p1a", "flamethrower", "p2a"))["hits"]


def test_a_mega_sol_attacker_calculates_in_sun_while_it_rains():
    in_sun = rolls("blaze", "drought")
    assert rolls("megasol", "drizzle") == in_sun
    assert rolls("blaze", "drizzle") != in_sun
