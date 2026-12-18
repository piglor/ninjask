"""refsim/move_flag_scan.js: the fail-closed scan of an `onModifyMove` source for flags the export probe did not see."""
import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]


def scan(source, seen=()):
    code = "const {unseenMoveFlags} = require('./refsim/move_flag_scan.js');" \
           "process.stdout.write(JSON.stringify(unseenMoveFlags(JSON.parse(process.argv[1]), JSON.parse(process.argv[2]))))"
    out = subprocess.run(["node", "-e", code, json.dumps(source), json.dumps(list(seen))], cwd=ROOT, capture_output=True, text=True, check=True)
    return json.loads(out.stdout)


@pytest.mark.parametrize("source,seen,expected", [
    ("move.flags.bypasssub = 1;", [], ["bypasssub"]),
    ("move.flags.bypasssub = 1;", ["bypasssub"], []),
    ("move.flags['sound'] = 1;", [], ["sound"]),
    ('move.flags["sound"] = 1;', ["sound"], []),
    ("move.flags[k] = 1;", [], ["*"]),
    ("move.flags[`a${b}`] = 1;", [], ["*"]),
    ("move.flags[a + b] ||= 1;", [], ["*"]),
    ("move.flags ||= {};", [], ["*"]),
    ("move.flags ??= {};", [], ["*"]),
    ("move.flags &&= {};", [], ["*"]),
    ('move["flags"].x = 1;', [], ["*"]),
    ("move.flags = {a: 1};", [], ["*"]),
    ("Object.assign(move.flags, extra);", [], ["*"]),
    ("move.flags = {...move.flags, a: 1};", [], ["*"]),
    ("delete move.flags['contact'];", [], []),
    ("if (move.flags.contact) move.basePower = 1;", [], []),
])
def test_the_scan_reads_the_assigned_flags_and_fails_closed(source, seen, expected):
    assert scan(source, seen) == expected


def test_rerecord_rows_needs_the_format_named():
    env = {k: v for k, v in os.environ.items() if k != "NINJASK_FORMAT"}
    done = subprocess.run([sys.executable, str(ROOT / "scripts" / "areneon" / "rerecord_rows.py"), "missing.jsonl.gz", "out.jsonl.gz"],
                          cwd=ROOT, env=env, capture_output=True, text=True)
    assert done.returncode != 0 and "NINJASK_FORMAT" in done.stderr
