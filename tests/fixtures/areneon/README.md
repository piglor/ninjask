# Fixtures recorded from the pinned Pokémon Showdown (Areneon's pin)

Test data for the batch seeds, the per-viewer channels, the candidate lists and
the draw log (`tests/python/test_n1_*.py`, `tests/n1_*.rs`). All of it is
synthetic: the teams are generated, the battles were played by random policies,
and nothing in it comes from a real player. The recordings, teams and choice
cases are the work of the Areneon project (the choice cases are Areneon's
golden corpus, which is CC0). The format export,
`dex-gen9championsvgc2026regmc-a2eddd7d.json`, is not CC0: it is data exported
from Pokémon Showdown (MIT, Copyright (c) 2011-2026 Guangcong Luo and other
contributors), under the notice in the repository's `NOTICE`.

The oracle is Pokémon Showdown at commit `a2eddd7d8df75e8b163cebbabb8d187a1c790d16`
(piglor/pokemon-showdown: upstream `71f3f3178`, the Regulation M-D data, plus the Revival Blessing fix;
format `gen9championsvgc2026regmc`), driven through its `BattleStream`, which is
what Areneon's training harness records.

The battles, `gaps` and the scenarios were played again on that pin with
`scripts/areneon/rerecord_rows.py` and `scripts/areneon/make_scenarios.py`. The nine battles whose requests changed at the
pin (`rl-2000-b:1274`, `pf-500-b:419`, `illusion-200:75`, `pf-500-a:232`, `rl-2000-a:1131`, `rl-2000-a:821`, `ua-500-a:132`,
`ua-500-b:440` and `illusion-200:149`) were recorded again with Areneon's runner and reference enumerator
(`scripts/areneon/rerecord_with_enumerator.ts`, the workflow `rerecord-fixtures.yml`, then `merge_rerecorded.py`): same
seed, teams and actors, so the choices follow the new requests. The golden choice corpus (`choices/*.json`) and
`choices-packed.json` are Areneon's capture at this pin, made by the same workflow with Areneon's tooling at the commit
named in `SOURCE.json`.

| File | What it is |
|---|---|
| `dex-gen9championsvgc2026regmc-a2eddd7d.json` | The format export of that pin, made with `refsim/export_format.js` (the data of the engine, plus `format.banner`, the lines Showdown writes around the start of a battle). |
| `battles.jsonl.gz` | 49 recorded battles, one JSON object per line: `seed`, the two packed teams, every submitted choice in order (`refused` is Showdown's error text for a refused choice), each player's channel as Showdown's stream delivered it (lines, `|request|` lines included, wall-clock `|t:|` lines dropped), the omniscient log, each player's requests (`request_seq`, `phase`, `request_hash`, and `legal`: the candidates the harness's enumerator lists, `choices` and `pending`, in its order), and `draws`: every call Showdown's battle made on its random source in each write, as `{method, args, result}` strings. The set covers refused choices, Mega Evolution, wait requests, forced switches, hidden traps and disables, Illusion, and each `|-hint|` Showdown prints that the engine's log needs to carry. |
| `choices/*.json` | The golden choice corpus of Areneon (one situation each: Team Preview, targets, Mega, forced switches, Revival Blessing, trapping, a locked move): the seed, the teams, the choices that reach it, the player, the request's hash and every candidate with the engine's verdict, in the harness's canonical order. |
| `choices-packed.json` | The teams of those cases in Showdown's packed form, made with Showdown's own `Teams.pack`. |
| `teams.txt` | The packed teams of `battles.jsonl.gz`, one per line, for tests that play fresh battles. |
| `scenarios.jsonl.gz`, `scenarios-draws.jsonl.gz` | 84 battles recorded from the pinned Showdown: 77 hand-built (one for each `|-hint|` line it prints in this format that a battle can reach (and controls that print none, the update-request key-order scenarios of #1533, and the scenarios of the engine's later fixes) and 7 whole battles the fuzz found (`cross-`, `mirror-`)): the rows have the format of `battles.jsonl.gz` and the draws are per write. `scripts/areneon/make_scenarios.py` makes them. |
| `gaps.jsonl.gz`, `gaps-draws.jsonl.gz` | Two recorded battles (`ua-500-a:152`, `illusion-200:149`) in which the engine's draws used to differ from Showdown's in the framing of a shuffle; regression tests now. |
| `SOURCE.json` | The Areneon commit and the SHA-256 of the reference enumerator, its request schema and the golden choice corpus the port follows (`tests/python/test_n1_source.py`). |

The battles were chosen from a corpus of 3,200 recorded with Areneon's runner
(random-legal, uniform-over-all-candidates and pending-first policies on
generated teams): all of the 10 with a refused choice, a few of each situation
named above, and the shortest of the plain ones. Battles with No Retreat and
Revival Blessing were left out when the engine's pin was behind the one these
were recorded at (the pin sync, #1531, closed that); the whole corpus of 3,200
agrees with the engine now (`docs/n1-seeds-channels-candidates.md`, "Evidence").
