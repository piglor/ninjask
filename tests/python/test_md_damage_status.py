"""The damage numbers of a Pokémon whose status a weather or a terrain would prevent, against the pinned Showdown.

A Pokémon that fell asleep stays asleep when Electric Terrain comes up, and Mega Raichu X brings the terrain when it evolves.
The numbers are worked out on a battle of their own, in which the ability sets its field again: it must not keep the status
from being declared, whoever attacks. refsim/status_damage.js plays every such ability of Regulation M-D with every status,
on either side and in either order, with the ability kept, suppressed or replaced afterwards, and says what Showdown's own damage is.
"""

from __future__ import annotations

import collections
import gzip
import json
import subprocess

import pytest

ninjask = pytest.importorskip("ninjask")
np = pytest.importorskip("numpy")

from ninjask.paths import ENGINE_ROOT, REFSIM_DIR, SHOWDOWN_DIR, node_env  # noqa: E402

FORMAT = "gen9championsvgc2026regmd"
PPM = 1_000_000
OWN = (2, 4, 2, 2, 5)
FOE = (2, 4, 2, 5)

pytestmark = pytest.mark.skipif(
    not (SHOWDOWN_DIR / "dist").exists(),
    reason="Pokémon Showdown not built (scripts/setup_showdown.sh)",
)


def row(rolls: list[int], hp: int) -> list[int]:
    dealt = [min(r, hp) for r in rolls]
    return [1, sum(dealt) * PPM // (hp * 16), max(dealt) * PPM // hp, min(dealt) * PPM // hp, sum(r >= hp for r in rolls)]


def numbers(maker, dex, case: dict, seat: int):
    tracker = ninjask.Tracker(dex, f"p{seat + 1}")
    for event in case["events"][seat]:
        tracker.feed(event["lines"])
        tracker.feed_request(event["request"])
    flat = np.frombuffer(maker.encode(tracker, case["teams"][seat]), np.int32)
    size = int(np.prod(OWN))
    return flat[:size].reshape(OWN), flat[size:].reshape(FOE)


@pytest.fixture(scope="module")
def world():
    with gzip.open(ENGINE_ROOT / "tests/fixtures/damage/rows.jsonl.gz", "rt", encoding="utf-8") as f:
        typical = {**json.loads(f.readline())["typical"], "foe_moves": True}
    dex = ninjask.dex(FORMAT)
    species = json.dumps([s["name"] for s in ninjask.load(FORMAT).raw["species"]])
    out = subprocess.run(
        ["node", str(REFSIM_DIR / "status_damage.js"), FORMAT, json.dumps(typical)],
        input=species,
        capture_output=True,
        text=True,
        env=node_env(),
        check=False,
    )
    assert out.returncode == 0, out.stderr[-3000:]
    return dex, json.dumps(typical), [json.loads(line) for line in out.stdout.splitlines()]


def test_a_status_has_its_numbers_whatever_an_ability_set(world):
    dex, typical, cases = world
    counts: collections.Counter = collections.Counter()
    wrong: collections.Counter = collections.Counter()
    shown: list[str] = []
    # In the other order too: no number depends on what was asked before.
    for name, order in (("", cases), ("asked backwards: ", cases[::-1])):
        maker = ninjask.DamageRows(dex, typical)
        for case in order:
            for seat in (0, 1):
                own, foe = numbers(maker, dex, case, seat)
                me, other = case["truth"][seat], case["truth"][1 - seat]
                pairs = [("own", own[0, k, 0, 0], row(r, other["hp"])) for k, r in enumerate(me["rolls"])]
                pairs += [("foe", foe[0, k, 0], row(r, me["hp"])) for k, r in enumerate(other["rolls"])]
                pairs += [("evolving", own[0, k, 0, 1], row(r, other["hp"])) for k, r in enumerate(me.get("evolving", []))]
                for kind, got, want in pairs:
                    got = got.tolist()
                    counts[kind] += 1
                    # -1: something may save the target, so the rolls that take it out are not counted.
                    if got[:4] != want[:4] or got[4] not in (-1, want[4]):
                        what = "no number" if got[0] == 2 else "another number"
                        wrong[name + what, kind, case["setter"], case["victim"], case["status"], case["ability"]] += 1
                        shown.append(f"{case['setter']} {case['victim']} {case['status']} {case['order']} {case['field']} {case['ability']} p{seat + 1} {kind}: {got}, Showdown {want}")
    setters = {c["setter"] for c in cases}
    print(len(cases), "battles", dict(counts), sorted(setters))
    assert "Raichu-Mega-X" in setters and len(setters) > 10
    assert min(counts[k] for k in ("own", "foe", "evolving")) > 100
    assert not wrong, "\n".join([f"{sum(wrong.values())} of {sum(counts.values())} rows differ", *map(str, sorted(wrong.items())), *shown[:40]])
