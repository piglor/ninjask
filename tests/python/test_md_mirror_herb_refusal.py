"""A team that holds Mirror Herb is refused at the Python boundary, as a ValueError with the refusal prefix."""

from __future__ import annotations

import pytest

ninjask = pytest.importorskip("ninjask")

from ninjask.paths import SHOWDOWN_DIR  # noqa: E402

FORMAT = "gen9championsvgc2026regmd"
HOLDER = "Garchomp||mirrorherb|noability|protect|Adamant||||||50|"
PLAIN = "Garchomp||sitrusberry|noability|protect|Adamant||||||50|"
OTHER = "Dondozo||sitrusberry|unaware|protect|Adamant||||||50|"

needs_showdown = pytest.mark.skipif(
    not (SHOWDOWN_DIR / "dist").exists(),
    reason="Pokémon Showdown not built (scripts/setup_showdown.sh)",
)


@needs_showdown
def test_a_mirror_herb_team_is_refused_on_either_side():
    d = ninjask.dex(FORMAT)
    for a, b in [(HOLDER, OTHER), (OTHER, HOLDER)]:
        with pytest.raises(ValueError, match=r"^unsupported item mirrorherb \(Garchomp\)"):
            ninjask.Battle(d, a, b, seed=1)
        with pytest.raises(ValueError, match=r"^unsupported item mirrorherb"):
            ninjask.Battle.reference(d, a, b, "sodium,00000000000000000000000000000001")
    # A team with another item still starts.
    ninjask.Battle(d, PLAIN, OTHER, seed=1)
