"""Make tests/fixtures/damage/rows.jsonl.gz from Areneon's reference of its damage rows.

    python scripts/areneon/build_damage_rows.py AREROOT REFERENCE OUT [EVERY]

REFERENCE is the directory `packages/showdown-bridge/scripts/native-rows-ref.ts --field-state` of an
Areneon checkout writes: the rows of `probe-damage/4`, asked of the pinned Showdown for every move
request of Areneon's committed synthetic battles. The first line of OUT is what a foe is taken to
have; each further line is one seat of one battle: its lines, its team, and its rows by the number
of the request's line. Of the many `search-fidelity` battles every EVERYth seat is kept.
"""

from __future__ import annotations

import gzip
import json
import re
import sys
from pathlib import Path

STATS = ("hp", "atk", "def", "spa", "spd", "spe")


def plain(name: str) -> str:
    return re.sub(r"[^A-Za-z0-9]", "", name)


def packed(team: list[dict]) -> str:
    """The team in Showdown's packed form, for the fields a synthetic team uses."""
    sets = []
    for s in team:
        points = ",".join(str(s["evs"][k] or "") for k in STATS)
        moves = ",".join(plain(m) for m in s["moves"])
        fields = [s["name"], plain(s["species"]), plain(s["item"]), plain(s["ability"]), moves]
        sets.append("|".join([*fields, s["nature"], points, s.get("gender", ""), "", "", str(s["level"]), ""]))
    return "]".join(sets)


def main() -> None:
    root, reference, out = map(Path, sys.argv[1:4])
    every = int(sys.argv[4]) if len(sys.argv) > 4 else 1
    active = json.loads((root / "config/regulation/active.json").read_text())["format_id"]
    records = [json.loads(p.read_text()) for p in sorted((root / "config/baselines").glob("damage-aware.v1*.json"))]
    record = next(r for r in records if r["format_id"] == active)
    mechanics = json.loads((root / f"config/mechanics/{record['format_id']}.json").read_text())
    assumed = record["assumed_set"]
    blockers = mechanics["ko_blockers"]
    typical = {
        "nature": assumed["nature"],
        "stat_points": [assumed["stat_points"][k] for k in STATS],
        "ability": assumed["ability"].split("_")[0],
        "item": assumed["item"].get("item"),
        "hp_rounding": record["hp_rounding"],
        "ko_blockers": {"items": blockers["items"], "abilities": blockers["abilities"]},
    }
    lines = [{"format": record["format_id"], "typical": typical}]
    files = sorted(reference.glob("*.json")) + sorted((reference / "forms").glob("*.json"))
    common = [p for p in files if p.name.startswith("search-fidelity") and p.parent == reference]
    files = sorted(set(files) - set(common[i] for i in range(len(common)) if i % every))
    for path in files:
        doc = json.loads(path.read_text())
        battle = doc if "lines" in doc else None
        if battle is None:
            whole = json.loads((root / doc["file"]).read_text())
            battle = {"lines": whole["channels"][doc["seat"]]["lines"], "team": whole["teams"][doc["seat"]]}
        rows = {}
        for entry in doc["records"]:
            if "value" in entry:
                rows[entry["index"]] = [
                    [r["slot"], r["move"], r["target"], int(r["mega"])]
                    + ([r["mean_ppm"], r["max_ppm"], r["min_ppm"], r["ohko_rolls"]] if r["kind"] == "computed" else [])
                    for r in entry["value"]["probe-damage/4"]["rows"]
                ]
        if rows:
            name = ("forms/" if "lines" in doc else "") + path.stem
            last = max(rows) + 1
            lines.append({"id": name, "seat": doc["seat"], "team": packed(battle["team"]), "lines": battle["lines"][:last], "rows": rows})
    text = "".join(json.dumps(line, separators=(",", ":"), ensure_ascii=False) + "\n" for line in lines)
    out.write_bytes(gzip.compress(text.encode(), 9, mtime=0))
    print(f"{len(lines) - 1} seats, {sum(len(r) for s in lines[1:] for r in s['rows'].values())} rows, {out.stat().st_size} bytes")


if __name__ == "__main__":
    main()
