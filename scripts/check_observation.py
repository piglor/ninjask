"""Prove that `Batch.observe` shows a player nothing but what that player can know.

Two checks on generated teams, closed sheets, both on Showdown seeds:

- `channel`: at every decision of both players, the observation is built a second time from the player's own
  channel alone (its lines and requests), by code that never holds a battle. Every buffer must be equal, byte
  for byte. The legal choices are listed again from the request's JSON.
- `twins`: a game is played twice, the second time with one class of the foe's hidden facts changed. As long as
  the player's channels are equal, so must be the observations. This also finds a fault that the first check
  would repeat, because it uses the same tracker.

A test that cannot fail proves nothing, so both are run again with leaks planted in the observation
(`LEAKS`, here only, never in the engine), and each one must be found in the very numbers it was planted in. Floors on the number of decisions are
fixed below: a run under its floor fails as "not tested".

    python scripts/check_observation.py channel --games 10000 --workers 4
    python scripts/check_observation.py twins --workers 4
    python scripts/check_observation.py digest --games 200     # a hash of every buffer, to compare thread counts
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import random
import sys
import zlib
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass, field

import numpy as np

import ninjask
from ninjask.choices import joint_choices, team_preview_choices

FORMAT = os.environ.get("NINJASK_FORMAT", "gen9championsvgc2026regmd")
SEATS = ("p1", "p2")
TURN_LIMIT = 60
# Floors, fixed before the first run.
CHANNEL_DECISIONS_PER_GAME = 8
TWIN_DECISIONS = 1000
# Of each 1,000 games in the first check: choices refused for something hidden, and decisions whose request says
# that a Pokémon that could otherwise switch is trapped, or may be.
REFUSALS, TRAPPED, MAYBE_TRAPPED = 10, 20, 20
LEAK_GAMES = 60
MAX_PAIRS = 8000

# Where `ninjask::encode::observation` puts a Pokémon's numbers.
MON_FLOATS, SIDE_FLOATS = 19, 6 * 19 + 6
FIELDS = ("preview", "obs", "ids", "places", "facts", "damage", "actions")
# What a foe is taken to have where it has shown nothing (`ninjask.DamageRows`): any will do here.
TYPICAL = json.dumps(
    {
        "nature": "Hardy",
        "stat_points": [11] * 6,
        "ability": "first",
        "item": None,
        "hp_rounding": "nearest",
        "foe_moves": True,
    }
)
KINDS = {"pass": 0, "move": 1, "switch": 2}


# ------------------------------------------------------------------ the rows of an observation


def split(o: dict) -> list[tuple[int, int, dict[str, np.ndarray]]]:
    """(battle, side, buffers) of every decision; the arrays are copies that a planted leak may change."""
    n = o["n"]
    who = np.frombuffer(o["who"], np.uint32).reshape(n, 2)
    off = np.frombuffer(o["offsets"], np.uint32)
    actions = np.frombuffer(o["actions"], np.int8).reshape(-1, ninjask.ACTION_WIDTH)
    whole = {
        "preview": np.frombuffer(o["preview"], np.uint8).reshape(n, 1),
        "obs": np.frombuffer(o["obs"], np.float32).reshape(n, ninjask.OBS_LEN),
        "ids": np.frombuffer(o["ids"], np.int16).reshape(n, ninjask.IDS_LEN),
        "places": np.frombuffer(o["places"], np.int8).reshape(n, ninjask.PLACES_LEN),
        "facts": np.frombuffer(o["facts"], np.int16).reshape(n, ninjask.FACTS_LEN),
        "damage": np.frombuffer(o["damage"], np.int32).reshape(n, ninjask.DAMAGE_LEN),
    }
    return [
        (int(who[k, 0]), int(who[k, 1]), {f: a[k].copy() for f, a in whole.items()} | {"actions": actions[off[k] : off[k + 1]].copy()})
        for k in range(n)
    ]


def text_of(row: np.ndarray) -> str:
    """A move or switch row as Showdown's choice."""
    parts = []
    for kind, index, target, mega in row.reshape(-1, ninjask.ACTION_FIELDS).tolist():
        if kind == 0:
            parts.append("pass")
        elif kind == 2:
            parts.append(f"switch {index}")
        else:
            parts.append(f"move {index}" + (f" {target}" if target else "") + (" mega" if mega else ""))
    return ", ".join(parts)


# ------------------------------------------------------------------ the view from the channel alone


class ChannelView:
    """A player's observation from that player's channel. It is given its own team, lines and nothing else."""

    def __init__(self, dex: ninjask.Dex, seat: int, team: str, damage: ninjask.DamageRows) -> None:
        self.team, self.damage = team, damage
        self.tracker = ninjask.Tracker(dex, SEATS[seat])
        self.request: dict = {}
        self.text = ""
        # Own Pokémon this turn's own choice brings in, which a forced switch in between cannot take.
        self.coming: set[str] = set()

    def feed(self, lines: list[str]) -> None:
        self.tracker.feed(lines)
        for line in lines:
            if line.startswith("|request|"):
                self.text = line[len("|request|") :]
                self.request = json.loads(self.text)
            elif line.startswith(("|switch|", "|drag|")):
                self.coming.discard(line.split("|")[2].split(": ", 1)[1])
            elif line.startswith("|turn|"):
                self.coming.clear()

    def chose(self, text: str) -> None:
        """The player's own accepted choice, which it knows."""
        if "forceSwitch" not in self.request and not text.startswith("team "):
            self.coming = {self.name(int(p.split()[1])) for p in text.split(", ") if p.startswith("switch ")}

    def name(self, position: int) -> str:
        return self.request["side"]["pokemon"][position - 1]["ident"].split(": ", 1)[1]

    def actions(self) -> np.ndarray:
        r = self.request
        if r.get("teamPreview"):
            orders = [[int(c) for c in t.removeprefix("team ")] for t in team_preview_choices(r)]
            return np.array([x + [0] * (ninjask.ACTION_WIDTH - len(x)) for x in orders], np.int8)
        if "forceSwitch" in r and self.coming:
            r = json.loads(self.text)
            for p in r["side"]["pokemon"]:
                if p["ident"].split(": ", 1)[1] in self.coming and not p["active"]:
                    p["condition"] = "0 fnt"
        active = r.get("active", [])
        rows = []
        for text in joint_choices(r, include_ally_targets=True, game_type="doubles"):
            row: list[int] = []
            for slot, part in enumerate(text.split(", ")):
                word, *rest = part.split()
                mega = "mega" in rest
                index, target, *_ = [int(x) for x in rest if x != "mega"] + [0, 0]
                kind = KINDS[word]
                if kind == 1 and [m["id"] for m in active[slot]["moves"]] == ["struggle"]:
                    kind = 3
                row += [kind, index, target, int(mega)]
            rows.append(row)
        return np.array(rows, np.int8).reshape(-1, ninjask.ACTION_WIDTH)

    def observation(self) -> dict[str, np.ndarray]:
        t = self.tracker
        t.feed_request(self.text)
        return {
            "preview": np.array([bool(self.request.get("teamPreview"))], np.uint8),
            "obs": np.frombuffer(t.encode(), np.float32),
            "ids": np.frombuffer(t.encode_ids(), np.int16),
            "places": np.frombuffer(t.encode_places(), np.int8),
            "facts": np.frombuffer(t.encode_facts(), np.int16),
            "damage": np.frombuffer(self.damage.encode(t, self.team), np.int32),
            "actions": self.actions(),
        }


def different(a: dict[str, np.ndarray], b: dict[str, np.ndarray]) -> str | None:
    """The first buffer that is not the same bytes, and where."""
    for f in FIELDS:
        if a[f].tobytes() == b[f].tobytes():
            continue
        if a[f].shape != b[f].shape:
            return f"{f}: {a[f].shape} and {b[f].shape}"
        at = [int(x) for x in np.argwhere(a[f] != b[f])[0]]
        return f"{f}{at}: {a[f][tuple(at)]} and {b[f][tuple(at)]}"
    return None


# ------------------------------------------------------------------ planted leaks


@dataclass
class Truth:
    """What the judge knows and no player may: for planting leaks and for counting hidden differences."""

    move_ids: list[str]
    battle: ninjask.Battle
    seat: int
    foe: dict
    brought: str  # the foe's order at team preview
    foe_choice: str  # what the foe chooses now


def foe_rows(row: dict[str, np.ndarray], truth: Truth):
    """(row of the foe's Pokémon, the Pokémon) for those on the field."""
    places = row["places"].reshape(2, 6, 2)
    for i in range(6):
        if places[1, i, 0] > 0:
            yield i, truth.foe["pokemon"][places[1, i, 0] - 1]


def leak_item(row: dict, truth: Truth) -> None:
    for i, p in foe_rows(row, truth):
        at = (6 + i) * 7 + 1
        if row["ids"][at] == 0 and p["item"]:
            row["ids"][at] = 2 + zlib.crc32(p["item"].encode()) % 300


def leak_hp(row: dict, truth: Truth) -> None:
    for i, p in foe_rows(row, truth):
        row["obs"][SIDE_FLOATS + i * MON_FLOATS] = p["hp"] / p["maxhp"]


def leak_true_choices(row: dict, truth: Truth) -> None:
    """The choices the engine would take, not those the request offers: a move that an unseen move of a foe with
    Imprison disables is missing."""
    if row["preview"][0]:
        return

    def taken(a: np.ndarray) -> bool:
        try:
            truth.battle.copy().choose(SEATS[truth.seat], text_of(a))
        except ValueError:
            return False
        return True

    row["actions"] = row["actions"][[taken(a) for a in row["actions"]]]


def leak_brought(row: dict, truth: Truth) -> None:
    if not row["preview"][0]:
        for c in truth.brought:
            row["obs"][SIDE_FLOATS + (int(c) - 1) * MON_FLOATS + 2] = 1.0


def leak_team_position(row: dict, truth: Truth) -> None:
    """Where the foe's Pokémon stand in its team, also those it has not shown."""
    if not row["preview"][0]:
        for at, c in enumerate(truth.brought):
            row["places"][((6 + int(c) - 1) * 2) + 1] = at + 1


def leak_max_hp(row: dict, truth: Truth) -> None:
    """The foe's maximum HP among the further facts, where only one's own stands."""
    for i, p in foe_rows(row, truth):
        row["facts"][(ninjask.FACTS_LEN - 10) // 2 + i * 21 + 2] = p["maxhp"]


def leak_ready(row: dict, truth: Truth) -> None:
    """At team preview, that the foe has chosen."""
    if row["preview"][0] and truth.foe_choice:
        row["preview"][0] = 2


def leak_choice(row: dict, truth: Truth) -> None:
    """What the foe has chosen; nothing when it has not."""
    if truth.foe_choice:
        row["obs"][-1] += zlib.crc32(truth.foe_choice.encode()) % 1000


def leak_sleep(row: dict, truth: Truth) -> None:
    for i, p in foe_rows(row, truth):
        if p["status"] == "slp":
            row["obs"][SIDE_FLOATS + i * MON_FLOATS + 9] += p["statusState"]["time"]


def leak_move_order(row: dict, truth: Truth) -> None:
    for i, p in foe_rows(row, truth):
        at = slice((6 + i) * 7 + 3, (6 + i) * 7 + 7)
        order = [m["id"] for m in p["moves"]]
        place = {x: order.index(truth.move_ids[x - 1]) if truth.move_ids[x - 1] in order else 9 for x in row["ids"][at].tolist() if x}
        known = sorted(place, key=place.__getitem__)
        row["ids"][at] = known + [0] * (4 - len(known))


def damage_rows(row: dict) -> tuple[np.ndarray, np.ndarray]:
    """The two blocks of the damage numbers, own moves and the foes'; writing to them writes to the row."""
    own = 2 * 4 * 2 * 2 * 5
    return row["damage"][:own].reshape(2, 4, 2, 2, 5), row["damage"][own:].reshape(2, 4, 2, 5)


def leak_damage(row: dict, truth: Truth) -> None:
    """The mean damage of one's own moves, worked out with something of the foe's true set."""
    own, _ = damage_rows(row)
    for i, p in foe_rows(row, truth):
        numbers = own[:, :, row["places"][(6 + i) * 2] - 1]
        numbers[..., 1] += p["maxhp"] * (numbers[..., 0] == 1)


def leak_foe_moves(row: dict, truth: Truth) -> None:
    """Damage numbers of moves the foe has not shown."""
    _, foes = damage_rows(row)
    for i, p in foe_rows(row, truth):
        shown = np.count_nonzero(row["ids"][(6 + i) * 7 + 3 : (6 + i) * 7 + 7])
        if shown < 4:
            moves = ",".join(m["id"] for m in p["moves"])
            foes[row["places"][(6 + i) * 2] - 1, shown, :, :2] = 1, zlib.crc32(moves.encode()) % 1_000_000


# Each planted leak and the class of twins that has to find it.
LEAKS = {
    "item": (leak_item, "item"),
    "exact HP": (leak_hp, "spread"),
    "true choices": (leak_true_choices, "imprison"),
    "who was brought": (leak_brought, "back"),
    "the foe's choice": (leak_choice, "pending"),
    "sleep turns": (leak_sleep, "sleep"),
    "order of moves": (leak_move_order, "moves"),
    "team position": (leak_team_position, "back"),
    "maximum HP": (leak_max_hp, "spread"),
    "foe is ready": (leak_ready, "pending"),
    "damage by the true set": (leak_damage, "spread"),
    "damage of unseen moves": (leak_foe_moves, "moves"),
}


def plant(leak: str, row: dict[str, np.ndarray], truth: Truth) -> set[tuple[str, int]]:
    """Plant the leak in the row; the numbers it changed, as (buffer, index). The list of choices counts as one."""
    before = {f: a.copy() for f, a in row.items()}
    LEAKS[leak][0](row, truth)
    if row["actions"].shape != before["actions"].shape:
        return {("actions", 0)}
    return {(f, int(i)) for f in FIELDS for i in np.flatnonzero(row[f].ravel() != before[f].ravel())}


def found_where(a: dict[str, np.ndarray], b: dict[str, np.ndarray], planted: set[tuple[str, int]]) -> str | None:
    """"found" when the two rows differ in planted numbers and in no other, "elsewhere" when also in others."""
    at: set[tuple[str, int]] = set()
    for f in FIELDS:
        if a[f].shape != b[f].shape:
            at.add((f, 0))
        else:
            at |= {(f, int(i)) for i in np.flatnonzero(a[f].ravel() != b[f].ravel())}
    return None if not at else "found" if at <= planted else "elsewhere"


# ------------------------------------------------------------------ teams and games


@dataclass
class Game:
    teams: tuple[str, str]
    seed: str
    policy: str  # names the policy's random numbers
    orders: tuple[str, str] = ("1234", "1234")
    safe: frozenset[str] = frozenset()  # the foe's moves that both twins have, when they differ
    force: list | None = None  # the draws of each step, for a replay with one draw changed
    draws: list = field(default_factory=list)
    entries: list = field(default_factory=list)


def showdown_seed(key: str) -> str:
    return "sodium," + hashlib.sha256(key.encode()).hexdigest()[:32]


def a_team(rng: random.Random, focus: tuple[str, ...] = ()) -> str:
    while True:
        team = ninjask.supported_test_team(FORMAT, rng, size=6, focus=frozenset(focus))
        # The generator can draw a move twice, which no legal set has and the two paths fill the second entry differently.
        moves = [[ninjask.to_id(m) for m in s.split("|")[4].split(",")] for s in team.split("]")]
        if all(len(m) == len(set(m)) for m in moves):
            return team


def imprison_teams(rng: random.Random) -> tuple[str, str, str]:
    """A team, and a foe's whose first Pokémon knows Imprison and, unseen, a move of that team's second; then the same
    foe without that move. The request shows the first Pokémon at once which of its moves are disabled, and the last
    one only that some may be, so there the legal choices hold something secret. A trap never does in this format: the
    request hides Mega Gengar's from the last Pokémon too, but everyone knows its ability."""
    sets = [[s.split("|") for s in a_team(rng).split("]")] for _ in range(2)]
    known = {m for s in sets[0] for m in s[4].split(",")}
    known = {ninjask.to_id(m) for m in known} | {"imprison"}
    other = sorted(set(ninjask.dex(FORMAT).generic_moves()) - known)
    seen, unseen = rng.sample(other, 2)
    foes = []
    shared = [m for m in sets[0][1][4].split(",") if ninjask.to_id(m) != "imprison"]
    for move in (rng.choice(shared), unseen):
        sets[1][0][4] = ",".join(["imprison", seen, move])
        foes.append("]".join("|".join(s) for s in sets[1]))
    return "]".join("|".join(s) for s in sets[0]), foes[0], foes[1]


def trap_team(rng: random.Random) -> str:
    """A team led by a Gengar with its Mega Stone: the only trap of the format, which no `focus` on the ability finds,
    as Mega formes are in no team."""
    while True:
        holder = ninjask.supported_test_team(FORMAT, rng, size=1, species_pool=["gengar"], focus=frozenset({"gengarite"}))
        if ninjask.to_id(holder.split("|")[2]) == "gengarite" and len(set(holder.split("|")[4].split(","))) == 4:
            break
    others = [s for s in a_team(rng).split("]") if "gengar" not in ninjask.to_id(s.split("|")[1] or s.split("|")[0])]
    return "]".join([holder, *others[:5]])


def rank(*key: object) -> int:
    return int.from_bytes(hashlib.blake2b(repr(key).encode(), digest_size=6).digest(), "big")


def meaning(row: np.ndarray, request: dict) -> tuple:
    """What a choice does, by names, so that twins whose moves or Pokémon stand elsewhere choose alike."""
    out: list[tuple] = []
    side = request["side"]["pokemon"]
    for slot, (kind, index, target, mega) in enumerate(row.reshape(-1, ninjask.ACTION_FIELDS).tolist()):
        if kind == 2:
            out.append(("switch", side[index - 1]["ident"]))
        elif kind == 0:
            out.append(("pass",))
        else:
            out.append(("move", request["active"][slot]["moves"][index - 1]["id"], target, mega))
    return tuple(out)


def pick(game: Game, seat: int, count: int, row: dict, request: dict) -> str:
    """The policy: a fixed order of preference over the choices' meanings, most of the time a move."""
    if row["preview"][0]:
        return "team " + game.orders[seat]
    best = None
    stay = [rank(game.policy, seat, count, slot) % 8 != 0 for slot in range(2)]
    for a in row["actions"]:
        m = meaning(a, request)
        off = sum(x[0] == "switch" and s for x, s in zip(m, stay))
        if seat == 1 and game.safe:
            off += 10 * sum(x[0] == "move" and x[1] not in game.safe for x in m)
        key = (off, rank(game.policy, seat, count, m))
        if best is None or key < best[0]:
            best = (key, a)
    assert best is not None
    return text_of(best[1])


class Table:
    """Games played side by side in one batch, each player choosing from its own request."""

    def __init__(self, dex: ninjask.Dex, games: list[Game], slots: list[int] | None = None) -> None:
        self.games = games
        self.slots = slots or list(range(len(games)))
        self.of = {slot: k for k, slot in enumerate(self.slots)}
        self.batch = ninjask.Batch(dex, max(self.slots) + 1, channels=True, record_draws=True, damage=TYPICAL)
        self.batch.turn_limit = TURN_LIMIT
        self.move_ids = dex.move_ids()
        self.restart()

    def restart(self) -> None:
        for slot, g in zip(self.slots, self.games):
            self.batch.reset(slot, *g.teams, g.seed, g.force[0] if g.force else None)
            g.draws.append(self.batch.take_draws(slot))
        self.read = [[0, 0] for _ in self.games]
        self.count = [[0, 0] for _ in self.games]
        self.request: list[list[dict]] = [[{}, {}] for _ in self.games]

    def lines(self, k: int, seat: int) -> list[str]:
        """The player's new lines."""
        slot = self.slots[k]
        new = self.batch.channel(slot, SEATS[seat], self.read[k][seat])
        self.read[k][seat] += len(new)
        self.batch.discard_channel(slot, SEATS[seat], self.read[k][seat])
        for line in new:
            if line.startswith("|request|"):
                self.request[k][seat] = json.loads(line[len("|request|") :])
        return new

    def decisions(self) -> list[tuple[int, int, dict, list[str], str]]:
        """(game, seat, buffers, new lines, choice) of every pending decision."""
        out = []
        for slot, seat, row in split(self.batch.observe()):
            k = self.of[slot]
            new = self.lines(k, seat)
            text = pick(self.games[k], seat, self.count[k][seat], row, self.request[k][seat])
            self.count[k][seat] += 1
            out.append((k, seat, row, new, text))
        return out

    def truth(self, k: int, seat: int, foe_choice: str) -> Truth:
        battle = self.batch.battle(self.slots[k])
        foe = json.loads(battle.projection())["sides"][1 - seat]
        return Truth(self.move_ids, battle, seat, foe, self.games[k].orders[1 - seat], foe_choice)

    def choose(self, picks: list[tuple[int, int, str]]) -> list[int]:
        """Submit (game, seat, choice); the flags of each. A refusal is part of the game, an invalid choice a defect."""
        now = sorted({k for k, _, _ in picks})
        for k in now:
            g = self.games[k]
            if g.force and len(g.draws) < len(g.force):
                self.batch.set_forced_draws(self.slots[k], g.force[len(g.draws)])
        flags = list(self.batch.choose([(self.slots[k], s, text) for k, s, text in picks]))
        for (k, s, text), f in zip(picks, flags):
            if f & 4:
                raise AssertionError(f"game {self.games[k].policy} {SEATS[s]}: {text!r} is invalid")
        for k in now:
            self.games[k].draws.append(self.batch.take_draws(self.slots[k]))
        return flags


# ------------------------------------------------------------------ check 1: a function of the channel


def as_listed(order: list[int]) -> str:
    """An order as the engine lists it: the two leads and the two others each in rising order."""
    return "".join(map(str, sorted(order[:2]) + sorted(order[2:])))


def unknown_effects(row: dict) -> int:
    """Effects `encode::facts` counts as "other" (number 24 of each place)."""
    side = (ninjask.FACTS_LEN - 10) // 2
    mons, place = 6 * 21, (side - 6 * 21 - 24) // 2
    return int(sum(row["facts"][s * side + mons + p * place + 24] for s in range(2) for p in range(2)))


def channel_games(job: tuple[int, int, str | None]) -> Counter:
    """Play `n` games from `seed` on; with a leak, stop at the first decision that finds it."""
    seed, n, leak = job
    dex, counts = ninjask.dex(FORMAT), Counter()
    rng = random.Random(f"channel {seed}")
    focus = ((), ("imprison",), ("spore", "sleeppowder", "hypnosis"), (), (), (), ())
    games = []
    for g in range(n):
        key = f"channel {seed} {g}"
        teams = (a_team(rng, focus[g % 7]), a_team(rng, focus[(g + 1 + g // 7) % 7]))
        orders = (as_listed(rng.sample(range(1, 7), 4)), as_listed(rng.sample(range(1, 7), 4)))
        # Every tenth game with a hidden disabled move and every tenth with a trap, held by either player.
        if leak == "true choices" or g % 10 == 9:
            teams, orders = imprison_teams(rng)[:2], ("1234", "1234")
        elif g % 10 == 8:
            teams, orders = (a_team(rng), trap_team(rng)), ("1234", "1234")
        if g // 10 % 2 and leak is None:
            teams, orders = teams[::-1], orders[::-1]
        games.append(Game(teams, showdown_seed(key), key, orders))
    table = Table(dex, games)
    damage = ninjask.DamageRows(dex, TYPICAL)
    views = [[ChannelView(dex, s, g.teams[s], damage) for s in range(2)] for g in games]
    while found := table.decisions():
        chosen = {(k, s): text for k, s, _, _, text in found}
        for k, s, row, new, _ in found:
            view = views[k][s]
            view.feed(new)
            planted = plant(leak, row, table.truth(k, s, chosen.get((k, 1 - s), ""))) if leak else set()
            counts["decisions"] += 1
            for active in view.request.get("active", []):
                if len(active["moves"]) > 1:  # not a charging or raging Pokémon
                    counts["trapped"] += active.get("trapped", False)
                    counts["maybe trapped"] += active.get("maybeTrapped", False)
            counts["effects unknown to encode.rs"] += unknown_effects(row)
            seen = view.observation()
            if leak:
                if where := found_where(row, seen, planted):
                    counts[where] += 1
                    return counts
            elif d := different(row, seen):
                counts["different"] += 1
                if counts["different"] <= 3:
                    print(f"{games[k].policy} turn {table.batch.turn(k)} {SEATS[s]}: {d}", flush=True)
        picks = [(k, s, text) for k, s, _, _, text in found]
        for (k, s, text), f in zip(picks, table.choose(picks)):
            counts["refused"] += f & 1
            if not f & 1:
                views[k][s].chose(text)
    counts["games"] += n
    return counts


# ------------------------------------------------------------------ check 2: twins


def with_sets(packed: str, change) -> str:
    sets = [s.split("|") for s in packed.split("]")]
    for s in sets:
        change(s)
    return "]".join("|".join(s) for s in sets)


def twins(kind: str, key: str, dex: ninjask.Dex) -> tuple[Game, Game]:
    """Two games that differ for the first player only in what it cannot see."""
    rng = random.Random(f"{kind} {key}")
    spec, ids = ninjask.load(FORMAT), ninjask.to_id
    seed = showdown_seed(f"{kind} {key}")
    mine = a_team(rng, ("spore", "sleeppowder", "hypnosis", "yawn") if kind == "sleep" else ())
    theirs = a_team(rng)
    other, safe = theirs, frozenset()
    if kind == "item":
        held = sorted(i for i in dex.supported_items() if not spec.items.get(i, {}).get("megaStone"))
        other = with_sets(theirs, lambda s: s.__setitem__(2, rng.choice(held)))
    elif kind == "ability":
        supported = set(dex.supported_abilities())

        def ability(s: list[str]) -> None:
            own = {ids(a) for a in spec.species[ids(s[1] or s[0])]["abilities"].values()}
            s[3] = rng.choice(sorted(own & supported - {ids(s[3])}) or ["noability"])

        other = with_sets(theirs, ability)
    elif kind == "imprison":
        mine, theirs, other = imprison_teams(rng)
        # The foe's first Pokémon uses only what both twins know.
        safe = frozenset(ids(m) for s in theirs.split("]") for m in s.split("|")[4].split(",")) & frozenset(
            ids(m) for s in other.split("]") for m in s.split("|")[4].split(",")
        )
    elif kind == "moves":
        generic = sorted(dex.generic_moves())
        safe = frozenset(ids(m) for s in theirs.split("]") for m in s.split("|")[4].split(",")[:2])

        def moves(s: list[str]) -> None:
            kept = s[4].split(",")[:2]
            new = [m for m in rng.sample(generic, 6) if m not in {ids(k) for k in kept}][:2]
            s[4] = ",".join(kept[::-1] + new)

        other = with_sets(theirs, moves)
    elif kind == "spread":
        # Other damage and order part the channels soon. So half of the pairs change only those at the back, and
        # half give each one HP more or less, which the percentages mostly hide.
        sets, back = theirs.split("]"), rng.random() < 0.5

        def spread(s: list[str]) -> None:
            points = [x or "0" for x in (s[6] or ",,,,,").split(",")]
            if not back:
                points[0] = str(int(points[0]) + (-1 if int(points[0]) else 1))
                s[6] = ",".join(points)
                return
            if "|".join(s) in sets[:2]:
                return
            rng.shuffle(points)
            s[5], s[6] = rng.choice(["Adamant", "Modest", "Jolly", "Timid", "Hardy"]), ",".join(points)

        other = with_sets(theirs, spread)
    elif kind == "illusion":
        # The fourth Pokémon is a Zoroark that looks like the last one brought. In the first game the real
        # Pokémon leads, in the second the Zoroark does, and the real one stays at the back.
        zoroark = next(s for s in ("zoroark", "zoroarkhisui") if s in dex.species_ids())
        sets = [s.split("|") for s in theirs.split("]")]
        sets = [s for s in sets if "zoroark" not in ids(s[1] or s[0])][:5]
        fox = list(sets[0])
        fox[0], fox[1], fox[2], fox[3], fox[7] = spec.species[zoroark]["name"], "", "", "illusion", ""
        sets[0][2] = ""
        sets.insert(3, fox)
        theirs = other = "]".join("|".join(s) for s in sets)
    a = Game((mine, theirs), seed, f"{kind} {key}", safe=safe)
    b = Game((mine, other), seed, f"{kind} {key}", safe=safe)
    b.orders = ("1234", {"back": "1256", "illusion": "4231"}.get(kind, "1234"))
    return a, b


def note(table: Table, k: int, channel, row: dict, truth: Truth, leak: str | None) -> tuple:
    """An entry: the player's channel so far, its buffers, the turn, what is hidden from it, what was planted."""
    hidden = json.dumps(truth.foe, sort_keys=True) + truth.foe_choice
    planted = plant(leak, row, truth) if leak else set()
    return channel.hexdigest(), row, table.batch.turn(table.slots[k]), hashlib.sha256(hidden.encode()).hexdigest(), planted


def record(table: Table, leak: str | None) -> None:
    """Play the games out and note every decision of the first player."""
    channel = [hashlib.sha256() for _ in table.games]
    while found := table.decisions():
        for k, s, row, new, _ in found:
            if s == 0:
                channel[k].update("\n".join(new).encode())
                table.games[k].entries.append(note(table, k, channel[k], row, table.truth(k, 0, ""), leak))
        table.choose([(k, s, text) for k, s, _, _, text in found])


def record_pending(table: Table, leak: str | None) -> None:
    """Note each decision of the first player twice: before and after the second player has chosen."""
    channel = [hashlib.sha256() for _ in table.games]
    while found := table.decisions():
        before = {}
        for k, s, row, new, _ in found:
            if s == 0:
                channel[k].update("\n".join(new).encode())
                before[k] = note(table, k, channel[k], row, table.truth(k, 0, ""), leak)
        picks = [(k, s, text) for k, s, _, _, text in found]
        first = [p for p in picks if p[1] == 1 and p[0] in before]
        if first:
            waiting = {k: text for (k, _, text), f in zip(first, table.choose(first)) if not f & 1}
            for slot, s, row in split(table.batch.observe()):
                k = table.of[slot]
                if s == 0 and k in waiting:
                    channel[k].update("\n".join(table.lines(k, 0)).encode())
                    after = note(table, k, channel[k], row, table.truth(k, 0, waiting[k]), leak)
                    table.games[k].entries.append((before[k], after))
        table.choose([p for p in picks if p not in first])


def compare(pairs: list[tuple[tuple, tuple]], name: str, counts: Counter, quiet: bool) -> None:
    """Entries of two games in turn, until the player's channels differ."""
    for (ca, ra, turn, ha, pa), (cb, rb, _, hb, pb) in pairs:
        if ca != cb:
            break
        counts["compared"] += 1
        counts["compared, hidden facts differ, after turn 1"] += turn > 1 and ha != hb
        if d := different(ra, rb):
            counts["different"] += 1
            counts[str(found_where(ra, rb, pa | pb))] += 1
            if counts["different"] <= 3 and not quiet:
                print(f"{name} turn {turn}: {d}", flush=True)


def sleep_changed(draws: list) -> list | None:
    """The draws with the first length of a sleep drawn otherwise (Champions: one of 2, 3, 3 turns)."""
    out = [list(step) for step in draws]
    for step in out:
        for i, (method, args, result) in enumerate(step):
            if method == "sample" and args[0] == "3":
                step[i] = (method, args, [*result[:-1], "1" if result[-1] == "0" else "0"])
                return out
    return None


CLASSES = ("item", "ability", "moves", "imprison", "spread", "back", "illusion", "sleep", "pending", "slot")


def twin_games(job: tuple[str, int, int, str | None]) -> Counter:
    kind, seed, n, leak = job
    dex, counts = ninjask.dex(FORMAT), Counter()
    pairs = [twins(kind, f"{seed} {g}", dex) for g in range(n)]
    if kind == "pending":
        record_pending(Table(dex, [a for a, _ in pairs]), leak)
        for a, _ in pairs:
            for entry in a.entries:
                compare([entry], a.policy, counts, leak is not None)
        counts["pairs"] += n
        return counts
    record(Table(dex, [a for a, _ in pairs]), leak)
    if kind == "sleep":
        for a, b in pairs:
            b.force = sleep_changed(a.draws)
        pairs = [(a, b) for a, b in pairs if b.force]
        if not pairs:
            return counts
    right = [b for _, b in pairs]
    if kind == "slot":
        # The same games in other slots, each used by another game before.
        table = Table(dex, [twins("slot", f"{seed} before {g}", dex)[0] for g in range(n)], [2 * g + 1 for g in range(n)][::-1])
        record(table, leak)
        table.games = right
        table.restart()
        record(table, leak)
    else:
        record(Table(dex, right), leak)
    for a, b in pairs:
        compare(list(zip(a.entries, b.entries)), a.policy, counts, leak is not None)
    counts["pairs"] += len(pairs)
    return counts


# ------------------------------------------------------------------ the runs


def verdict(what: str, found: Counter) -> bool:
    """A planted leak counts only when it shows in the numbers it was planted in, and nothing shows elsewhere."""
    good = found["found"] > 0 and found["elsewhere"] == 0
    print(f"{what}:", f"found {found['found']} times, elsewhere {found['elsewhere']}", "" if good else "NOT FOUND FOR ITS OWN REASON", flush=True)
    return good


def run_channel(pool: ProcessPoolExecutor, games: int) -> bool:
    size = 50
    total = sum(pool.map(channel_games, [(s, size, None) for s in range(-(-games // size))]), Counter())
    print("channel:", dict(total), flush=True)
    ok = total["different"] == 0 and total["decisions"] >= CHANNEL_DECISIONS_PER_GAME * games
    if total["effects unknown to encode.rs"]:
        print("an effect has no number in encode::VOLATILES")
        ok = False
    for what, least in (("refused", REFUSALS), ("trapped", TRAPPED), ("maybe trapped", MAYBE_TRAPPED)):
        if total[what] * 1000 < least * games:
            print(f"{what}: NOT TESTED (below the floor of {least} in 1,000 games)")
            ok = False
    for leak, found in zip(LEAKS, pool.map(channel_games, [(10_000, LEAK_GAMES, x) for x in LEAKS])):
        ok &= verdict(f"planted {leak!r}", found)
    return ok


def run_twins(pool: ProcessPoolExecutor, workers: int, classes: tuple[str, ...]) -> bool:
    ok = True
    for kind in classes:
        # The same facts in another slot: nothing hidden differs, so every compared decision counts.
        floor = "compared" if kind == "slot" else "compared, hidden facts differ, after turn 1"
        total, size, seed = Counter(), 25, 0
        while total[floor] < TWIN_DECISIONS and seed * size < MAX_PAIRS:
            total += sum(pool.map(twin_games, [(kind, seed + w, size, None) for w in range(workers)]), Counter())
            seed += workers
        enough = total[floor] >= TWIN_DECISIONS
        print(f"twins {kind}:", dict(total), "" if enough else "NOT TESTED (below the floor)", flush=True)
        ok &= enough and total["different"] == 0
    for leak, (_, kind) in LEAKS.items():
        if kind in classes:
            found = sum(pool.map(twin_games, [(kind, 10_000 + w, LEAK_GAMES, leak) for w in range(workers)]), Counter())
            ok &= verdict(f"planted {leak!r} in twins {kind}", found)
    return ok


def digest(games: int) -> str:
    """Every buffer of `games` games played by index, in the batch's own order."""
    dex, rng, h = ninjask.dex(FORMAT), random.Random("digest"), hashlib.sha256()
    teams = [a_team(rng) for _ in range(40)]
    batch = ninjask.Batch(dex, games)
    a, b = [rng.choice(teams) for _ in range(games)], [rng.choice(teams) for _ in range(games)]
    batch.reset_many(list(range(games)), a, b, [showdown_seed(f"digest {g}") for g in range(games)])
    while (o := batch.observe())["n"]:
        for f in ("who", "offsets", *FIELDS):
            h.update(o[f])
        off = np.frombuffer(o["offsets"], np.uint32).tolist()
        flags = batch.step([rng.randrange(y - x) for x, y in zip(off, off[1:])])
        assert not any(f & 4 for f in flags), "a listed choice was invalid"
        h.update(flags)
    return h.hexdigest()


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("check", choices=("channel", "twins", "digest"))
    p.add_argument("--games", type=int, default=10_000)
    p.add_argument("--workers", type=int, default=4)
    p.add_argument("--classes", default=",".join(CLASSES))
    args = p.parse_args()
    if args.check == "digest":
        print(digest(args.games))
        return
    # The processes share the processors; each batch runs in one thread.
    os.environ.setdefault("RAYON_NUM_THREADS", "1")
    with ProcessPoolExecutor(args.workers) as pool:
        if args.check == "channel":
            ok = run_channel(pool, args.games)
        else:
            ok = run_twins(pool, args.workers, tuple(args.classes.split(",")))
    print("OK" if ok else "FAILED")
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
