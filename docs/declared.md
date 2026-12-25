# The declared-state layer (`ninjask::declared`)

The engine behind Areneon's mechanics probe interface (the Areneon fork, #1534). Areneon asks three questions about *declared* Pokémon
and an *absolute declared state*, never about a live battle:

- `damage`: two 16-roll vectors (no crit, crit), the crit rule, the defender's HP and the KO counts of one move;
- `speed_order`: the order of up to four declared actions (moves, switches, Mega Evolutions), as tie groups;
- `stats`: the six stats of one set.

Pokémon Showdown answers by building a scenario battle and reading its own values (about 1 to 2 ms a query). This layer answers
the same questions from this engine's calculators (`calc`, `action_speed`, `move_priority`), through a scenario battle it builds
and declares the way the reference does, in about 10 µs plus the caller's own work. **Showdown stays the oracle**: the layer is
admitted entity by entity by byte-equality with it (Areneon's differential harness), and anything it cannot answer exactly is an
abstention the caller routes to Showdown.

## What it does

1. **Sets** are registered once by number (`SetSpec`: names, Stat Points in Showdown's stat order, the format's level). The layer
   never judges a paste or a team: the caller's validator did.
2. **Scenario.** Two Pokémon a side. A damage query's partners have the species of the declared Pokémon and nothing else (no
   ability, no item), so a spread move has two foes and an ally ability cannot change the number. A speed query declares one or two
   Pokémon a side; a side with one starts a copy of it, fainted at once. The battle starts at once, with no Team Preview
   (`Battle::start_without_preview`), on Showdown's scenario seed (`sodium,0…0`), so an unset gender is drawn as it is there.
   Started scenarios are kept per set pair and cloned (about 7 µs).
3. **Declared state**, absolute, through the engine's own setters: Mega Evolution (`run_mega_evo`, with its ability's start effects),
   the ability in force when a damage query declares one (`ability`, `noability` for a suppressed one: written, so nothing it does on
   entering happens), HP, the major status (the `SetStatus` event and `AfterSetStatus`, type immunities ignored: an observed fact), the five stat
   stages, then the field (weather, terrain, Trick Room, the four side conditions: `set_weather`, `set_terrain`,
   `add_side_condition`, so a forme change a weather starts happens as in play), then the stages and items written again (a Mega's
   ability can lower a stage or consume an item; the item is put back silently).
4. **The move step.** The reference runs the engine's whole move step with only the accuracy step and the damage loop replaced. The layer
   does the same with the battle's own `Battle::use_move` (`probe_run`): every step before the hit (the move's changes to its user,
   `TryMove`, self-destruct, `onTry`, `onPrepareHit`, `TryHit`, the immunities) and after it (crash damage, Magician) is the code a
   battle plays. The hit loop runs up to its damage, which is read for each roll, without and with a crit
   (`Battle::damage_phases`, which `getDamage` also calls), and ends there. The two steps the loop runs before its damage are the move's
   own `onTryHit` (Brick Break, Psychic Fangs and Raging Bull end the screens) and `TryPrimaryHit` (a gem's boost). They run for a query
   with `"hit_steps": true`; without it they are left out and the damage is that of the declared state as it stands. A gem boosts one
   hit, so with one the count of two hits (`thko_no_crit`) is too high; `ohko_no_crit` is right. Any draw is the reference's `random_effect`.
   Two things stay beside the battle's path: a target that `ModifyMove` changes (Expanding Force in Psychic Terrain) is asked before the
   step, because the reference's random source gives that draw no Pokémon; and Power Herb's instant charge is an abstention.
5. **Classification.** `computed`, `unsupported` (`query_kind` for a status, multi-hit, fixed-damage or OHKO move or a move that stops
   before the hit; `random_effect` for any draw other than the roll and the crit; a position for a speed query), or an abstention.

## What it refuses

`Abstain { entity, why }`, with the entity named (`move:<id>`, `ability:<id>`, `item:<id>`, `state:<kind>`): a charge move
with a Power Herb, a target type the layer does not model, a state the engine refuses (a status an ability blocks, a second Mega a
side), an action that queues more than a move and a Mega Evolution (Focus Punch, Counter), a fractional priority (Stall), a
set the dex does not know, a weather or terrain the engine does not model. Every query struct refuses a field it does not know
(`deny_unknown_fields`), so a `history` block is refused as a frame, not read without it.

## Wire form and the process

`declared::wire::serve(prober, frame) -> response`: JSON requests `sets`, `blockers` (the mechanics config's KO blockers), `batch`
(a list of queries; the results in order), `check` (damage queries, each compared with the battle: see Tests) and `counts`. `ninjask-probe --dex EXPORT.json [--in PATH --out PATH]` serves `[u32
little-endian length][JSON]` frames on standard input and output, or on two named pipes the caller made. Python:
`ninjask.Prober(dex).serve(frame)`.

## Tests

`tests/declared.rs` reads `tests/fixtures/declared/cases.jsonl`: queries in the layer's form with the answer the pinned Showdown
probe gave them (written by Areneon's `packages/team-dataset/scripts/native-probe-cases.ts`, which refuses to write a case this
layer answers differently): the hand-worked damage fixtures, a case for every class of difference found, strides over the
interaction, move and speed sweeps and over the queries a feature builder issues, and queries the probe refuses (the layer must not
answer them). The same suite also checks that an answer does not depend on the kept starts or the order of a batch. Regenerate the file
only on a deliberate Showdown pin bump (`docs/repin.md`): the file names no pin itself, the cases do not change unless the engine does.

`Prober::check` compares the layer with the engine itself, without the reference: from one declared state it plays the move step with each
roll and crit forced and compares the damage dealt, whether the defender was reached, and whether anything was drawn.
A query without `hit_steps` leaves the hit loop's two steps before the damage out of that play as well, so for it the check cannot speak for
them: its answer differs from a battle where a move ends the screens or a gem is used.
`tests/declared_check.rs` runs it over the damage queries of the case files.

The check finds a difference between the layer and the battle, not one that both have. They share the move step, and `use_move` and
`prepare_move` run the handlers of a move, its user's ability and the field in the same order. An order that is wrong in both gives two equal
answers, and the check passes. Only a comparison with the pinned Showdown finds that: the recorded cases, the recorded battles, and Areneon's
comparison runs. So a clean check says that the layer answers as this engine plays, and nothing about whether the engine plays as Showdown does.

## The `queue_read` note of a `move_outcome` answer

Areneon's feature builder folds a branch's opposing switches only when the answer cannot depend on which later actions the branch
queued, which holds when no handler and no engine path read the action queue while the asked move's before-move event and move step
ran (the reference puts a `Proxy` on `battle.queue` after the branch is queued and notes any access: `observationOf(result).queue_read`).
The layer reports the same note, in a `queue_read` boolean next to a `move_outcome` result in the batch response (`wire::serve`;
`Prober::answer_observed` in Rust). It is absent when the reference leaves none: an abstention, another query kind, or a query decided
before the queue was set up (a tie of two actions, a draw while declaring). Every `computed` answer has one. An `unsupported` one has
it only if decided after the queue was set up (a draw on a passing path, more than the path limit), in the reference and here alike;
no case of the builder's corpus reaches that (all 2416 unsupported variants of its 7711 are decided before), so none is in the fixtures. It is the OR over every explored path, and it never changes
the result's bytes.

Nothing names a move or an item: the battle's queue is an `ActionQueue`, whose every access (read or write, `Deref` and `DerefMut`)
sets the note while a probe run watches it, so a handler or engine path added later is noted too. The watch starts after the branch's
actions are queued and stops when the move step has reached its accuracy step (or ended before it).

`tests/declared_queue_read.rs` asserts the note on every case of `outcome.jsonl` (551) and of `queue_read.jsonl` (the builder's queries
with the asked Pokémon holding a Zoom Lens: an accuracy-step read), taken from the pinned probe by Areneon's generator.
