"""A forced switch in the middle of the switch phase does not offer the Pokémon the partner's waiting switch brings in.

Both Pokémon of a side switch; the first one in leaves again at once (Emergency Exit after Stealth Rock) while the
partner's switch still waits. Showdown counts the waiting switch as chosen (`Side.clearChoice` fills `choice.switchIns`
from `queue.getSwitches(side)`) and refuses its Pokémon. The request does not say so; the player knows it from the own
choice. The other side's waiting switches are hidden from the player and must change nothing the player is given.

The recordings (tests/fixtures/areneon/replays/waiting-switch-*.json) hold what the pinned Showdown accepted.
"""

from __future__ import annotations

import json

import pytest

ninjask = pytest.importorskip("ninjask")

from ninjask.paths import ENGINE_ROOT, SHOWDOWN_DIR  # noqa: E402

FORMAT = "gen9championsvgc2026regmd"
REPLAYS = ENGINE_ROOT / "tests" / "fixtures" / "areneon" / "replays"
SIDES = ("p1", "p2")

pytestmark = pytest.mark.skipif(
    not (SHOWDOWN_DIR / "dist").exists(),
    reason="Pokémon Showdown not built (scripts/setup_showdown.sh)",
)


def recorded(name: str) -> dict:
    return json.loads((REPLAYS / f"{name}.json").read_text())


def played(recording: dict, choices: list[tuple[str, str]], channels: bool = True):
    batch = ninjask.Batch(ninjask.dex(FORMAT), 1, names=SIDES, channels=channels)
    batch.reset(0, recording["teams"]["p1"], recording["teams"]["p2"], recording["seed"])
    for player, choice in choices:
        # Bit 0: refused as unavailable; bit 2: refused as invalid.
        assert batch.choose([(0, SIDES.index(player), choice)])[0] & 5 == 0, (player, choice)
    return batch


def prefix(recording: dict, upto: int | None = None) -> list[tuple[str, str]]:
    return [(c["player"], c["choice"]) for c in recording["choices"][:upto]]


def turns() -> list[dict]:
    return recorded("waiting-switch-both-sides")["turns"]


def after(turn: dict, channels: bool = True):
    recording = recorded("waiting-switch-both-sides")
    return played(recording, [*prefix(recording), ("p1", turn["p1"]), ("p2", turn["p2"])], channels)


@pytest.mark.parametrize("channels", [True, False])
def test_the_waiting_pokemon_of_targeted_battle_17975_is_not_offered(channels):
    recording = recorded("waiting-switch-targeted-17975")
    batch = played(recording, prefix(recording, recording["at"]), channels)
    assert batch.candidates(0, 0) == [("pass, switch 3", False)]
    assert batch.candidates(0, 1) == []


@pytest.mark.parametrize("channels", [True, False])
def test_a_traced_emergency_exit_reaches_the_same_state(channels):
    recording = recorded("waiting-switch-trace")
    batch = played(recording, prefix(recording), channels)
    if channels:
        assert "|-activate|p1b: Gardevoir|ability: Emergency Exit" in batch.channel(0, "p1")
    assert batch.candidates(0, 0) == [(choice, False) for choice in recording["accepted"]] == [("pass, switch 3", False)]


@pytest.mark.parametrize("channels", [True, False])
def test_the_list_is_what_showdown_accepted_whichever_side_has_a_switch_waiting(channels):
    seen = set()
    for turn in turns():
        got = after(turn, channels).candidates(0, 0)
        assert got == [(choice, False) for choice in turn["accepted"]], turn
        seen.add((any(w.startswith("p1") for w in turn["waiting"]), any(w.startswith("p2") for w in turn["waiting"])))
    assert seen == {(False, False), (True, False), (False, True), (True, True)}


def test_the_other_sides_waiting_switch_changes_nothing_the_player_is_given():
    """The same own choice against each choice of the other side: one list, one request, one stream."""
    by_own: dict[str, list[dict]] = {}
    for turn in turns():
        by_own.setdefault(turn["p1"], []).append(turn)
    lists = set()
    for own, rows in by_own.items():
        assert len({tuple(row["waiting"]) for row in rows}) > 1
        given = set()
        for row in rows:
            batch = after(row)
            given.add((tuple(batch.candidates(0, 0)), tuple(batch.channel(0, "p1"))))
        assert len(given) == 1, own
        lists.add(next(iter(given))[0])
    # The control: the own waiting switch does change the list.
    assert len(lists) > 1


def test_the_other_side_is_not_told_of_the_players_waiting_switch():
    """Against one choice of the other side, whether the player's partner switches or moves shows nowhere yet."""
    cases: dict[tuple, list[dict]] = {}
    for turn in turns():
        # A switch that is done is public, and so is the slot the leaving Pokémon entered: both are part of the case.
        slots = [part.split()[1] for part in turn["p1"].split(", ") if part.startswith("switch ")]
        done = tuple(slot for slot in slots if f"p1:{slot}" not in turn["waiting"])
        cases.setdefault((turn["p2"], tuple(turn["force"]), done), []).append(turn)
    hidden = [rows for rows in cases.values() if any(w.startswith("p1:") for row in rows for w in row["waiting"])]
    assert len(hidden) == 3  # one for each choice of the other side
    for rows in hidden:
        # The control: the same public state without a waiting switch is in the case too.
        assert any(not any(w.startswith("p1:") for w in row["waiting"]) for row in rows)
        given = set()
        for row in rows:
            batch = after(row)
            given.add((tuple(batch.candidates(0, 1)), tuple(batch.channel(0, "p2"))))
        assert len(given) == 1, rows[0]["p2"]


def test_the_engines_own_list_leaves_it_out_too():
    for turn in turns():
        recording = recorded("waiting-switch-both-sides")
        battle = ninjask.Battle.reference(
            ninjask.dex(FORMAT), recording["teams"]["p1"], recording["teams"]["p2"], recording["seed"], names=SIDES
        )
        for player, choice in [*prefix(recording), ("p1", turn["p1"]), ("p2", turn["p2"])]:
            battle.choose(player, choice)
        assert sorted(battle.legal_choices("p1")) == sorted(turn["accepted"]), turn
