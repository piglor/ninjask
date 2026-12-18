#!/usr/bin/env python3
"""Add the battles recorded again with the enumerator (rerecord_with_enumerator.ts) to the committed fixtures.

    python3 scripts/areneon/merge_rerecorded.py RECORDING.jsonl.gz DRAWS.jsonl.gz --gap ID

RECORDING and DRAWS are the recorder's output and record_draws.cjs's trace for it, in the same order. Every battle
of it goes to tests/fixtures/areneon/battles.jsonl.gz (the fixture row: draws per write embedded), except the one named
by --gap, which goes to gaps.jsonl.gz with its trace in gaps-draws.jsonl.gz (the format extract_rows.py writes). A row
of the same id already there is replaced.
"""
import argparse
import gzip
import json
from pathlib import Path

FIX = Path(__file__).resolve().parents[2] / "tests" / "fixtures" / "areneon"


def rows_of(path):
    with gzip.open(path, "rt") as f:
        return [json.loads(line) for line in f if line.strip()]


def write(path, rows):
    with gzip.open(path, "wt") as f:
        for r in rows:
            f.write(json.dumps(r, separators=(",", ":"), ensure_ascii=False) + "\n")


def put(path, new):
    old = [r for r in rows_of(path) if r["id"] not in {n["id"] for n in new}]
    write(path, old + new)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("recording")
    ap.add_argument("draws")
    ap.add_argument("--gap", action="append", default=[])
    a = ap.parse_args()
    recs, traces = rows_of(a.recording), rows_of(a.draws)
    assert len(recs) == len(traces)
    battles, gaps, gap_traces = [], [], []
    for r, t in zip(recs, traces):
        assert r["seed"] == t["seed"], r["id"]
        assert all("error" not in w for w in t["writes"]), r["id"]
        if r["id"] in a.gap:
            r["omniscient"] = r.pop("omniscient_log")
            r["record_ms"] = 0
            gaps.append(r)
            gap_traces.append({"index": r["index"], "id": r["id"], "seed": t["seed"], "writes": t["writes"]})
            continue
        battles.append({
            "id": r["id"], "mix": r["mix"], "seed": r["seed"], "packed": r["packed"], "turns": r["turns"], "winner": r["winner"],
            "choices": r["choices"], "channels": r["channels"], "omniscient": r["omniscient_log"],
            "requests": {s: [{k: q[k] for k in ("request_seq", "phase", "request_hash", "legal") if k in q} for q in r["requests"][s]] for s in ("p1", "p2")},
            "draws": [w["draws"] for w in t["writes"]],
        })
    if battles:
        put(FIX / "battles.jsonl.gz", battles)
    if gaps:
        put(FIX / "gaps.jsonl.gz", gaps)
        put(FIX / "gaps-draws.jsonl.gz", gap_traces)
    print(f"{len(battles)} battles, {len(gaps)} gap battles")


if __name__ == "__main__":
    main()
