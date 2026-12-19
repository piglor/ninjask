"""A format that forces the team sheets open (`forceopenteamsheets`): the Batch channels carry the `|showteam|`
lines of both sides where the pinned Showdown writes them, byte for byte.

The oracle is the pinned Showdown itself, driven live (refsim) on the Bo3 format of Reg M-C, which has the rule
natively (the derived `regmcots` format only emulates it after the start): the stream each player is sent, and
the omniscient log, up to the first request."""

from __future__ import annotations

import pytest

import ninjask
from ninjask.paths import FIXTURE_POOL, SHOWDOWN_DIR
from ninjask.refsim import RefSim, seed_from_int

FORMAT = "gen9championsvgc2026regmcbo3"
NAMES = ("p1", "p2")
TEAMS = FIXTURE_POOL.read_text().splitlines()
PAIRS = [(0, 1), (2, 3), (1, 2), (3, 0)]

pytestmark = pytest.mark.skipif(
    not (SHOWDOWN_DIR / "dist").exists(),
    reason="Pokémon Showdown not built (scripts/setup_showdown.sh)",
)


@pytest.fixture(scope="module")
def sim():
    with RefSim() as s:
        yield s


@pytest.fixture(scope="module")
def dex():
    return ninjask.dex(FORMAT)


def showdown_streams(sim, battle_id, seed, team1, team2):
    reply = sim.call(
        cmd="start",
        id=battle_id,
        format=FORMAT,
        seed=seed,
        p1={"name": NAMES[0], "team": team1},
        p2={"name": NAMES[1], "team": team2},
        ots=False,  # the format forces the sheets open itself
        omniscient=True,
    )
    sim.call(cmd="close", id=battle_id)
    return reply["logs"]


def without_requests(lines):
    return [line for line in lines if not line.startswith(("|request|", "|t:|"))]


@pytest.mark.parametrize("pair", PAIRS)
def test_the_batch_channels_carry_the_sheets_as_showdown_writes_them(sim, dex, pair):
    team1, team2 = TEAMS[pair[0]], TEAMS[pair[1]]
    seed = seed_from_int(pair[0] * 100 + pair[1])
    logs = showdown_streams(sim, f"sheets-{pair[0]}-{pair[1]}", seed, team1, team2)
    batch = ninjask.Batch(dex, 1, names=NAMES, channels=True)
    batch.reset(0, team1, team2, seed)
    for viewer in ("p1", "p2", "omniscient"):
        assert without_requests(batch.channel(0, viewer)) == without_requests(logs[viewer]), viewer
    for viewer in ("p1", "p2"):
        lines = without_requests(batch.channel(0, viewer))
        sheets = [i for i, line in enumerate(lines) if line.startswith("|showteam|")]
        assert [lines[i].split("|")[2] for i in sheets] == ["p1", "p2"], viewer
        assert sheets[0] + 1 == sheets[1], viewer
        # Showdown writes them after `|teampreview|N` (every rule's onTeamPreview runs after Team Preview's).
        assert lines[sheets[0] - 1].startswith("|teampreview|"), viewer


def test_a_reset_writes_the_sheets_again(sim, dex):
    batch = ninjask.Batch(dex, 1, names=NAMES, channels=True)
    for pair in ((0, 1), (2, 3)):
        team1, team2 = TEAMS[pair[0]], TEAMS[pair[1]]
        seed = seed_from_int(7 + pair[0])
        logs = showdown_streams(sim, f"again-{pair[0]}", seed, team1, team2)
        batch.reset(0, team1, team2, seed)
        assert without_requests(batch.channel(0, "p1")) == without_requests(logs["p1"])
        assert sum(line.startswith("|showteam|") for line in batch.channel(0, "p1")) == 2
