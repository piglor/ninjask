"""The damage rows in which two builds differ, and what they have in common.

    python scripts/compare_damage_rows.py BASE HEAD

BASE and HEAD name what `damage_rows_bench ... digest OUT` wrote for the same games (OUT.bin, OUT.txt). Every row that
differs must be one the base had no number for, of a pair in which somebody has a status and an ability that sets a
weather or a terrain when it comes in stands on one of its two places; anything else fails.
"""

from __future__ import annotations

import collections
import sys

import numpy as np

SETS_A_FIELD = {"drought", "drizzle", "sandstream", "snowwarning", "electricsurge", "grassysurge", "psychicsurge", "mistysurge"}
OWN_ROWS = 32


def places(row: int) -> tuple[int, int, str]:
    """Attacker and target of a row, among own 0 and 1 and foes 2 and 3, and what kind of row it is."""
    if row < OWN_ROWS:
        rest, mega = divmod(row, 2)
        rest, foe = divmod(rest, 2)
        return rest // 4, 2 + foe, "own, evolving" if mega else "own"
    rest, own = divmod(row - OWN_ROWS, 2)
    return 2 + rest // 4, own, "foe"


def main() -> int:
    base_name, head_name = sys.argv[1:3]
    with open(base_name + ".txt", encoding="utf-8") as f, open(head_name + ".txt", encoding="utf-8") as g:
        field = f.readlines()
        assert field == g.readlines(), "the two builds did not play the same games"
    base, head = (np.memmap(name + ".bin", np.int32, "r").reshape(len(field), -1, 5) for name in (base_name, head_name))
    found: collections.Counter = collections.Counter()
    other = []
    rows = 0
    for at in range(0, len(field), 20_000):
        a, b = np.asarray(base[at : at + 20_000]), np.asarray(head[at : at + 20_000])
        rows += int((b[..., 0] != 0).sum())
        for k, row in np.argwhere((a != b).any(-1)):
            attacker, target, kind = places(int(row))
            *mons, now = field[at + k].rstrip("\n").split("|")
            pair = [mons[attacker].split(","), mons[target].split(",")]
            name = f"{kind}: {' '.join(pair[0])} on {' '.join(pair[1])}, {now}"
            ill = any(status for _, _, status in pair)
            sets = any(ability in SETS_A_FIELD for _, ability, _ in pair) or kind == "own, evolving"
            if a[k, row, 0] == 2 and b[k, row, 0] == 1 and ill and sets:
                found[name] += 1
            else:
                other.append(f"{name}: {a[k, row].tolist()} -> {b[k, row].tolist()}")
    print(f"{len(field)} decisions, {rows} rows: {sum(found.values())} have a number the base lacked, {len(other)} differ otherwise")
    for name, n in found.most_common(40):
        print(f"  {n} {name}")
    print("\n".join(other[:60]))
    return 1 if other else 0


if __name__ == "__main__":
    sys.exit(main())
