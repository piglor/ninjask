"""The damage numbers of a view against Areneon's, and of a batch against the view's.

    python scripts/check_damage_rows.py reference
    python scripts/check_damage_rows.py batch [--games N]

`reference`: tests/fixtures/damage/rows.jsonl.gz holds battles as one player saw them and the damage
rows Areneon makes for that player with the pinned Showdown (scripts/areneon/build_damage_rows.py).
Each battle's lines are fed to a `Tracker` and every row must be `DamageRows.encode`'s.

`batch`: random games; `Batch.observe`'s numbers must be those of each player's own channel, and a
second batch, whose foes have other hidden natures and points, must show the same numbers for as long
as the two games look the same.
"""

from __future__ import annotations

import argparse
import collections
import gzip
import json
import random
import sys
from pathlib import Path

import numpy as np

import ninjask

ROOT = Path(__file__).resolve().parent.parent
FIXTURE = ROOT / "tests/fixtures/damage/rows.jsonl.gz"
OWN = (2, 4, 2, 2, 5)
OWN_SIZE = int(np.prod(OWN))


def fixture() -> tuple[dict, list[dict]]:
    with gzip.open(FIXTURE, "rt", encoding="utf-8") as f:
        head, *seats = map(json.loads, f)
    return head, seats


# A Pokémon that fell asleep before its own Electric Terrain came. The reference evolves it first and then refuses the sleep,
# so it has no number; the rows have Showdown's own (tests/python/test_md_damage_status.py). By seat, how many.
ASLEEP_BEFORE_ITS_TERRAIN = {"asleep-in-terrain__battle.json.p1": 8, "asleep-in-terrain__battle.json.p2": 14}


def reference() -> int:
    head, seats = fixture()
    dex = ninjask.dex(head["format"])
    maker = ninjask.DamageRows(dex, json.dumps(head["typical"]))
    counts: collections.Counter = collections.Counter()
    wrong: list[str] = []
    before: collections.Counter = collections.Counter()
    for seat in seats:
        # The reference's assumptions leave an open team sheet out, so the tracker compared with it is not fed one.
        # The one that is fed it may answer otherwise: those rows are counted, and only a seat with a sheet has any.
        tracker, informed = (ninjask.Tracker(dex, seat["seat"]) for _ in range(2))
        sheets = any(line.startswith("|showteam|") for line in seat["lines"])
        for at, line in enumerate(seat["lines"]):
            if not line.startswith("|request|"):
                informed.feed([line])
                if not line.startswith("|showteam|"):
                    tracker.feed([line])
                continue
            text = line[len("|request|") :]
            if not text:
                continue
            tracker.feed_request(text)
            informed.feed_request(text)
            rows = seat["rows"].get(str(at))
            if rows is None:
                continue
            got = np.frombuffer(maker.encode(tracker, seat["team"]), np.int32)[:OWN_SIZE].reshape(OWN)
            shown = np.frombuffer(maker.encode(informed, seat["team"]), np.int32)[:OWN_SIZE].reshape(OWN)
            changed = int((shown != got).any(-1).sum())
            counts["changed by a sheet"] += changed
            if changed and not sheets:
                wrong.append(f"{seat['id']} line {at}: {changed} rows changed without a sheet")
            request = json.loads(text)
            for slot, move, target, mega, *numbers in rows:
                # A locked Pokemon's request lists its one move; the numbers stand at the move's own place.
                name = request["active"][slot]["moves"][move - 1]["id"]
                listed = request["side"]["pokemon"][slot]["moves"]
                if name not in listed:
                    counts["a move not its own"] += 1
                    continue
                want = [1, *(-1 if n is None else n for n in numbers)] if numbers else [2, 0, 0, 0, 0]
                have = got[slot, listed.index(name), target - 1, mega].tolist()
                counts["rows"] += 1
                counts["numbers" if numbers else "no number"] += 1
                if seat["id"] in ASLEEP_BEFORE_ITS_TERRAIN and want[0] == 2 and have[0] == 1:
                    before[seat["id"]] += 1
                elif have != want:
                    counts["different"] += 1
                    me = request["side"]["pokemon"][slot]
                    wrong.append(f"{seat['id']} line {at} {me['details']} {me['item']} {name} to {target} mega {mega}: {have}, reference {want}")
    counts["asleep before its terrain"] = before.total()
    if before != ASLEEP_BEFORE_ITS_TERRAIN:
        wrong.append(f"asleep before its terrain: {dict(before)}, expected {ASLEEP_BEFORE_ITS_TERRAIN}")
    print(dict(counts))
    for w in wrong[:60]:
        print(w)
    return 1 if wrong or not counts["rows"] else 0


def other_sets(team: str, rng: random.Random) -> str:
    """The packed team with other natures and points."""
    sets = []
    for s in team.split("]"):
        f = s.split("|")
        f[5] = rng.choice(["Adamant", "Modest", "Bold", "Calm", "Jolly"])
        points = [0] * 6
        points[rng.randrange(6)] = 32
        points[rng.randrange(6)] = 32
        f[6] = ",".join(map(str, points))
        sets.append("|".join(f))
    return "]".join(sets)


def batch(games: int) -> int:
    head, seats = fixture()
    dex = ninjask.dex(head["format"])
    typical = json.dumps({**head["typical"], "foe_moves": True})
    teams = sorted({s["team"] for s in seats})
    rng = random.Random(1)
    counts: collections.Counter = collections.Counter()
    for game in range(games):
        pair = [rng.choice(teams), rng.choice(teams)]
        twin = [pair[0], other_sets(pair[1], rng)]
        b = ninjask.Batch(dex, 2, channels=True, damage=typical)
        b.reset(0, *pair, game)
        b.reset(1, *twin, game)
        maker = ninjask.DamageRows(dex, typical)
        trackers = [[ninjask.Tracker(dex, s) for s in ("p1", "p2")] for _ in range(2)]
        read = [[0, 0], [0, 0]]
        alike = True
        while (o := b.observe())["n"]:
            who = np.frombuffer(o["who"], np.uint32).reshape(-1, 2)
            damage = np.frombuffer(o["damage"], np.int32).reshape(-1, ninjask.DAMAGE_LEN)
            offsets = np.frombuffer(o["offsets"], np.uint32)
            for k, (i, s) in enumerate(who):
                lines = b.channel(int(i), ("p1", "p2")[s], read[i][s])
                read[i][s] += len(lines)
                for line in lines:
                    if line.startswith("|request|"):
                        if line[9:]:
                            trackers[i][s].feed_request(line[9:])
                    else:
                        trackers[i][s].feed([line])
                team = (pair if i == 0 else twin)[s]
                if maker.encode(trackers[i][s], team) != damage[k].tobytes():
                    print(f"game {game} battle {i} side {s}: the batch's numbers are not the channel's")
                    counts["different"] += 1
                counts["decisions"] += 1
                counts["numbers"] += int((damage[k].reshape(-1, 5)[:, 0] == 1).sum())
            # The first player of both battles sees the same until their channels part.
            mine = [k for k, (i, s) in enumerate(who) if s == 0]
            alike = alike and b.channel(0, "p1", 0) == b.channel(1, "p1", 0)
            if alike and len(mine) == 2:
                counts["twin decisions"] += 1
                if not (damage[mine[0]] == damage[mine[1]]).all():
                    print(f"game {game}: a foe's hidden set shows in the numbers")
                    counts["different"] += 1
            draw = rng.random()
            b.step([int(draw * (offsets[k + 1] - offsets[k])) for k in range(len(who))])
    print(dict(counts))
    return 1 if counts["different"] or not counts["twin decisions"] else 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("what", choices=["reference", "batch"])
    parser.add_argument("--games", type=int, default=200)
    args = parser.parse_args()
    return reference() if args.what == "reference" else batch(args.games)


if __name__ == "__main__":
    sys.exit(main())
