"""Speed of two builds of the engine on one machine, interleaved.

    python3 scripts/compare_speed.py --base ../base --head . --dex D.json --teams T.txt [--repeats 5] [--battles 1024]

For 1, 2 and 4 threads: the decisions a second of `batch_bench` (every decision observed, Showdown seeds), base and head in
turn. `processes` is the same work in that many separate one-thread processes, added up: what the machine gives without any
sharing, so threads are compared with it and not with the ideal. `engine` is `bench`: the battle alone, log off and on.
Each cell is the median with the lowest and highest run. With `--preload LIB`, a second table compares the head with itself
under another memory allocator, loaded from that library.
"""

import argparse
import os
import re
import statistics
import subprocess


def start(command: list[str], threads: int, preload: str | None = None) -> subprocess.Popen[str]:
    env = {**os.environ, "RAYON_NUM_THREADS": str(threads)}
    if preload:
        env["LD_PRELOAD"] = preload
    return subprocess.Popen(command, env=env, stdout=subprocess.PIPE, text=True)


def rate(process: subprocess.Popen[str], unit: str) -> float:
    out, _ = process.communicate()
    found = re.search(rf"([\d.]+) {unit}/s", out)
    if process.returncode or not found:
        raise SystemExit(f"benchmark failed: {out}")
    return float(found.group(1))


def main() -> None:
    parser = argparse.ArgumentParser()
    for name in ("base", "head", "dex", "teams"):
        parser.add_argument(f"--{name}", required=True)
    parser.add_argument("--repeats", type=int, default=5)
    parser.add_argument("--battles", type=int, default=1024)
    parser.add_argument("--games", type=int, default=8000)
    parser.add_argument("--preload")
    a = parser.parse_args()
    runs: dict[tuple[str, str], list[float]] = {}

    def note(row: str, build: str, value: float) -> None:
        runs.setdefault((row, build), []).append(value)

    def command(build: str, example: str, *rest: str) -> list[str]:
        return [f"{getattr(a, build)}/target/release/examples/{example}", a.dex, a.teams, *rest]

    for _ in range(a.repeats):
        for threads in (1, 2, 4):
            for build in ("base", "head"):
                line = command(build, "batch_bench", str(a.battles), str(a.games * threads), "showdown")
                note(f"batch, {threads} threads", build, rate(start(line, threads), "decisions"))
        for count in (2, 4):
            for build in ("base", "head"):
                line = command(build, "batch_bench", str(a.battles // count), str(a.games), "showdown")
                group = [start(line, 1) for _ in range(count)]
                note(f"batch, {count} processes", build, sum(rate(p, "decisions") for p in group))
        for log in ((), ("--log",)):
            for build in ("base", "head"):
                row = f"engine alone, log {'on' if log else 'off'} (games)"
                note(row, build, rate(start(command(build, "bench", "15000", *log), 1), "games"))

    table(runs, "base", "head")
    if not a.preload:
        return
    for _ in range(a.repeats):
        for threads in (1, 2, 4):
            for build, library in (("head", None), ("allocator", a.preload)):
                line = command("head", "batch_bench", str(a.battles), str(a.games * threads), "showdown")
                note(f"allocator, {threads} threads", build, rate(start(line, threads, library), "decisions"))
    print()
    table({key: values for key, values in runs.items() if key[0].startswith("allocator")}, "head", "allocator")


def table(runs: dict[tuple[str, str], list[float]], before: str, after: str) -> None:
    print(f"| per second | {before} | {after} | {after} / {before} |\n|---|---|---|---|")
    for row in dict.fromkeys(row for row, _ in runs):
        cells = [runs[row, build] for build in (before, after)]
        shown = [f"{statistics.median(c):,.0f} ({min(c):,.0f} to {max(c):,.0f})" for c in cells]
        pairs = [h / b for b, h in zip(*cells, strict=True)]
        print(f"| {row} | {shown[0]} | {shown[1]} | {statistics.median(pairs):.2f} ({min(pairs):.2f} to {max(pairs):.2f}) |")


if __name__ == "__main__":
    main()
