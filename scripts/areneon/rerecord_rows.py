#!/usr/bin/env python3
"""Re-record recorded battles on the pinned Showdown, keeping what only the reference enumerator knows.

    NINJASK_SHOWDOWN=/path/to/pokemon-showdown python3 scripts/areneon/rerecord_rows.py \\
        tests/fixtures/areneon/battles.jsonl.gz OUT.jsonl.gz [--embed-draws | --draws-out OUT-draws.jsonl.gz]

Each row's seed, packed teams and submitted choices are played again with scenario.cjs; the row keeps its id, mix and
other fields, and takes the new channels, omniscient log, request hashes, refusals and draws. A request's `legal` list
(the candidates of the reference enumerator, which no tool here can produce) and any other field of it is carried over
from the old row for a request whose hash is unchanged, except for a switch request (`forceSwitch`): the rule that a Pokemon already queued to
switch in cannot be chosen again changes the candidates without changing the request text, so the list of a switch
request is made again by the engine (`engine_legal`; the candidates test then checks it against the recording of
Showdown's choices). That limit holds for any rule that changes legality and not the request: an equal hash does not
mean an equal list. A battle that has a request whose hash changed, or whose choices play differently
(a refusal appears or goes), is not written: it needs a new recording with the enumerator
(`record_battles.ts`); the ids left out are printed. Needs node and a built Showdown checkout at the pin.
"""
import argparse
import gzip
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent


def rows_of(path):
    return [json.loads(line) for line in gzip.open(path, "rt")]


def turns_and_winner(omniscient):
    turn = max((int(line.split("|")[2]) for line in omniscient if line.startswith("|turn|")), default=0)
    win = next((line.split("|", 2)[2] for line in omniscient if line.startswith("|win|")), None)
    return turn, win


def engine_legal(row, dex):
    """{(viewer, request_seq): {"choices": [...], "pending": [...]}} of every request of `row` that is a switch request,
    as the engine enumerates them while it plays the row's choices (the last request of each viewer's drain is the
    one pending, as in check_recorded.py)."""
    import ninjask

    names = ("p1", "p2")
    batch = ninjask.Batch(dex, 1, names=names, channels=True)
    if row.get("turn_limit"):
        batch.turn_limit = row["turn_limit"]
    batch.reset(0, row["packed"]["p1"], row["packed"]["p2"], row["seed"])
    seen, seq, out = {"p1": 0, "p2": 0}, {"p1": 0, "p2": 0}, {}

    def drain():
        for s, viewer in enumerate(names):
            new = batch.channel(0, viewer, seen[viewer])
            seen[viewer] += len(new)
            requests = [line for line in new if line.startswith("|request|")]
            if len(requests) > 1:
                raise ValueError(f"{viewer} got {len(requests)} requests from one choice: the candidates of the earlier ones cannot be read")
            for i, line in enumerate(requests):
                if '"forceSwitch"' in line:
                    got = batch.candidates(0, s)
                    out[(viewer, seq[viewer])] = {"choices": [c for c, p in got if not p], "pending": [c for c, p in got if p]}
                seq[viewer] += 1

    drain()
    for c in row["choices"]:
        batch.choose([(0, names.index(c["player"]), c["choice"])])
        drain()
    return out


def rerecord(old_rows, new_rows, traces, dex=None):
    out, left_out = [], []
    for old, new, trace in zip(old_rows, new_rows, traces):
        assert old["id"] == new["id"], (old["id"], new["id"])
        same_refusals = [("refused" in a) for a in old["choices"]] == [("refused" in b) for b in new["choices"]]
        requests, ok = {}, same_refusals
        for side in ("p1", "p2"):
            requests[side] = []
            if len(old["requests"][side]) != len(new["requests"][side]):
                ok = False
                continue
            for o, n in zip(old["requests"][side], new["requests"][side]):
                if o["request_hash"] != n["request_hash"]:
                    ok = False
                    continue
                requests[side].append({**o, **n})
        if not ok:
            left_out.append(old["id"])
            continue
        row = {**old, "choices": new["choices"], "channels": new["channels"], "omniscient": new["omniscient"], "requests": requests}
        if dex is not None:
            for (viewer, i), legal in engine_legal(row, dex).items():
                if "legal" in requests[viewer][i]:
                    requests[viewer][i]["legal"] = legal
        turn, win = turns_and_winner(new["omniscient"])
        if "turns" in old:
            row["turns"] = turn
        if "winner" in old and old["winner"] in ("p1", "p2"):
            row["winner"] = {"Player 1": "p1", "Player 2": "p2"}.get(win, old["winner"])
        out.append((row, trace))
    return out, left_out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("old")
    ap.add_argument("out")
    ap.add_argument("--embed-draws", action="store_true", help="put each write's draws in the row (battles.jsonl.gz)")
    ap.add_argument("--draws-out", help="write the draw traces here (gaps-draws.jsonl.gz)")
    args = ap.parse_args()
    old_rows = rows_of(args.old)
    with tempfile.TemporaryDirectory() as tmp:
        new_path, trace_path = Path(tmp) / "rows.jsonl.gz", Path(tmp) / "draws.jsonl.gz"
        done = subprocess.run(["node", str(HERE / "scenario.cjs"), args.old, str(new_path), str(trace_path)], capture_output=True, text=True)
        sys.stderr.write(done.stderr)
        if done.returncode:
            return done.returncode
        new_rows, traces = rows_of(new_path), rows_of(trace_path)
    import ninjask

    format_id = os.environ.get("NINJASK_FORMAT")
    if not format_id:
        sys.exit("set NINJASK_FORMAT to the format of the rows (the rows do not name it)")
    kept, left_out = rerecord(old_rows, new_rows, traces, ninjask.dex(format_id))
    with gzip.open(args.out, "wt") as f:
        for row, trace in kept:
            if args.embed_draws:
                row["draws"] = [w["draws"] for w in trace["writes"]]
            f.write(json.dumps(row, separators=(",", ":"), ensure_ascii=False) + "\n")
    if args.draws_out:
        with gzip.open(args.draws_out, "wt") as f:
            for (row, trace), old in zip(kept, [o for o in old_rows if o["id"] in {r["id"] for r, _ in kept}]):
                f.write(json.dumps({**({"index": old["index"]} if "index" in old else {}), **trace}, separators=(",", ":"), ensure_ascii=False) + "\n")
    print(f"{len(kept)} of {len(old_rows)} battles re-recorded; left out (need the reference enumerator): {', '.join(left_out) or 'none'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
