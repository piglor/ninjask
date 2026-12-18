// Records again, on the pinned Showdown and with Areneon's reference enumerator, the battles that
// `rerecord_rows.py` leaves out (a request's hash changed at the pin, so the old candidate lists no longer hold).
// Each battle keeps its id, mix, seed and teams; Areneon's runner plays it again with the actors that played it first
// (the same run key, mix and index give the same seed and actor seeds), so the policy's choices follow the new requests.
//
//   AREONEON_ROOT=/path/to/areneon NINJASK_SHOWDOWN=/path/to/pokemon-showdown \
//       node scripts/areneon/rerecord_with_enumerator.ts OLD_ROWS.jsonl.gz OUT.jsonl.gz ID...
//
// OLD_ROWS holds the rows (the format of tests/fixtures/areneon/battles.jsonl.gz) of the ids to play again. OUT is a
// recording in the format of record_battles.ts (`omniscient_log`, `requests[].legal`). The run key of an id is the one
// the battle's seed was derived from: the script derives the seed again and stops on any id it does not reproduce.
// Needs Node 24 (type stripping); read-only on the Areneon checkout, whose Showdown checkout is the pinned one.
import { readFileSync, createWriteStream, readFileSync as read } from "node:fs";
import { gunzipSync, createGzip } from "node:zlib";
import { once } from "node:events";

const root = process.env.AREONEON_ROOT;
if (!root) throw new Error("set AREONEON_ROOT to a checkout of the Areneon monorepo");
const showdown = process.env.NINJASK_SHOWDOWN;
if (!showdown) throw new Error("set NINJASK_SHOWDOWN to the built Showdown checkout at the pin");
const pin = (process.env.NINJASK_EXPECTED_COMMIT || read(new URL("../../refsim/SHOWDOWN_COMMIT", import.meta.url), "utf8")).trim();
const [, , oldPath, outPath, ...ids] = process.argv;
if (!oldPath || !outPath || ids.length === 0) throw new Error("usage: OLD_ROWS.jsonl.gz OUT.jsonl.gz ID...");

const R = `${root}/packages`;
const bridge = await import(`${R}/showdown-bridge/src/index.ts`);
const sweep = await import(`${R}/team-dataset/src/reducer-sweep.ts`);

const RUN_KEYS: Record<string, string> = { "illusion-200": "ninjask-eval-illusion" };
const formatId = "gen9championsvgc2026regmc";
const engine = bridge.loadEngine(showdown, pin);

const old = new Map<string, any>();
for (const line of gunzipSync(readFileSync(oldPath)).toString().trim().split("\n")) {
  const row = JSON.parse(line);
  old.set(row.id, row);
}

const actorSeedOf = (s: { baseline_seed: number }) => ({ p1: s.baseline_seed, p2: (s.baseline_seed ^ 0x9e3779b9) >>> 0 });
const makeActors = (m: string, seeds: { p1: number; p2: number }) => {
  switch (m) {
    case "random-legal": return { p1: bridge.randomLegalActor(seeds.p1), p2: bridge.randomLegalActor(seeds.p2) };
    case "pending-first": return { p1: bridge.pendingFirstActor(seeds.p1), p2: bridge.pendingFirstActor(seeds.p2) };
    case "uniform-all": return { p1: sweep.uniformAllActor(seeds.p1), p2: sweep.uniformAllActor(seeds.p2) };
    default: throw new Error(`unknown mix ${m}`);
  }
};

const gz = createGzip({ level: 6 });
const sink = createWriteStream(outPath);
gz.pipe(sink);
for (const id of ids) {
  const row = old.get(id);
  if (!row) throw new Error(`${id} is not in ${oldPath}`);
  const [name, indexText] = id.split(":");
  const index = Number(indexText);
  const mix = row.mix as string;
  const runKey = RUN_KEYS[name] ?? "ninjask-eval-1";
  const streams = bridge.leagueGameStreams(`${runKey}/${mix}`, 1, index);
  if (streams.seed !== row.seed) throw new Error(`${id}: the seed of ${runKey}/${mix}/${index} is not the recorded one`);
  const teams = { p1: engine.sim.Teams.unpack(row.packed.p1), p2: engine.sim.Teams.unpack(row.packed.p2) };
  const packed = { p1: engine.sim.Teams.pack(teams.p1), p2: engine.sim.Teams.pack(teams.p2) };
  if (packed.p1 !== row.packed.p1 || packed.p2 !== row.packed.p2) throw new Error(`${id}: the teams do not pack back to the recorded ones`);
  const rec = await bridge.runBattle({ engine, formatId, seed: streams.seed, teams, actors: makeActors(mix, actorSeedOf(streams)), maxTurns: 100 });
  const requests = (p: "p1" | "p2") => rec.requests[p].map((r: any) => ({
    request_seq: r.request_seq, phase: r.phase, request_hash: r.request_hash, request: r.request,
    legal: r.legal === undefined ? null : { choices: r.legal.choices, pending: r.legal.pending },
  }));
  const line = {
    index, mix, seed: streams.seed, packed, turns: rec.turns, winner: rec.winner, forfeit: rec.forfeit ?? null,
    choices: rec.choices, requests: { p1: requests("p1"), p2: requests("p2") }, channels: rec.channels,
    omniscient_log: rec.omniscient_log, id,
  };
  if (!gz.write(`${JSON.stringify(line)}\n`)) await once(gz, "drain");
  console.error(`${id}: ${rec.turns} turns, winner ${rec.winner}, ${rec.choices.length} choices`);
}
gz.end();
await once(sink, "finish");
