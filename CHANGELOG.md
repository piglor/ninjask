# Changelog

## Unreleased

- **Damage numbers for a status that came before the field an ability sets** (Areneon #2054, found by a comparison of 1,000 games with Showdown). A Pokémon that fell asleep stays asleep when Mega Raichu X brings Electric Terrain, but the battle the numbers are worked out on evolved Raichu first and then refused the sleep, so a direction, or with Raichu itself asleep both, had "no number". A status is now declared with no weather and no terrain up, and the field of the view after it. `Prober` answers as before: its reference declares in the other order. `OBSERVATION_FORMAT` is 3. Test: `tests/python/test_md_damage_status.py`, every ability that sets a field with every status, against Showdown's own damage (`refsim/status_damage.js`).

- **`Batch.observe()` can give damage numbers** (Areneon #2054). `Batch(..., damage=TYPICAL_JSON)` fills the new `damage` buffer (`DAMAGE_LEN` int32 values, `src/damage_rows.rs`): what each move of one's own Pokémon on the field does to each foe there, with and without Mega Evolution, and, with `foe_moves`, what the foes' moves seen so far do to one's own. `DamageRows(dex, typical_json).encode(tracker, packed_team)` gives the same from a tracker. The numbers are the declared layer's, from what the player's tracker knows; where a foe has shown nothing, one typical set is assumed. Without the argument nothing is worked out. The rolls are kept by move, and for a band of HP, or for any HP where no ability, item or move asks for it (`tests/damage_rows_hp.rs` tries them all); one battle state answers both directions. `scripts/check_damage_rows.py` compares them with rows made with the pinned Showdown.

- **The batch is faster on every thread count** (Areneon #2054): on a 4-vCPU runner 1.5 times the decisions a second on one and two threads and 1.6 times on four, with the same battles and the same observation bytes. The log and the tracker allocate less, the listed choices are kept instead of written as text and read again, and the parts of an observation are joined in parallel. `.github/workflows/engine-speed.yml` compares two commits: a digest of every observation first, then the speed.

- **A tracker knows the ability that Trace copied on the Pokémon it came from too** (Areneon #2054, found by a difference in the damage numbers). `|-ability|X|Thick Fat|Trace|[from] ability: Trace|[of] Y` shows that Y has Thick Fat; only X's side was read. The `ids` of an observation hold it now, so `OBSERVATION_FORMAT`, new, is 2: a network must not be given observations of another format than it was trained on. Test: `tests/tracker_traced_ability.rs`.

- **Greninja-Bond and Rockruff-Dusk have one row in a tracker fed from the engine** (Areneon #2054). Showdown shows them as Greninja and Rockruff, in the preview lines and in the request. `Tracker::feed_engine` looked for their own names, so after team preview the player's own side held a fifth, nameless Pokémon, and `Batch.observe` showed it. `feed_request` was right.

- **`Batch.observe()` gives the rest of what a player knows** (Areneon #2054). The new `facts` buffer (`encode::facts`, `Tracker.encode_facts()`, `FACTS_LEN`) holds own stats and PP, effects on the Pokémon in each place, hazards, ages of weather, terrain and side conditions, the turn, the last move and what the request says of a trap. Everything comes from the tracker. `scripts/check_observation.py` proves that the observation is a function of the player's own channel and that leaks planted in it are found.

- **`Batch.observe()` says where each Pokémon stands** (Areneon #2054). The observation marked a Pokémon as active but not in which slot, and the team position a switch names was missing, so a model could not tell whom a choice moves, hits or brings in. The new `places` buffer (`encode::places`, `Tracker.encode_places()`, `PLACES_LEN`) holds both in the numbers the choices use; `obs`, `ids` and `actions` are unchanged. `Batch.step` now tells a choice refused for something hidden (bit 0) from an invalid one (bit 2), as `choose` does.

- **Magician after Dragon Darts takes an item from the second target only** (Areneon #1598, found by a difference in an aimed battle, Showdown `a2eddd7d`). `move.hitTargets` holds the targets for which the hit loop returns a result. When the darts hit two Pokémon, the loop's list has no entry for the first. The engine kept both, so Magician took the first one's item. Legal teams reach it: Delphox passes Magician to Dragapult by Skill Swap. Tests: two scripted battles in `tests/python/test_md_replay.py`, one of them a control.

- **Emergency Exit counts what its holder healed between two hits** (Areneon #1598, found by reading what can change between the hits of one move, Showdown `a2eddd7d`). After a damaging move the ability compares the HP now with the HP before, and Showdown takes for the latter the HP that the last damage of the turn left (`hurtThisTurn`) plus the damage of the move. The engine took the HP at the start of the move. They differ when the holder was at half its HP or less and healed between two hits: Rock Blast uses up a Charti Berry, Symbiosis passes a Sitrus Berry, and Golisopod must leave after the last hit. The engine kept it in, so the choices of the turn differed. Legal teams reach it. Tests: two scripted battles in `tests/python/test_md_replay.py`, one of them a control.

- **Each hit of Poltergeist names the item the target holds then, also when that is none** (Areneon #1598, found by a difference in an aimed battle, Showdown `a2eddd7d`). Its `onTryHit` runs at every hit, and Parental Bond makes it hit twice. When the target eats a berry between the hits, Showdown writes the second line with an empty item name; the engine wrote no line. No other line, draw or number of the battle changes. Legal teams reach it: Skill Swap passes Parental Bond from Kangaskhan-Mega to a user of Poltergeist. Tests: three scripted battles in `tests/python/test_md_replay.py`, one of them a control.

- **A fainted Pokémon's queued Grassy Glide ignores its ability and item** (Areneon #1598, found by a difference in a random battle with moved abilities, Showdown `a2eddd7d`). The rest of the queue is sorted again after every action, and Grassy Glide's priority asks whether its user is on the ground. A fainted Pokémon is not active, so Levitate, an Iron Ball and an Air Balloon count no more (`ignoringAbility`, `ignoringItem`); the engine still counted them. The move never runs, but its priority decides whether it ties with the move of an equally fast Pokémon, and a tie draws, so all later draws moved by one. No Pokémon that learns Grassy Glide is known to reach this. Tests: two scripted battles in `tests/python/test_md_replay.py`.

- **A landing Future Sight names its user and the Pokémon it hits** (Areneon #1598, found by a difference in an aimed battle and by reading, Showdown `a2eddd7d`). `trySpreadMoveHit` with `notActive` sets the active Pokémon and the active target; the engine set neither. So a sandstorm raised a Rock type's Special Defense although the user had Mega Sol (Trace, Skill Swap), and when a Substitute took the hit, Unaware was asked of the last Pokémon that a move of the turn was aimed at. As in Showdown both now stay set until the next move, and they, like a Mold Breaker user, follow their Pokémon through a drag and Ally Switch. The calculator names its attacker as the active Pokémon, so a Mega Sol attacker's weather counts there.

- **Teatime asks each Pokémon the whole TryHit event** (Areneon #1598 and #1981, found by differences in two random battles with moved abilities, Showdown `a2eddd7d`). Its `onHitField` runs TryHit for every active Pokémon, as Perish Song's does. The engine asked only the abilities, with the printed type: Psychic Terrain did not keep a Teatime with Prankster from a grounded foe, and Motor Drive, Volt Absorb and Lightning Rod did not take an electrified one. The electrified case needs no moved ability. Both moves now share one function. Tests: three scripted battles in `tests/python/test_md_replay.py`, one of them a control (Quick Guard, which does not stop Teatime).

- **Blizzard asks the field's snow, not the weather its user sees** (Areneon #1598, found by a difference in an aimed battle, Showdown `a2eddd7d`). Hurricane and Thunder read the target's `effectiveWeather()`, which a user with Mega Sol makes sun; Blizzard's ModifyMove calls `field.isWeather`, which Mega Sol does not change. The engine asked the effective weather for all three, so a user that got Mega Sol by a swap drew accuracy for Blizzard in snow, where the move cannot miss. Tests: four scripted battles in `tests/python/test_md_replay.py`, two of them controls (Blizzard without Mega Sol, Thunder in rain with it); the fourth holds Aurora Veil, which asks the field too.

- **Long Reach takes away the contact that Shell Side Arm has just gained** (Areneon #1598, found by differences in aimed damage queries, Showdown `a2eddd7d`). `useMoveInner` runs a move's own ModifyMove handler first and then the event, in which the user's ability answers. A physical Shell Side Arm gains contact in its own handler, and Long Reach removes it again. The engine asked Long Reach first, in the battle and in the damage layer: Fluffy and Aura Guard halved the damage, and Rocky Helmet hurt the user. It needs a Long Reach passed on in battle (Skill Swap). Tests: two scripted battles in `tests/python/test_md_replay.py`, twelve recorded queries in `tests/declared_blocked_moves.rs`.

- **A thrown item's own reaction leaves the item that replaced it alone** (Areneon #1598, found by differences in aimed battles, Showdown `a2eddd7d`). Fling loses its item in the user's Update event, and Symbiosis can hand over another one there. The reaction of the thrown berry or Mental Herb was collected before and still runs, but `eatItem` and `useItem` refuse an item other than the one that calls them. The engine ate or used up the new item: a Focus Sash after a Sitrus Berry that Heal Block had kept, a Shuca Berry after a Mental Herb. Tests: two scripted battles in `tests/python/test_md_replay.py`.

- **An Air Balloon that was passed on during a hit still reports that it is gone** (Areneon #1598, found by a difference in a random battle, Showdown `a2eddd7d`). One spread move hits a holder of Weakness Policy and its ally with Symbiosis and Air Balloon: the policy is used up, Symbiosis passes the balloon on, and then the balloon's own reaction runs for the ally that no longer has it. `runEvent` asks a collected item handler only whether the holder ignores items now (Klutz, Magic Room). The engine asked whether it still held the balloon, so the `-enditem` line was missing, and so was the item-used event, in which the other holder's Symbiosis can hand the balloon back. Weakness Policy and Mirror Herb use up only their own item, so nothing happens there. Tests: five scripted battles in `tests/python/test_md_replay.py`.

- **Unaware leaves the Special Defense stages of an attacker** (Areneon #1598, found by a difference in an aimed battle, Showdown `a2eddd7d`). Under Wonder Room, Body Press uses its user's Special Defense stages. The target's Unaware ignores Attack, Defense and Special Attack only; the engine ignored these too. It concerns battles only: a damage query has no field for Wonder Room.

- **Fairy Lock's residual handler moves behind the side conditions once it has trapped** (Areneon #1598, found by a difference in an aimed battle, Showdown `a2eddd7d`). `runEvent` gives its state the field as target, which changes its subOrder from 2 to 5. Only the place of the tie between Quick Guard and Wide Guard in the sorted list moves, so no line of the battle changes.

- **A Curse that became a move at its user is sure to hit** (Areneon #1598, found by a difference in an aimed battle, Showdown `a2eddd7d`). Its user chose it as a Ghost and lost the type before it moved (Soak). `hitStepAccuracy` reads the target type that Curse's own ModifyMove left, and a status move at its user runs no Accuracy event; the engine read the base target and drew the order of two equally fast No Guard.

- **A move that is aimed again draws its target before the ModifyMove event** (Areneon #1598, found by a difference in an aimed battle, Showdown `a2eddd7d`). The engine let a Choice item add its volatile first, and with it the draw between two equally fast handlers (Insomnia and an ally's Sweet Veil). It concerns Curse at an ally and Expanding Force on Psychic Terrain; the two draws take one random number each, so no line of the battle changes.

- **A dragged-in Pokémon shares the SwitchIn event of the queued switch-ins** (Areneon #1598, found by a difference in an aimed battle, Showdown `a2eddd7d`). Round moves the next Round to the front of the queue, so it can run between a switch and its switch-in effects. When a Red Card then drags its user out, `runSwitch` takes the queued Pokémon along: one event, the faster first. The engine ran two, the dragged one first. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **Stench and a held King's Rock add one flinch chance to a Fling** (Areneon #1598, found by a difference in an aimed battle, Showdown `a2eddd7d`). Each adds its chance only to a move without a flinch; the thrown King's Rock then adds its own. The engine rolled three times. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **Handlers of an event are listed in Showdown's order** (Areneon #1598, found by differences in aimed battles and by reading, Showdown `a2eddd7d`). Showdown lists an event's handlers in a fixed order (the target's status, volatiles, ability and item; its side; its foes; the source; the conditions of the side and the field) and sorts by swapping, so the place of one handler decides, with the same draws, which of two equal others comes first. These lists were built in another order: AfterMoveSecondary (Berserk and Color Change after Red Card, Eject Button before the ability: another Red Card was used, another Kecleon changed color first), AfterMega (the first player's side before the evolving one), and, with no battle known that shows it, TryMove, Damage, BasePower, TryBoost and the shared `event_sort`. Tests: three scripted battles in `tests/python/test_md_replay.py`.

- **A Mega Evolution's Speed is asked before Focus Punch's target is drawn** (Areneon #1598, found by a difference in an aimed battle, Showdown `a2eddd7d`). `resolveAction` resolves the Mega Evolution of a move before its priority charge; with two equally fast Unaware holders out that Speed draws, and the engine made the two draws in the other order. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **A thawing move's freeze is in the ModifyMove sort** (Areneon #1598, found by a difference in an aimed battle, Showdown `a2eddd7d`). The freeze ends in the event itself, so its handler counts in the draw between Gravity and Wonder Room. The engine cured it first. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **Trick takes both items before it hands one over** (Areneon #1598, found by a difference in an aimed battle, Showdown `a2eddd7d`). A White Herb used at once by its new holder called Symbiosis of the user, which still held the herb in the engine and gave it a second time. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **The Hit event sorts its handlers** (Areneon #1598, found by a difference in a random battle, Showdown `a2eddd7d`). `runMoveEffects` ends with `runEvent('Hit')` for each target. Two volatiles of the target can answer it, equal in order, priority, speed and subOrder, so Showdown draws which comes first: Encore turns a chosen Focus Punch into the Spiky Shield of the turn before, and then the shield itself and every later move that passes it draw once. The engine applied the handlers by hand and drew nothing, so all later random numbers of the battle were moved by one draw. `Hit` is now one of the events sorted from the dex's tables, with Focus Punch, Beak Blast and the shields beside the target's ability; it runs also when the effects before it did nothing (Block at a trapped Pokémon), and not when a heal or a status move failed. A move at the whole team (Heal Bell) runs it on the first Pokémon of the side. Tests: seventeen recorded battles in `tests/python/test_md_replay.py`.

- **Of two locks, the older one decides the next move** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Instruct can start a Pokémon's rampage (Raging Fury) before its own move of the turn, Hyper Beam or Dig. Showdown asks the volatile that was added first, so the next request offers Raging Fury, and it is used. The engine asked for the recharge and the two-turn move first. Tests: two scripted battles in `tests/python/test_md_replay.py`.

- **A user knocked out by the target's reaction uses neither Magician nor Shell Bell** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Rocky Helmet or Rough Skin can knock the user out in the hit loop; it is off the field when AfterMoveSecondarySelf runs. The engine printed a Sticky Hold line for its Magician, and drew the order of Ripen and Liquid Ooze for its Shell Bell. Tests: two scripted battles in `tests/python/test_md_replay.py`.

- **Tailwind does not reach a Pokémon revived in its slot** (Areneon #1598, found by reading, Showdown `a2eddd7d`). It is not on the field until the next switch, so it has its plain Speed there. The engine doubled it, and two Future Sights landing in the same turn could change places. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **An event with nobody on the field asks no Pokémon** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Future Sight can land on a Pokémon revived in its slot this turn while its user has left the field; then `findEventHandlers` collects only the source's own `onSource` handlers and those of the field. The engine went on asking all others: draws between equally fast Unaware, No Guard or Aura holders and between two screens. Tests: two scripted battles in `tests/python/test_md_replay.py`.

- **A Pokémon that passed its switch request keeps its BeforeSwitchOut** (Areneon #1598, found by reading, Showdown `a2eddd7d`). `skipPursuit` stays until the Pokémon leaves. The engine cleared it when the same side was asked again for another Pokémon, and then ran a second Update, with its draws, when the first one left. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **Octolock ends when its user was revived in its slot** (Areneon #1598, found by reading, Showdown `a2eddd7d`). A Pokémon that Revival Blessing brought back in its slot is not on the field until the next switch; the engine still let its Octolock lower the target's stats that turn. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **Octolock lets go of its target when its user has fainted and nobody replaced it** (Areneon #1598, found by reading, Showdown `a2eddd7d`). The user can faint after Octolock's own residual step (Perish Song); with an empty bench its slot stays empty, and the engine still refused the target's switch. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **Every heal from another Pokémon sorts the TryHeal handlers** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Ripen of the healed Pokémon and Liquid Ooze of an equally fast source draw their order also where Liquid Ooze then does nothing: suppressed, or at Heal Pulse, Life Dew, Pollen Puff, Shell Bell and Teatime. The engine drew only when Liquid Ooze took the heal, and for a flung berry. Tests: six scripted battles in `tests/python/test_md_replay.py`.

- **Download draws nothing** (Areneon #1598, found by reading, Showdown `a2eddd7d`). It reads the unmodified stats, for which Showdown runs no ModifyBoost event; the engine drew up to four times when two equally fast Unaware holders were out. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **Damp stops Aftermath inside the Damage event** (Areneon #1598, found by reading, Showdown `a2eddd7d`). The engine left the event out when a Damp holder was there, and with it the draw between two equally fast Damp holders and the `-activate` line of an attacker with Magic Guard that is faster than the Damp holder. Tests: three scripted battles in `tests/python/test_md_replay.py`.

- **Magic Bounce takes its place among the other abilities of priority 1** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Magic Bounce, Sap Sipper and Overcoat go by the target's place. The engine sent the move back before it asked any other ability, so a Cotton Spore was bounced before the Sap Sipper or Overcoat of the Pokémon to the left had stopped it. Tests: three scripted battles in `tests/python/test_md_replay.py`.

- **Of Quick Guard and Wide Guard, the one used first answers** (Areneon #1598, found by reading, Showdown `a2eddd7d`). A spread move with raised priority meets both; the engine always named Wide Guard. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **Parting Shot into a suppressed Mirror Armor keeps its user in** (Areneon #1598, found by reading, Showdown `a2eddd7d`). With Attack and Special Attack at -6 no stat falls; only a Mirror Armor in force still lets the user switch. The engine asked the ability without Gastro Acid. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **A Wish into a slot whose Wish never comes prints its hint** (Areneon #1598, found by reading, Showdown `a2eddd7d`). The Wish of turn 256 is stuck; Showdown says so at every later one. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **Baton Pass leaves Counter and Mirror Coat behind, and Uproar prints its upkeep after Struggle** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Counter is taken over when its user is Encored into a Baton Pass that had failed; the extra handler then changes the draw of the residual order. Test: a scripted battle in `tests/python/test_md_replay.py`. No battle of the format was found that shows the Uproar line.

- **A guard drops the user's rampage that began or went on this turn** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Protect and its variants, Quick Guard and Wide Guard delete the `lockedmove` of the user they block while its duration is 2, without its end, so without the confusion. The engine kept the lock, so the next request offered one move and trapped the user. It takes a second move in the turn: Raging Fury repeated by Instruct, or a status move sent back by a rampaging Magic Bounce holder. Tests: seven scripted battles in `tests/python/test_md_replay.py`.

- **A Mega Stone gained during the battle gives no Mega Evolution** (Areneon #1598, found by reading, Showdown `a2eddd7d`). `canMegaEvo` is asked once, when the battle starts, and kept until one of the side evolves; the engine asked the item held now, so a Pokémon that took its own stone from another holder (Magician) was offered Mega Evolution. `Mon::mega_forme` keeps the answer, and the projection reads it back. A battle made from a player's view (`world.rs`) still reads the item it is seen with. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **A suppressed Shadow Tag, Receiver or Poison Heal still sorts** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Showdown collects the handlers with the ability a Pokémon has and skips a suppressed one (Gastro Acid) when it is run. The engine left these three out: a draw between two equally fast holders was missed (Shadow Tag in the trap step, Receiver with the Illusion of the ally that faints), or the shuffle of the others had another length (Poison Heal in the Damage event). Tests: four recorded battles in `tests/python/test_md_replay.py`.

- **Baneful Bunker's poison is stopped by Safeguard, also from an Infiltrator user** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Infiltrator marks the move in use (`move.infiltrates`); Baneful Bunker poisons with a fresh copy of itself, which has no mark. The engine asked for the user's ability. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **Quick Guard and Psychic Terrain read the priority the move started with** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Protean grounds a Flying user before the hit; the engine then gave its Grassy Glide the raised priority, and Quick Guard stopped it. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **Wide Guard reads the target type the move started with** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Expanding Force becomes a spread move in ModifyMove, for a grounded user in Psychic Terrain; Protean grounds a Flying user after that. The engine asked again, and Wide Guard stopped a move aimed at one Pokémon. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **Sparkling Aria cures burns by its own Sheer Force mark** (Areneon #1598, found by reading, Showdown `a2eddd7d`). A Receiver user that knocked out its Sheer Force ally has that ability only after the hit, so the burns are still cured. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **The ability that went through Protect keeps its name** (Areneon #1598, found in targeted campaign battle 31307, Showdown `a2eddd7d`). Showdown keeps the effect (`bypassProtect = this.effect`) and names it at every hit. The engine named the ability the user has at that hit, which Wandering Spirit had swapped away. Test: that battle in `tests/python/test_md_replay.py`.

- **The item of a Pokémon revived in its slot counts in the residual sort** (Areneon #1598, found in targeted campaign battle 42533, Showdown `a2eddd7d`). When Revival Blessing is the last action of the turn, the revived Pokémon is not back in yet when the residual step collects its handlers; its item is collected and skipped when it is run. The engine left it out, which misses the draw between two equally fast holders. Tests: two scripted battles in `tests/python/test_md_replay.py`.

- **Type immunity is asked at every hit of a move** (Areneon #1598, found in targeted campaign battle 53262, Showdown `a2eddd7d`). `getDamage` starts with `runImmunity`; the engine asked only in the immunity step before the hits. The answer changes when the first hit breaks the Disguise of a Mimikyu whose types a move had changed (Soak, Magic Powder): it is Ghost and Fairy again, and the second hit of a Normal, Fighting or Dragon move has no effect. The move then ends as in Showdown: no draws for that hit, `-fail` and `[still]` unless the move has a `self` part (an `-anim` line, as of a second Dragon Dart, is taken out instead), a hit count of 1, and neither `gotAttacked` nor AfterMoveSecondary for the target. What the move ignores (Scrappy) is still decided once per use. Tests: battle 53262 and six scripted battles in `tests/python/test_md_replay.py`.

- **The Immunity event is asked wherever Showdown asks it** (Areneon #1598, found by reading, Showdown `a2eddd7d`). An underground Pokémon with Magnet Rise holds two equal Immunity handlers, so each time the event runs it draws their order. The engine asked only at some of the places. Now every new volatile asks (in the one function that also runs TryAddVolatile), and so do a status, Yawn's own check, sandstorm damage and Rage Powder, unless the type already answers. Tests: seven scripted battles in `tests/python/test_md_replay.py`.

- **A berry thrown by a Liquid Ooze holder draws its order with Ripen** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Both answer the TryHeal event of the berry's heal. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **A Red Card or an Eject Button that its holder ignores still sorts** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Klutz and Magic Room stop the item when it is run, not when it is collected, so two equally fast holders draw. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **A repeated Gigaton Hammer** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Showdown marks it with a volatile: adding it runs the Immunity and TryAddVolatile sorts, and it does not come off a user with no HP left, so there is no hint then. Tests: two scripted battles in `tests/python/test_md_replay.py`.

- **Taunt ends once** (Areneon #1598, found by reading, Showdown `a2eddd7d`). When Mental Herb ended Taunt in the residual step, Taunt's own handler printed its end again. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **Sap Sipper and Soundproof answer a move aimed at their side by their current Speed** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Only Magic Bounce goes by the plain Speed stat there. Tests: two scripted battles in `tests/python/test_md_replay.py`.

- **The Accuracy event runs for the targets left after Flash Fire took a spread move** (Areneon #1598, found by reading, Showdown `a2eddd7d`). Flash Fire sets the shared move's accuracy to true; the engine then skipped the whole accuracy step of the other target, where Showdown still runs the Accuracy event, whose sort draws when two No Guard users are equally fast. Test: a scripted battle in `tests/python/test_md_replay.py`.

- **A forced switch no longer offers the Pokémon that the side's own waiting switch brings in** (Areneon #1859, found in targeted campaign battle 17975, Showdown `a2eddd7d`). Both Pokémon of a side switch in one turn; the first one in leaves again at once (Emergency Exit after Stealth Rock) while the partner's switch still waits. `Side.clearChoice` counts the waiting switch as chosen, so Showdown and the engine refuse its Pokémon ("can only switch in once"), but `candidates`, `legal_choices` and the choice sampler still listed it, because the request does not say it. They now leave it out and count the forced switches without it. `candidates_from_request_and_waiting` takes the slots; `candidates_from_request` is unchanged. A side's list is made from that side's own waiting switches only: the other side's change no list, no request and no channel (tested). Tests: `tests/python/test_waiting_switches.py`, and battle 17975 in `tests/python/test_md_replay.py`.

- **What a move's `onAfterHit` does for a user that its target's contact reaction has just knocked out** (Areneon #1598, found in targeted campaign battle 13539, Showdown `a2eddd7d`). The Champions mod runs `AfterHit` without looking at the user's HP. Two moves were wrong at 0 HP. Mortal Spin and Rapid Spin ended the user's Leech Seed and its partial trapping, where `removeVolatile` does nothing at 0 HP; the hazards on its side do go, and still did. Thief and Covet were skipped, where Showdown still runs the target's `onTakeItem` handlers (Sticky Hold announces itself, Unburden takes note) before `setItem` refuses. Ceaseless Edge, Stone Axe, Ice Spinner and Knock Off already agreed. Tests: four scripted battles and battle 13539 in `tests/python/test_md_replay.py`.

- **What `onModifyMove` fixes once per move use no longer changes between its hits** (Areneon #1598, found in campaign battle `fresh/uniform-all/219777`, Showdown `a2eddd7d`). Showdown runs ModifyMove once, before the hit loop; the engine asked four things again at every hit: Terrain Pulse's doubled power (Seed Sower starts Grassy Terrain between Parental Bond's hits), Weather Ball's (Sand Spit), Infiltrator against screens and substitutes, and the `bypasssub` of Champions Stalwart (Mummy or Wandering Spirit takes the ability after a contact multi-hit move's first hit). They are now written on the move's copy where ModifyMove runs (`Battle::fixed_on_modify_move`, `Move::infiltrates`), also in `calc`. A Future Sight hit asks for Infiltrator when it lands, as the condition does. Tests: five recorded battles and battle 219777 in `tests/python/test_md_replay.py` (`tests/fixtures/areneon/replays/`).

- **The declared layer's `damage` takes the ability in force** (Areneon #1598): a combatant's optional `ability` (an engine id, `noability` for a suppressed one) replaces the set's, or its Mega forme's, after the Evolution and before the status, as the pinned probe does it. It is written, not set through `set_ability`, so nothing the ability does on entering happens. A speed order or a move outcome that declares one is an abstention (`query:ability`). A query without the field is answered as before. `tests/declared_ability.rs` holds 27 answers recorded from the pinned probe.

- **The declared layer's `damage` judges a stopped move as the probe does** (Areneon #1598; 7 of 600,000 queries of the native probe campaign, and the only differences in 77,498 queries that cross every damaging move with every item, ability and Mega Evolution of its user). (A) Mega Kangaskhan's Fake Out in Psychic Terrain: the terrain stops the move before the damage loop, where the probe learns of Parental Bond's second hit, so the answer is 0; the layer looked at the number of hits first and answered `query_kind`. (B) A crash move (Axe Kick, High Jump Kick, Supercell Slam) that fails while its user holds a Focus Band: the crash damage asks the band, which draws, and the probe answers `random_effect`; the layer answered 0. A user that ignores its item draws nothing. Test `tests/declared_blocked_moves.rs`, fixture `cases_blocked_moves.jsonl` (recorded from the pinned probe).

- **Removed the real tournament teams** (Areneon #1542): `pools/` (766 Regulation M-C teams from the VGCPastes Repository, with their sheet IDs and verdicts), `scripts/build_vgcpastes_pool.py` and `refsim/pack_pastes.js` are deleted, with the VGCPastes entry of `NOTICE`. They are real players' teams with no licence, and this fork's rule is to carry none. The checks that read them run on the synthetic fixture teams (`tests/fixtures/areneon/teams.txt`) instead, and the manual workflow's `vgcpastes` pool is now `fixture`. The files stay in the repository's earlier commits (history is not rewritten) and in upstream. The recorded research results (`research/results/`) were measured on that pool and are kept as measured. Nothing in the engine, the Python package or the format exports changes.

- **Mirror Herb** (Areneon #1732; about 5% of the Regulation M-D training teams hold it, and the engine refused them, so those games were played on Showdown). Its `onFoeAfterBoost` keeps the positive entries of every boost a foe receives (after Contrary, Simple, capping and TryBoost, as `AfterBoost` sees them), summed per stat in the order Showdown first saw each stat, unless Opportunist or Mirror Herb caused it; the item state lives on the Pokémon (`Mon::item_state`, Showdown's `itemState`, new whenever the item changes: `Mon::set_item`, `useItem`, switching in; cleared by the item's `onEnd` on a switch-out or a faint). Once `ready`, its `onAnySwitchIn` (priority -3), `onAnyAfterMove`, `onAnyAfterMega` and `onResidual` (order 29, subOrder 8) call `useItem`: `-enditem`, then the copied boosts with the herb as the effect and the event's target as the source. Each handler joins its sort as an item (subOrder 8, after an ability's 7: Opportunist on the same Pokémon goes first), is skipped for a holder that ignores its item (Klutz, Magic Room) and, under `fieldEvent`, once another item replaced the herb. Opportunist shares the accumulation. The projection carries `itemState.ready` and the pending boosts (`itemState.mirrorBoosts`, added to `refsim/server.js` like `abilityState.oppBoosts`), and `from_projection` restores them. No item of Regulation M-D is unsupported now; the refusal of an unsupported item stays and is tested on a dex that marks Mirror Herb unsupported. Tests: `tests/python/test_md_items.py` (Mirror Herb against setup moves, Opportunist on both sides, Defiant, Competitive and Contrary against Intimidate, Spicy Extract, Swagger, Flatter, Weakness Policy, Adrenaline Orb, Speed Boost, Moody, Coaching, Simple and Contrary holders, Mega Evolution, Knock Off, Trick, Fling, Magic Room, Klutz, Psych Up, Baton Pass, Haze; an imported ready herb), `tests/md_items.rs`, `tests/item_refusal.rs`, and the `md-mirror-herb` part of the fidelity matrix (reference mode and pairs on the M-D export).

- **Baton Pass does not hand on Flash Fire's volatile** (Areneon #1732, found in search-fidelity battle `b189` of Regulation M-D, Showdown `a2eddd7d`): Flash Fire's condition is `noCopy` and the Champions mod inherits that, so a Pokémon that comes in by Baton Pass starts without it. The engine copied it, and in a format where the boost needs no ability (Reg M-C onward) the newcomer's Fire moves took x1.5: a Flareon (Guts) Baton Passed in from a Ninetales that had absorbed a Flamethrower had its Flamethrower in the sun boosted x1.5 more (58 of an Umbreon's 68 HP in Showdown, a knock-out in the engine), and the replay diverges in the state projection (`volatiles.flashfire`) right after the switch. `remove_no_copy_volatiles` now clears it. Test `tests/python/test_md_replay.py` replays the recorded battle (`tests/fixtures/areneon/replays/b189.json`: seed, packed teams and every choice) against Showdown after every input.

- **`Battle::settle_faints(side, mons)`: the scenario twin of Showdown's `mon.faint()`, `faintMessages()` and `endTurn()`** (Areneon #1748): a scenario builder that holds a team with Pokémon down (the own side of the trapping check, read from a request showing `0 fnt`) cannot reach the engine's faint step, which is crate-private. The new call sets each named Pokémon to 0 HP, queues it, runs `faint_messages`, and, unless the battle ended, `end_turn` (the turn rolls over and the move request is rebuilt). It adds no mechanic, an index outside the team is an error and changes nothing, and nothing in battle play calls it. Test `tests/settle_faints.rs`.

- **The declared layer's `damage` answers `query_kind` for a move whose ModifyMove changes its target type** (Areneon #1732): Expanding Force in Psychic Terrain with a grounded user (random regression corpus positions 10671, 10672, 10749 of the native probe campaign). The engine draws a new target right after ModifyMove, and the pinned probe's random source answers that draw with no Pokémon, so the move fails before TryMove and the damage loop and the probe answers `unsupported` (`query_kind`); the layer said `random_effect`. The check now sits before the TryMove draws and stops, and uses the engine's own target resolution (`getRandomTarget`), with no special case for the move.

- **A Future Sight hit starts from a fresh move** (Areneon #1732, found in campaign battle `fresh/pending-first/29402`, Showdown `a2eddd7d`): `futuremove`'s `onEnd` builds a new `Move` for the delayed hit, so nothing the turn's earlier moves left on the active move is on it. The engine kept the active move's hit data: after a Golurk's Unseen Fist Fire Punch broke through a Gliscor's Protect that turn, the Future Sight that landed on Gliscor at the end of the turn took the protect-break (a quarter of the damage, `|-ability|` naming the Future Sight user's ability, e.g. Levitate, and `|-zbroken|`). The hit now clears the protect-break targets, the hit target list, a thrown Fling item, Keen Eye's evasion mark, Snipe Shot's tracking and Round's doubling first, as `use_move` does for a move of its own. Four scenarios (Unseen Fist or not, the Future Sight user flying or protecting) in `tests/fixtures/areneon/scenarios.jsonl.gz`, recorded from the pinned Showdown.

- **Pin sync to Showdown `71f3f3178` (Regulation M-D), step 8: the fixtures and the fingerprint at the new pin.** The format export fixture is `dex-gen9championsvgc2026regmc-a2eddd7d.json`; the scenarios, the battles and `gaps` were played again on the pin (`scripts/areneon/rerecord_rows.py` plays recorded battles again and keeps the candidate lists of the reference enumerator for requests whose hash did not move); `examples/fingerprint` moves from `91fb64fa6e58900a` to `1d2b384e1a263774`. Two scenarios changed with Showdown: a Future Sight is only stuck from the 255th turn (it was the 253rd), and naming the Pokémon whose switch is still queued is refused ("can only switch in once"), where it used to fail with a hint. `supported_test_team` and `generic_test_team` draw species, learnsets and items from the format they are given (a Reg M-D team draws from Reg M-D data), bounded by what the engine supports, so a port widens the draw. A replay of Showdown's input log submits a locked Pokémon's logged `move <id>` as `move 1` (Showdown logs the choice as typed, and doubles refuses it without a target); `Greninja-Bond` and `Rockruff-Dusk` show as their base species in the details lines.

- **Pin sync to Showdown `71f3f3178` (Regulation M-D), step 1: the pin, the format and the record** (190 upstream commits since `27c735b6`). `refsim/SHOWDOWN_COMMIT` moves to `a2eddd7d8df75e8b163cebbabb8d187a1c790d16` (upstream `71f3f3178` plus the Revival Blessing fix) and the version to `0.4.1+areneon.1`; `gen9championsvgc2026regmd` is a bundled format (the Champions mod, no bans: Tatsugiri, Dondozo, the Regis and the other 32 species of the Champions v1.3.0 data are legal); `refsim/PROVENANCE.json` records the new exports. The behaviour changes of the Showdown diff are ported in the steps after this one, so the reference comparisons do not yet agree at this commit.

- **The items new to Regulation M-D** (Choice Band, Choice Specs, Assault Vest, Flame Orb, Toxic Orb, Weakness Policy, Adrenaline Orb). Choice Band and Choice Specs share Choice Scarf's lock (`is_choice`: the move lock, its end when the item goes or the move is gone, Struggle, switching) and chain x1.5 on `ModifyAtk` / `ModifySpA` with Light Ball. Assault Vest chains x1.5 on `ModifySpD` and its `onDisableMove` disables every status move but Me First, so the request, the legal choices and the all-disabled Struggle follow from the same check as Taunt's; its handler joins the `DisableMove` sort. Flame Orb and Toxic Orb are residual handlers (order 28, subOrder 3) that run `trySetStatus` with the orb as the effect (`-status|...|[from] item: Flame Orb`); a thrown orb (Fling) inflicts the same status. Weakness Policy's `onDamagingHit` uses the item when the hit's `typeMod` was above 0 (`ActiveMove::super_effective`, cleared with the hit data); Adrenaline Orb's `onAfterBoost` uses it when Intimidate reaches the holder unless its Speed is at +6 or the Attack drop was capped to 0; both boost through `useItem` (`-enditem`, then the boost with the item as the effect). The four new Mega Stones are data-driven (`MegaStone`) and `onTakeItem` is the existing species check. Mirror Herb stays unsupported (the caller plays such a team on Showdown). Tests: `tests/md_items.rs`, `tests/python/test_md_items.py` and `check_reference.py` and `check_pairs.py` on the M-D export in `ci.yml`.

- **The declared layer's `move_outcome` uses the move's dex priority for Quick Guard, Psychic Terrain and the priority-blocking abilities, and notes Zoom Lens's queue read before the sure-hit bypass** (Areneon #1656, #1539): 14 of 252,150 `move_outcome` items of the native-probe campaign (fork 0f453037, Showdown 27c735b6) differed. (A) The pinned probe builds the asked move fresh (`getActiveMove`), at its dex priority, so a Mega Banette's (Prankster) Encore or Swagger on a grounded target in Psychic Terrain passes (`passes / 1000000 / 1000000`); the layer's TryHit added Prankster's +1 and answered `fails` (10 queries; Quick Guard has the same shape, and so do Armor Tail, Dazzling and Queenly Majesty, whose `onFoeTryMove` tests `move.priority > 0.1` of the same fresh move: a Prankster Encore against Armor Tail or Queenly Majesty, probe-checked, in `outcome_probe_run_priority_block.jsonl`; a Quick Guard cannot be set up in a probe query). A `move_outcome` run now tests the dex priority there (`probe_priority`); battle play still tests the boosted one (`getActionSpeed` writes it into `action.move`), guarded by tests. (B) `hitStepAccuracy` runs `ModifyAccuracy` (Zoom Lens reads `queue.willMove`) before the bypass for Toxic from a Poison type, a move on the user and No Guard; `accuracy_value` returned at the bypass, so `queue_read` was false where the probe's is true (4 queries, the note only). The accuracy modifiers are now read first and the hit result is unchanged. Fixture `tests/fixtures/declared/outcome_probe_run.jsonl`, test `tests/declared_outcome_probe_run.rs`.
- **The declared layer's `move_outcome` does not run Revival Blessing's onTryHit** (Areneon #1638): 4 queries of 600,000 fresh ones of the train-v1 native-probe ledger (fork 10f88a12) differed: a side with no fainted teammate passes the pinned probe (`passes / 1000000 / 1000000`), which stops at the accuracy step before the move's own `onTryHit` (a fainted teammate to revive) in `spreadMoveHit`; the layer ran it earlier and answered `fails / 0 / 0`. A `move_outcome` run now skips it, as for Healing Wish; battle play is unchanged.
- **Revival Blessing's reviving Pokémon cannot pass** (Areneon #1636, found in campaign battle `fresh/pending-first/172218`; Showdown fix smogon/pokemon-showdown#12383 by P-Srikanthan plus a follow-up in piglor/pokemon-showdown). In a doubles forceSwitch request for a Revival Blessing user whose bench is all fainted, Showdown 7244fe8e counted only living bench Pokémon in `clearChoice` and so accepted `pass`: the `revivalblessing` slot condition then outlived the request, and when that Pokémon fainted the same turn `makeRequest('switch')` had nothing to choose and threw. In the real game a fainted ally must be chosen. The pin is now piglor/pokemon-showdown `27c735b6` (7244fe8e plus the fix: `Side.choosePass` refuses `pass` for a slot with a `revivalblessing` slot condition, "Can't pass: You need to choose a fainted Pokémon to revive", and `chooseSwitch` no longer clears `switchFlag` when the revive target is parsed, `Battle.runAction` clears it when the revival runs, so a choice that fails on its second half cannot leave the slot able to pass). `setup_showdown.sh` clones piglor/pokemon-showdown. The engine refuses `pass` in the same state (`choose_pass`), lists only the revives for a reviving slot (`slot_options`, `JointRule`, `candidates.rs`, `ninjask.choices`), and no longer reaches two reviving slots at once by play (the first reviver cannot pass its revival), so N0's `two-revivers.json` probe, fixture and tests are removed. The recorded battle `tests/fixtures/pin_sync/revival_blessing.json` now shows the refusal and the two accepted revives; one case of Areneon's golden choice corpus (`force-switch-revival-many`) loses its `pass, pass` candidate. No other recorded row changes: none of `battles`, `gaps` and `scenarios` reaches a reviving request, and the format export differs from the 7244fe8e one only in `showdownCommit`.

- **The declared layer's `move_outcome` does not run a move's own onTryHit** (Areneon #1539, #1612): Healing Wish's `onTryHit` (a Pokémon to switch in) runs in `spreadMoveHit`, after the accuracy step the pinned probe stops at, so a side with nobody to switch in passes there; the layer ran it before the accuracy step and answered `fails`. Revival Blessing's `onTryHit` has the same shape; it was left as it was until a test case existed (see the next entry).
- **The declared layer's `move_outcome` does not count the engine's target draw** (Areneon #1539, #1612): a move whose ModifyMove changes its target type (Expanding Force in Psychic Terrain) makes the engine draw a new target (`getRandomTarget`); the pinned probe answers that draw with the first candidate and does not count it, and a scripted source now does the same, so the query is answered (it was `random_effect`).
- **The declared layer's `move_outcome` result carries `queue_read`** (Areneon #1612): whether the action queue was accessed while the asked move's before-move event and move step ran, as the pinned probe notes it (`docs/declared.md`). The result's bytes are unchanged; the battle's queue is now an `ActionQueue` (a `VecDeque` that can note accesses).

Fork changes for a training harness (Areneon, ticket #1532): Showdown seeds in
`Batch`, per-player channels, candidates and the draw log. See
`docs/n1-seeds-channels-candidates.md`. Games play as before (the same draws
in the same order for every seed); logs gain `|-hint|` lines Showdown
prints (twelve of the seventeen places a Reg M-C battle can reach), so `examples/fingerprint` moves from `c826ee9bb327b2d8` to
`91fb64fa6e58900a` (logs +116 hint lines; the numbers drawn are equal, the draws entry gains 651
`sort` trace entries of the completed sorted lists).

The entries on the loader, `NINJASK_EXTENSION`, `PROVENANCE.json` schema 2 and the Revival Blessing fix are N0's hardening after the review of the pin sync (PR #3), merged into this branch.

### Fixed

- **TryHit handlers of a spread move run by priority across all targets** (Areneon #1539, found in campaign battle `fresh/pending-first/23226`). Showdown runs the abilities' `onTryHit` as one `runEvent('TryHit', targets, ...)`, sorted by `compareLeftToRightOrder` (`sim/battle.ts:425`): order, then priority (higher first), then the target's index. Sap Sipper and Magic Bounce set `onTryHitPriority: 1`; Telepathy sets none. A Petal Blizzard from a Pokémon whose ally has Telepathy against a foe with Sap Sipper therefore prints the foe's `|-ability|...|Sap Sipper|boost` and `|-boost|` lines before the ally's `|-activate|...|ability: Telepathy`. The engine ran the handlers target by target in target order (ally first). They now run in that sort order (the priority from the dex; the targets that remain keep their order). Recorded scenario `tryhit-priority-sapsipper-before-telepathy` (fails before the fix) and the control `tryhit-priority-telepathy-alone-control`. The error predates 4a98c973 (the loop is older than the probe-code PRs #26 and #27).

- **An Update runs the handlers its Pokémon had when it began** (#1620, found in Areneon's campaign battle `fresh/pending-first/75834`). `eachEvent('Update')` calls `runEvent('Update', pokemon)`, which collects the Pokémon's volatile, ability and item handlers once (`findEventHandlers`) and then runs them; `runEvent` skips an item or ability handler only when its holder ignores it (`ignoringItem`/`ignoringAbility`) and a Status handler whose status changed, nothing else. So an item or ability a Pokémon receives while its handlers run acts at the next Update: a Pinsir at or below half HP that Flings its Colbur Berry (the `fling` volatile's `onUpdate`, `data/moves.ts:5762-5770`) and is passed a Sitrus Berry by Symbiosis (`data/abilities.ts:4839-4853`) eats it only after the next move (Tearful Look in the scenario), not in the same pass. `run_update` now takes each Pokémon's ability and held item before its volatile handlers run and calls `ability_update` and `item_update` with them; a handler runs unless the holder ignores the item or ability now, and eats or uses what the Pokémon holds now (a snapshot item no longer held: `eatItem`/`useItem` fail without a log line or a draw, as in Showdown). The champions mod overrides none of these handlers. Recorded scenarios `fling-symbiosis-sitrus-after-tearfullook` and `fling-symbiosis-lum-after-tearfullook` (a cure berry passed to a poisoned flinger) and `trace-own-tempo-cure-next-update` (a seeking Trace copying Own Tempo while confused: Oblivious and Own Tempo were tested after the copy in the same pass, so the confusion ended before the other Trace holder's copy), each failing before the fix, with the controls `fling-symbiosis-full-hp-control` and `trace-own-tempo-unconfused-control`. Audited and equal before and after: a Trace copying Water Bubble, Thermal Exchange or an Insomnia-type cure (the cure is tested before Trace in the pass, so it comes at the next Update, as in Showdown; recorded and passing in an earlier revision of this change), Disguise (cannot be copied or replaced), and the Mental Herb and Leppa Berry arms, which share `item_update` with the Sitrus and cure-berry arms the Fling scenarios cover.

- **Rapid Spin and Mortal Spin run when their user fainted to the target's contact item** (#1620, found in Areneon's campaign battle `fresh/pending-first/135134`). The champions mod's `hitStepMoveHitLoop` (`data/mods/champions/scripts.ts:313, 409-415`) runs DamagingHit first and then `onAfterHit` with no `pokemon.hp` guard (the base `sim/battle-actions.ts:1118` has it, the mod removes it), and Rapid Spin's and Mortal Spin's `onAfterHit` (`data/moves.ts:14698`, `12323`) have none either: a user that fainted to Rocky Helmet still clears Stealth Rock and the other hazards (`|-sideend|...|[from] move: Rapid Spin|...`). The engine skipped it when the user had 0 HP. The substitute path keeps its guard (`onAfterSubDamage` tests `pokemon.hp`). Recorded scenario `rapidspin-user-faints-to-helmet` (fails before the fix) and the control `rapidspin-user-survives-control`. The other `onAfterHit` handlers were checked: Ceaseless Edge, Stone Axe, Ice Spinner and Knock Off already run without a user-HP guard on the AfterHit path (and guard `source.hp` on their `onAfterSubDamage`, as in Showdown); Thief and Covet's `onAfterHit` also has no guard, the engine skips it at 0 HP, which is unobservable (the take is undone by `setItem`'s `!this.hp` refusal, only Unburden's note differs on an item that stays).

- **Rattled does not trigger on an Intimidate drop capped to 0** (#1620, found in Areneon's campaign battle `fresh/uniform-all/125656`). Rattled's `onAfterBoost` tests `effect?.name === 'Intimidate' && boost.atk`, and the `boost` it receives is the table after `getCappedBoost` and TryBoost, so an Attack drop capped to 0 at -6 is falsy and Rattled stays quiet (the `|-unboost|...|atk|0` line is still printed). The engine tested that Attack was requested, which stays true after capping, and raised Speed. It now also requires the capped delta to be non-zero. Recorded scenario `rattled-intimidate-at-minus-6` (fails before the fix) and the control `rattled-intimidate-at-minus-4`. The other post-boost handlers were checked against `data/abilities.ts` and `data/items.ts`: Opportunist (`boost[i] > 0` on the capped table), Defiant and Competitive (`AfterEachBoost`, the capped per-stat value, run only when the stat changed) and the `statsRaised/LoweredThisTurn` marks already use the capped values; Adrenaline Orb, Eject Pack and Mirror Herb are `isNonstandard: "Past"` in the champions format and not modelled.

- **AfterMoveSecondary after a multiaccuracy miss reaches a target the Substitute shielded** (#1620, found in Areneon's campaign battle `fresh/random-legal/47541`). Each hit of Showdown's `hitStepMoveHitLoop` starts with `targetsCopy = targets.slice(0)`, and `spreadMoveHit` nulls a substituted target only when that hit runs; Triple Axel's miss on a later hit breaks before it, so `afterMoveSecondaryEvent(targetsCopy.filter(Boolean))` still holds the Substitute's holder and its Red Card (also Eject Button, Pickpocket, Berserk, Thaw) fires. The engine filtered the target the previous hit's Substitute shielded out of the list; it keeps it after an accuracy break, as `gotAttacked` already did. The other early breaks (user asleep, all targets fainted) leave the nulled list, as in Showdown. Recorded scenario `triple-axel-sub-miss-red-card` (fails before the fix) and the control `triple-axel-sub-hits-red-card`.

- **Hunger Switch's Residual subOrder is 7** (#1620). Showdown's `hungerswitch` has `onResidualOrder: 29` and no `onResidualSubOrder`, so `resolvePriority` gives it the ability default 7 (as Opportunist); the engine had 2, so at equal Speed with Opportunist (or another order 29, sub 7 handler) Showdown's speedSort drew a shuffle that the engine skipped, desynchronising the RNG (Morpeko and Espathra at 125 Speed with a Speed Boost Pokemon: `shuffle(4,2,4)`). Recorded scenario `hungerswitch-opportunist-tie` (fails before the fix) and the control `hungerswitch-opportunist-speed-differs`. The other modelled onResidual abilities (Speed Boost, Moody, Cud Chew, Harvest, Pickup 28/2; Healer, Hydration, Shed Skin 5/3; Opportunist 29/7) match `data/abilities.ts`.

- **A Round moved up by a Mold Breaker's Round ignores abilities** (found by Areneon's train-v1 rerun, #1620: Excadrill with Mold Breaker, then Aurorus with Refrigerate, Round at a Thick Fat Snorlax: 121 damage on Showdown, 73 in the engine). Round's `onTry` moves the partner's queued Round up with `prioritizeAction(action, move)`, and `useMove` copies `sourceEffect.ignoreAbility` onto the moved-up move before its ModifyMove, so it ignores breakable abilities when the first Round does (the mover is `activePokemon`; its own Mold Breaker can still set the flag afterwards). The action now carries the source Round's `ignoreAbility` (`TurnState.round_actions`, `round_ignore`) and `use_move` applies it with the follow-up mover as the breaker. Recorded scenarios `round-moldbreaker-source` (fails before) and the control `round-no-breaker-source`. The other `sourceEffect` users are not reachable in the format: the Pledge combos are `Past`, After You and Instruct pass none, Dancer's is an ability.

- **Three differences of Areneon's train-v1 campaign** (#1620, found in about 162,000 battles; each reproduces on one battle, the scenarios `expertbelt-symbiosis-chople`, `noguard-selfdestruct-dig` and `accuracy-order-wide-lens-bright-powder` were recorded from the pinned Showdown and fail before the fix). (1) Expert Belt and Life Orb: `runEvent` collects the handler up front and rechecks only `ignoringItem()` when it runs, so a holder that has since lost the item (Symbiosis passing it on after a Chople Berry was eaten in the same damage event) still applies it; the engine re-read the live item. (2) No Guard of a fainted user: a Self-Destruct user faints before its hit and `findEventHandlers` collects `onAny` handlers only from living Pokemon, so a target in Dig's invulnerable turn stays unhittable; `invulnerable` now asks the same `living_no_guard` as the accuracy step. (3) The `ModifyAccuracy` modifiers apply in `comparePriority` order (priority, then Speed, then subOrder: Gravity 0, Compound Eyes, Hustle, Sand Veil, Snow Cloak and Tangled Feet -1, Bright Powder, Wide Lens and Zoom Lens -2 by holder Speed) instead of a fixed order, which rounded 75 to 96 instead of 97. Handlers equal in all three keys (Wide Lens and Bright Powder of equal-Speed holders) apply in the order the event's sort drew for them (`accuracy_order`, read back from `event_sort` by handler tag), as Showdown applies its shuffled list; scenarios `accuracy-tie-wide-lens-first` and `accuracy-tie-bright-powder-first`. Lax Incense, Victory Star and Wonder Skin stay out of the engine: in this format's data each is `Past` (the item, and every species with either ability), so none is obtainable. The control `accuracy-order-bright-powder-first` passes before and after.

- **The order of the `TryAddVolatile` handlers** (found by Areneon's 200,000-battle campaign, #1533: battle 168968 of the third run, one difference in about 170,000 battles). `runEvent` orders one Pokemon's handlers by `comparePriority`: a holder's Speed first, then the `resolvePriority` subOrder of the effect type (terrain 0, volatile condition 2, side condition 4, ability 7). The engine already sorted them (for the draws of equal ones) but applied the effects in hand-written order: the ability, then Misty Terrain, then Safeguard. In Trick Room a Pokemon's Speed is negative, so Safeguard and the terrain (no Speed, 0) act before every ability: Flatter or Swagger at an Own Tempo holder under Safeguard prints `-activate ... Safeguard` and then Own Tempo's `-immune` line (its `onHit`), and under Misty Terrain the terrain's line then the `-immune` line; the engine printed only the `-immune` line. `run_try_add_volatile` now applies the sorted handlers in turn (`try_add_volatile_handlers`: abilities with their role, the terrain, Safeguard, Focus Punch's volatile), the first that stops the volatile wins, each prints what Showdown's handler prints; Yawn uses the same function instead of its own loop with a Speed test. Scenarios recorded from the pinned Showdown: `tav-flatter-owntempo-safeguard-trickroom`, `tav-swagger-owntempo-safeguard-trickroom` and `tav-flatter-owntempo-misty-trickroom` fail before and pass after; the control without Trick Room, Yawn into Insomnia and Vital Spirit under Safeguard and Electric Terrain, and Thunder Wave into Limber under Safeguard and Misty Terrain in Trick Room (the `SetStatus` order, which already ran its sorted handlers) equal Showdown before and after. The handlers are collected in `findEventHandlers`' order (the target's Focus Punch volatile, its ability, the allies' and foes' `onAlly`/`onFoe`/`onAny`, Safeguard, then the terrain), which decides how the sort's swaps and the shuffle of a tied run place equal handlers: `tav-yawn-tied-abilities-trickroom` (Insomnia on the target and Sweet Veil on its equal-Speed ally, Trick Room, an Infiltrator source skipping Safeguard, an airborne target the Electric Terrain does not act on) fails with the collection order the first version of this change had and passes with Showdown's; `tav-focuspunch-flinch-blocked` records the Focus Punch volatile's handler. lockedmove's fatigue confusion goes through the same function. Not handled, as before: Shields Down's Yawn immunity (Minior). The fingerprint stays `91fb64fa6e58900a`.

- **A Mental Herb, Lum Berry or Persim Berry thrown by Fling at a target the Fling knocks out** (found by Areneon's 200,000-battle
  campaign, #1533: battle 29882 of the second run, one difference in about 25,000 battles; the berries by review). The herb's thrown
  effect and Lum's and Persim's `onEat` remove volatiles through `removeVolatile`, which returns at once for a Pokemon with no hit
  points, so the knocked-out target keeps its Disable, Taunt, Encore or confusion and no `-end` line is printed; the engine cured them
  and printed the line (`fling_mental_herb`: "no hp check"; the `CureBerry` arm of `run_eat`, which a thrown berry reaches without
  the hit-point check `eat_item` makes). With no hit points only the Attract line of the herb, which its effect adds itself, is still
  printed. Scenarios recorded from the pinned Showdown: `fling-mental-herb-ko-disable`, `-taunt`, `-encore`, `-attract`,
  `fling-lum-ko-confused` and `fling-persim-ko-confused` fail before and pass after. Recorded on a knocked-out target and equal to
  Showdown already: a thrown White Herb, Sitrus, Leppa, Poison Barb and King's Rock (`fling-white-herb-ko-lowered`, `fling-sitrus-ko`,
  `fling-leppa-ko`, `fling-poison-barb-ko`, `fling-kings-rock-ko`), Knock Off (`knockoff-ko-target`) and a Flash Fire holder that
  faints (`flashfire-ko-end`). The audit of every site that clears a volatile and prints `-end` is in the pull request. Not reachable
  in the format: the Jaboca and Rowap berries and gems, which Showdown lets a knocked-out Pokemon use or eat.

- **The collection order of the Residual handlers** (found by Areneon's 20,000-battle campaign, #1533: battle 50 of the second run, one
  difference in about 16,000 battles). Showdown's `fieldEvent` collects each side's side conditions in insertion order and its
  selection sort (`speedSort`) leaves tied handlers where its swaps put them, which depends on every handler's place in the list;
  the engine kept Safeguard apart from the other side conditions and collected it last, so with Safeguard before Tailwind on one
  side and a lower-order handler after the other side's Safeguard, the two tied Safeguards ended in the other order (`|-sideend|p2`
  before `|-sideend|p1` in Showdown). Safeguard now carries the same insertion stamp as the other side conditions (also across
  Court Change, a projection import and the world import) and the side's handlers are collected in that order; the pseudo-weathers
  (Trick Room, Gravity, Magic Room, Wonder Room, Fairy Lock) are stamped and collected in insertion order as well (their
  (order, subOrder) pairs do not tie, so no recorded scenario shows it; it is the same list Showdown builds). The reference
  oracle's `sideConditionOrder` now lists Safeguard. Scenario `residual-side-condition-order`, recorded from the pinned Showdown,
  fails before (`p1 line 92: showdown '|-sideend|p1: p1|Safeguard' engine '|-sideend|p2: p2|Safeguard'`) and passes after. The
  fingerprint stays `91fb64fa6e58900a` (the committed teams never put two tied conditions in this arrangement); 1,000 + 1,000
  `check_reference.py` games match. Slot conditions are handled by the next entry.

- **The collection order of a slot's conditions, and the order the projection exports and imports them** (follow-up of the entry
  above, reviewer's finding). Showdown walks `side.slotConditions[position]` in insertion order; the engine collected Future Sight,
  Wish and Revival Blessing in that fixed order. They never tie each other, but their places in the list change the swaps of the
  selection sort and so where other tied handlers (two equal-speed Pokemon's Wish heals, mirrored Reflects) end. Each now carries
  an insertion stamp (`wish_added`, `future_added`, `revival_added`), the world importer orders them by the turn each began, the
  projection importer by the object's key order, and the projection exports slot conditions and `pseudoWeather` in stamp order
  (Revival Blessing is exported with the slot's other conditions). Trick Room of a declared scenario is stamped too. Scenario
  `residual-slot-condition-order` (Wish then Future Sight on each of two equal-speed mirrored slots) fails before the change
  (Wish heals in the other order) and passes after; fingerprint unchanged.

- **The key order of an update request that reveals a hidden trap** (found by Areneon's 20,000-battle campaign, #1533: 4 of 5,784
  battles). After a refused switch of the last active Pokemon that a hidden trap holds, Showdown's `updateRequestForPokemon` deletes
  `maybeTrapped` and ASSIGNS `trapped` on the request object that already holds `canMegaEvo`, so the update request ends
  `"canMegaEvo":true,"trapped":true`; the engine wrote `"trapped":true,"canMegaEvo":true`. Same JSON, same `request_hash`, other
  channel bytes. `trapped` is now written last in that case only (every other request, and every first request, keeps the order
  `getMoveRequestData` builds). Two scenarios recorded from the pinned Showdown (`trapped-update-mega` and its control
  `trapped-update-no-mega`, `scripts/areneon/make_scenarios.py`) and an explicit key-order test cover it; the fingerprint stays
  `91fb64fa6e58900a`. Audit of the other keys a Showdown update can touch (`sim/side.ts`): `updateDisabledRequest` only deletes
  `maybeLocked` / `maybeDisabled` and sets `disabled` (order unchanged) and sets `canMegaEvo`, `canMegaEvoX/Y`, `canUltraBurst`,
  `canDynamax` to `false` in place; the engine omits `canMegaEvo` in that case (every move disabled by a refused choice) where
  Showdown's `JSON.stringify` prints `"canMegaEvo":false`: **not verified by a recording** (no scenario reached it), so not changed here.

### Added

- **Showdown seeds in `Batch`**: `reset` and `reset_many` take a `"sodium,<hex>"`
  seed as well as an integer (`ninjask::rng::Seed`); `Batch(dex, n, names=...)`.
- **Channels** (`ninjask::channel`): each viewer's stream as Showdown sends
  it, byte-equal on the recorded corpus: the banner the format export now
  carries (`format.banner`, from `refsim/export_banner.js`), `|request|` lines
  with wait requests and without `rqid`, `|error|` lines and the request
  again after a refusal that revealed something, the blank line before
  `|win|` / `|tie`. `Batch(..., channels=True)`, `Battle(..., channels=True)`,
  `channel(viewer, start)`, `channel_len`, `discard_channel`, `request_hash`
  (`ninjask::identity`: SHA-256 of the canonical JSON of the request without `rqid`).
- **Candidates** (`ninjask::candidates`): `Battle.candidates(side)` /
  `Batch.candidates(i, side)`, a port of Areneon's reference enumerator
  (360 ordered Team Preview picks, its order, `pending` flags), tied to its
  source by `tests/fixtures/areneon/SOURCE.json`; `Batch.choose` (text),
  `Batch.choose_candidates` (indices), `Batch.pending()`; `Battle.chosen(side)`.
- **Draw log and forced draws** (`ninjask::rng`): `record_draws=True`,
  `take_draws()`, `set_forced_draws()`, `reset(..., forced_draws=...)`: every
  call of Showdown's PRNG (`random`, `randomChance`, `sample`, `shuffle`) with
  its arguments and result, and a mode that answers calls from a list.
- `Batch` builds the trackers `observe` reads when it is first called, so a
  batch read through channels builds none.
- `scripts/areneon/`: the recorder of Showdown battles, the comparisons with
  Areneon's reference enumerator, the hand-built hint scenarios and the audits that
  the evidence is made with (`scripts/areneon/README.md`); fixtures under
  `tests/fixtures/areneon/`.

- `ninjask.dex(id, data_dir=...)`, `ninjask.load(id, data_dir=...)` and `export_path(...,
  data_dir=...)`: load a format from a directory of exports (the layout of `$NINJASK_DATA`) in
  an installed wheel.
- `refsim/source_files.js`, `scripts/repin.py diff-showdown --strict`, `--mod` and `--candidate`, and
  `scripts/repin.py provenance check-data DIR` (a directory of exports made elsewhere, held to the
  record without a Showdown).
- **The declared-state layer (`ninjask::declared`, `ninjask-probe`, `ninjask.Prober`).** Answers Areneon's mechanics-probe
  queries (`damage`, `speed_order`, `stats`) over declared sets and an absolute declared state from the engine's calculators, byte-equal
  with the Showdown probe where it answers and an abstention naming the entity where it does not (docs/declared.md). Engine changes:
  `Battle::start_without_preview` and a public `run_mega_evo` (crate), `calc::CritRule` (the crit rule as the engine's own
  `randomChance` pair, stage 4 `1/1`), and `probe_sorts`/`calc_draws` so a read-only calculation can report the tie draws its event
  sorts would make (off in play).

### Changed

- Five sites that drew `random(n)` directly call the method Showdown calls
  (`sample`, `randomChance`): the numbers drawn are unchanged.
- The engine's log carries `|-hint|` lines it omitted (twelve of seventeen places), the places of an audit
  of every hint call site of the pin (`docs/n1-seeds-channels-candidates.md`,
  "Hint audit"): Skill Swap between allies, Future Sight that does not hit, Dark's
  immunity to Prankster, Rising Voltage on a grounded target, Psychic Terrain not
  protecting an airborne target, Fake Out and First Impression after the first turn
  out (Copycat, Instruct), a `cantusetwice` move used again (Gigaton Hammer),
  Future Sight from turn 253 and Wish on turn 256. The fingerprint's log hash changes.
  The fingerprint's three parts on the 2,000 fixture games: the logs differ by 116 hint lines
  (`9489572e7e8eb387` to `a601ff69e464a335`), the requests are equal (`905e08f88638ebee`), and the
  draws entry moves because the extended lists below add 651 `# sort` trace entries (877,797 to 878,448 on the 2,000 fixture games); the numbers
  drawn are equal: `examples/fingerprint -- ... --skip-sort-entries` prints the draws hash
  `1269806311788d01` on `main` and on this branch (`tests/fingerprint_flag.rs`).
- The sorted `ModifyMove` and `Update` handler lists include the handlers Showdown
  collects and the engine ran elsewhere (the user's ability and item, its freeze), as
  the engine's other sorted lists do; the numbers drawn are unchanged, the framing of
  the shuffle (`shuffle(len, start, end)`) now equals Showdown's.
- The format exports carry `format.banner` (the lines Showdown writes around the start of a
  battle, from `refsim/export_banner.js`); `refsim/export_banner.js` is a tool file of
  `scripts/repin.py` now and `refsim/PROVENANCE.json` was rewritten: only the `format` section of
  each bundled format (its hash and its key count), the export's own hash and size and the hashes of
  the tool files differ.
- `Battle.reseed` replaces only the generator: the draw log and forced draws stay
  (it used to drop them). Evaluation-only interfaces (`chosen`, `take_draws`,
  `show_team_sheets`, the omniscient channel) are labelled as such.
- **For embedders** that build a `PyBattle` themselves (the crate's `python` feature): it
  has a private channel field now; construct it with `PyBattle::from(battle)`
  instead of a struct literal.

- **`Dex::from_json` and `Dex.load` take only an export of the pinned Showdown commit.** An
  export of another commit, or one that names none, is an error; `Dex::from_json_unpinned`
  and `allow_unpinned=True` (Python) are the explicit override. A cached export that names no
  commit is no longer taken by `ninjask.format.export_path` (it was, as "hand-made"): it is an
  `ExportCommitError` unless `allow_unpinned` says otherwise, and the bundled copy and a freshly
  made export are checked as well. The test fixtures and the tests that read hand-made exports
  use the override.
- **The `ninjask.extension` entry-point group is opt-in.** Any installed distribution could
  declare it and replace the engine's classes in every program that imports `ninjask`; now the
  process names the entry point in `NINJASK_EXTENSION`, and a declaration alone is ignored with
  a warning. Projects that embed the engine set the variable (README, "Embedding in another
  extension").
- `refsim/PROVENANCE.json` is schema 2: it also records a hash of every Showdown source file the
  engine comes from, each format's mod chain, and names the pin before this one (`3a766f2`).
  `scripts/repin.py` classifies a Showdown path from those chains and a reviewed table (it
  missed `data/mods/championsregmb/`, called `sim/battle-stream.ts` mechanics and
  `sim/dex.ts` data, and called an unknown file `other`); a file it does not know is
  `unreviewed`. It no longer imports the compiled package.
- CI: no credentials in checkouts, no cache of the Showdown checkout (it is cloned and built on
  every run, and `setup_showdown.sh` refuses a checkout that is not the pin), a push to `main`
  is never cancelled.

### Fixed

- Two Revival Blessing slots in one request may name the same fainted teammate (`switch 3,
  switch 3`): Showdown never records a revival in `switchIns` and accepts it (checked at the pin,
  all nine combinations of two revivals and a pass); the engine and `joint_choices` refused it.

- The Node tools of `refsim/` (`export_format.js`, `source_files.js`, ...) failed with `require is
  not defined` when the engine was vendored into a repository whose `package.json` says
  `"type": "module"`, as the Areneon monorepo's does: `refsim/package.json` now says `commonjs` for the
  directory (found by building the vendored engine's data from the monorepo).

### Known gaps

No `|tie` is written at `Batch.turn_limit`; the framing of a shuffle at 27 sorted-list
call sites no corpus battle reaches is unaudited; `docs/n1-seeds-channels-candidates.md`,
"Known gaps".

### Known limitations

- A `trapped` volatile with a hidden trapper on a No Retreat user is projected into a world as
  No Retreat's own trap (README, Known limitations).


## 0.4.1+areneon.0 (2026-11-25)

The Areneon fork (https://github.com/piglor/ninjask) of upstream 0.4.1 (commit
`8a59175f3915771285cd16fce5d7f788610ff242`), moved to Pokémon Showdown
`7244fe8e28fa8bc4d0809ae30d183c608b62bb2b` (upstream: `3a766f2`; six Showdown
commits, `docs/repin.md` classifies them). The fingerprint is unchanged,
`c826ee9bb327b2d8`: no fixture team uses No Retreat or a forced Revival Blessing
pass.

### Changed

- **Pinned to Showdown 7244fe8** (`refsim/SHOWDOWN_COMMIT`). Of its six commits one
  changes battle behaviour, the rest are tiers, items and server code that the exports
  carry or ignore (a diff of the exports of the four bundled formats between the two pins
  differs in one entity, `noretreat`).
- **No Retreat** (Showdown d12b9c1e9, "Champions: Can no longer double No Retreat when
  already trapped", #12124): the condition's start adds the `trapped` volatile itself
  (`|-activate|POKEMON|trapped`, then `|-start|POKEMON|move: No Retreat`) and the
  condition no longer traps on its own. A Pokémon that is already trapped, or a Ghost
  type, gets the `noretreat` volatile and prints nothing; Baton Pass hands `noretreat`
  on without the trap (`trapped` is `noCopy`). Upstream 0.4.1 diverged from the pin in 9 of
  3,200 battles on this, and in 146 of 400 games of `check_reference.py --require noretreat`.
- **Revival Blessing's forced switch**: the reviving Pokémon may pass when no living
  Pokémon waits on the bench, as Showdown's `forcedPassesLeft` allows (`pass, pass` was
  missing from `legal_choices` and `ninjask.choices.joint_choices`; the engine accepted
  it when sent). The joint-choice rule is now Showdown's own bookkeeping (forced switches
  and passes counted as `Side.clearChoice` counts them, read slot by slot) instead of "fill
  as many slots as possible". The slot condition now ends in the turn's residual (duration
  1), so a passed revival no longer asks again after the turn: found by `check_chaos.py`
  once the passes could be chosen (nine games of seed 1, now in `tests/python/test_chaos.py`).
- The Python distribution is named `ninjask-areneon` (the import name is `ninjask`), so it
  cannot be confused with upstream's `ninjask` on PyPI. Version `0.4.1+areneon.0`.
- `release.yml` (publishing to PyPI and crates.io) is removed: this fork publishes nothing.

### Added

- `refsim/PROVENANCE.json`: the pin, the export tool's hashes and the hash of every bundled
  format (and of each section of it), written and checked by `scripts/repin.py provenance`;
  `docs/repin.md`, the procedure for every pin bump, with `repin.py diff-showdown` (the commits
  and files between two pins, classified) and `diff-exports` (what the data exports
  differ in).
- `ninjask.SHOWDOWN_COMMIT` / `ninjask::SHOWDOWN_COMMIT`: the pin, compiled in from
  `refsim/SHOWDOWN_COMMIT`. `tests/pin.rs` holds every place that names it equal.
- The exports carry `callbackHashes`, a hash of the source of each handler, so a pin bump's diff
  shows a handler whose body changed under an unchanged name.
- CI: `--locked` builds, the provenance check, a No Retreat run, a `supply-chain` job
  (`deny.toml`: licences, sources, advisories) and a larger `fidelity` job.
- Tests that replay Showdown 7244fe8: `tests/python/test_pin_sync.py`, `tests/pin_sync.rs`,
  `tests/python/test_pin_provenance.py`.

### Fixed

- `refsim/export_format.js` took `showdownCommit` from the pin file, not from the checkout it
  exported, so an export of any commit said it was the pinned one. It reads the checkout's
  commit, and refuses a checkout that is not the pin or has tracked files changed
  (`NINJASK_ALLOW_UNPINNED=1` exports any checkout and records the commit it is).
- A format export cached from another commit than the pin was used silently; it is now exported
  again (`ninjask.format.export_path`), and the Rust tests refuse it.

## 0.4.1 (2026-11-17)

Fixes from a new round of fuzzing: choice handling, which no earlier check
reached, and the API with malformed input. Every seeded game gives the same
logs and random draws as 0.4.0. The fingerprint moved from
`fb8b1d107db9f213` to `c826ee9bb327b2d8`: the logs and draws hash the same,
the requests hash differs because a request alone now carries `noCancel`, a
side's request no longer turns into "wait" once it has chosen, and requests changed in other ways (see below).

### Fixed

- **Choices are read as Showdown reads them** (`src/battle/choose_text.rs`, a
  port of `Side.choose`). `scripts/check_reference.py` sends each side one
  legal choice, so the engine's reading of anything else had never been
  compared. The new `scripts/check_choices.py` sends both simulators
  refused, repeated, incomplete and malformed choices (about 250,000
  inputs in 5,000 games, on pool, random and trap/Imprison teams) and
  compares acceptance, error text, the updated request and the turn's
  outcome. It found, all now matching Showdown:
  - A side may choose again before the other has (the format has Cancel
    Mod): the new choice replaces the old. The engine refused it ("nothing
    for you to choose"). A refused choice leaves the side with none, and a
    choice made while a hidden trap or Imprison could have been in play can't
    be replaced ("Can't undo").
  - A choice that left an active Pokémon without an action (`move 1 1` with
    two active) was accepted, the other defaulting; one with more parts than
    active Pokémon was accepted, the extras ignored. Both are refused.
    A fainted active Pokémon is passed over, so one part for the Pokémon left
    is a whole choice.
  - The grammar: modifiers and a target in any order, "Conflicting
    arguments", names and numbers as Showdown reads them, team preview
    orders (brackets, commas, filling in), `skip`, `auto`, `testfight`, and
    the error messages.
  - The first refusal of a disabled move is "[Unavailable choice]" and marks
    the move in the request (`disabled`, `disabledSource`), also when the
    request showed it disabled.
  - In singles a Pokémon Imprison may be hiding moves from stays "maybe
    locked" after a refusal reveals a disabled move (`testfight` still tests
    the Fight button; only outside singles does the reveal clear it).
- **Requests.** A request with no counterpart (the other side has none)
  carries `noCancel: true`; one updated by a refusal carries `update: true`.
  A Pokémon that fainted this turn shows the disabled flags it had, and
  is not the last active, so it gets no `maybeDisabled`.
- Instruct repeating Endure or Protect in the turn it was used printed the
  start line again and ran a sort Showdown doesn't (`addVolatile` has nothing
  to add). Found by `check_chaos.py` (seed 9202, game 64).
- `Battle.from_projection` took a Ditto transformed into a Mega as the
  side's Mega Evolution, so its teammate's real Mega Evolution was refused,
  and panicked (divide by zero) on a projection with `maxhp` 0 or out of
  range, or `hp` above it. Both are refused with a `ValueError`.
- `Tracker.feed` panicked on a `replace` line after `clearpoke` (never in a
  real log).
- A foe whose species may have Shadow Tag but doesn't now (a Mega Gengar
  after Skill Swap or Worry Seed, or a disguise as one) makes the side's
  Pokémon `maybeTrapped`, as Showdown has it, and a switch chosen then can't
  be undone. Found by checking `cantUndo` against Showdown on teams built for
  it (Struggle under a hidden Imprison, and this).
- **An imported battle now plays on exactly as the original** (about 16,000
  round trips of battle, projection, import, random draws, log and state, all
  identical; before, one in four drew differently). Three things the
  projection did not hold are in it now, on Showdown's side
  (`refsim/server.js`) and the engine's: each Pokémon's cached `speed` (which
  switch-in sorts read and which can be stale), its `apparentType`, and the
  `attackedBy` entries of status moves (`numbered: false`), which make a
  Pokémon's types known at the turn's end. Every parity check compares them
  with Showdown's now, and they match input for input.
- A choice with the `max`/`dynamax` modifier gets Showdown's answers: its
  target type, and "Max Guard is disabled" under Taunt.

- **Other formats** were never compared with Showdown, and are now (singles
  `gen9championsbssregmc`, `gen9championsvgc2026regmb`, the open-team-sheets
  format and the custom-game formats: tens of thousands of games on random,
  pool and chaos teams, `NINJASK_FORMAT=...` for the scripts). Found and fixed:
  in singles `getRandomTarget` picks the foe without a random draw, and
  Imprison's `maybeDisabled` outlives a refusal and makes a choice
  uncancellable; the open team sheets showed a gender the set left unset
  instead of the one drawn.
- `Battle.request(side)` stays the side's request after it has chosen, as in
  Showdown, instead of becoming "wait".
- `Battle.undo(side)` is Showdown's `undoChoice`: it takes a choice back,
  unless a hidden trap or disable made it uncancellable, and reveals what a
  hidden disable behind the chosen move hid.
- Found by aiming games at the mechanics the random ones barely reach
  (`scripts/report_coverage.py` lists them; `scripts/check_pairs.py` plays
  every pair of the interaction-heavy ones, one on each side): PP is taken
  from the first slot holding the move (a set with a move twice); Destiny
  Bond ends in `BeforeMove`, before Focus Punch's own `beforeMoveCallback`; a
  Healing Wish into a Pokémon whose status was already cured leaves the
  status state alone (Rest's times after a Lum Berry).
- Choice text is read with JavaScript's whitespace (the byte order mark counts,
  U+0085 doesn't) and `toID` lowercases before it strips (a Kelvin sign is a
  `k`); compared against Showdown with random Unicode in the choices.
- `scripts/verify_engine.py` (the engine's own random numbers against
  Showdown's distributions) passes on about 75,000 comparisons.

### Differs from Showdown

- A choice with two `team` parts (`default, team 12`) is refused. Showdown
  queues both sets of team actions and its party ends up holding the same
  Pokémon twice, which can't be built here. Nothing sends it.

## 0.4.0 (2026-11-05)

A native interface for training (`ninjask.Batch`, player-view legal
choices, numeric observations), experimental exact outcome enumeration
contributed by CalebBrody (dcabatin/Ninjask#8), and `research/` on what
trading parity for speed would buy. And the fixes for 70 bugs (one
regression game each in `tests/python/test_chaos.py`) found by fuzzing the
strangest mechanics against Showdown (`scripts/check_chaos.py`):
more than 150,000 such games and 34,000 games of a pool that fields every
legal species, ability, move and item. Their divergence rate fell from
2.5% to about 1 in 4,000, every divergence found was fixed, and parity on
real and random teams stays exact. Every seeded game gives the same logs,
requests and draws as 0.3.0 except where the fixes below apply. The
fingerprint moved from `6e2f85907f97e4e9` to `fb8b1d107db9f213` with the
same logs, requests and random numbers: a status move's AfterMoveSecondary
sort now collects the frozen target's handler, as Showdown does, so a
traced sort records one item where it had none.

Upgrading an editable checkout from before 0.3.0: delete
`python/ninjask/_core.cpython-*.so`, or Python keeps loading it instead of
the new `_core.abi3.so`.

### Added

- **Experimental:** Rust and Python outcome enumeration for search and regret minimization,
  with exhaustive chance probabilities or a damage-endpoint approximation,
  and hashable full battle-state keys.
  (dcabatin/Ninjask#8, by CalebBrody.) Each call explores at most
  `max_paths` chance paths (`DEFAULT_MAX_PATHS`, 20,000, about 0.7 s) and
  raises an error beyond that instead of running for minutes: on 40
  mid-game states of real teams, Precise fit the default budget on 14 and
  DamageEndpoints on 22 (`examples/validate_outcomes.rs`). Where it finished
  it was exact against 28,000 sampled resolutions. The damage-endpoint mode
  is `EnumerationMode.DamageEndpoints` (an approximation). Being
  experimental, the API may change in any release.
- **A native interface for training**, with no JSON and no strings in the
  loop:
  - `Battle.legal_choices(side)` lists the choices the side's request
    offers, in `ninjask.choices`' order, from the player's view: a hidden
    disable or trap never shapes the list, so a listed choice can be
    refused, as in Showdown. `.legal_actions(side)` gives them as int8 rows
    (`action_width(side)` per choice), and `.choose_index(side, i)` submits
    one by position.
  - `Tracker.encode()` and `.encode_ids()` give a player's view as float32
    and int16 bytes for `numpy.frombuffer` (layouts in `src/encode.rs`;
    `ninjask.OBS_LEN`, `IDS_LEN`, `ACTION_FIELDS`); `Dex.vocab()` gives
    the embedding-table sizes.
  - `ninjask.Batch(dex, n)` steps `n` battles together on all cores with
    the GIL released: `observe()` reports every pending decision as
    numeric buffers, and `step()` applies one choice index to each (every
    index is checked before any is applied). In Rust,
    `ninjask::batch::Batch`, `Battle::player_choices` and
    `for_each_player_choice`. About 700 random games/s with every decision
    observed on one core of a 4-vCPU VM, and 1,300 on four; a loop through
    the JSON requests plays about 45.
- `scripts/check_chaos.py`: games between teams made of the strangest
  supported mechanics (Illusion, Imposter, Transform, Reflect Type, Perish
  Song, Future Sight, Instruct, Skill Swap and the like), compared with
  Showdown after every input. It found the fixes under Fixed below.
- `research/`: what trading parity for speed would buy (about 1.2 times
  in the engine, for real changes to play) and how much engine speed
  matters in training. The research-only switches behind it
  (`ninjask::approx`, feature `approx`) are off in every release.

### Fixed

- A Curse chosen before its user becomes a Ghost the same turn (Absol
  Mega Evolving into Absol-Mega-Z) keeps the user as its target, as in
  Showdown, whose queued move keeps the target it was resolved with: its
  onHit then curses a random foe directly, so Good as Gold doesn't stop
  it. The engine aimed it at a foe instead, which Good as Gold blocked.
- Metal Burst and Comeuppance deal 1.5 times an odd damage to a
  substitute unrounded, as in Showdown, which leaves the substitute with
  x.5 HP. Two such hits add up to a whole point a later hit no longer
  has to take, and a drain or recoil from breaking such a substitute is
  rounded from the x.5. The engine rounded the damage down. The
  projection shows the half (`"hp": 30.5`).
- An item handed to a Pokémon that ignores its item (Klutz, Magic Room)
  by Trick, Recycle, Symbiosis or the like still runs its Start, as in
  Showdown: a Metronome adds its volatile, a White Herb on a lowered stat
  is used up (without resetting it), and a Choice item clears an old
  Choice lock. The engine skipped them. At switch-in an ignored item
  still does nothing. Found by the large reference run in 1 of 5,000
  synthetic games (a Klutz Golurk Tricking away a Metronome).
- Found by "chaos" games, whose every Pokémon carries Illusion, Imposter,
  Transform, Reflect Type, Perish Song, Future Sight, Skill Swap and the
  like, and by the coverage pool of just_a_simulator (418 teams that
  between them field everything legal). Every game that diverged now
  matches; `tests/python/test_chaos.py` replays one per bug:
  - Type knowledge as Showdown keeps it (`knownType`): a Pokémon that
    transforms into a foe, or Reflect Types one, hides its new types until
    something attacks it, so Reflect Type on such an ally keeps the old
    apparent type, and the end-of-turn catch-up looks at the teammate a
    disguised Zoroark appears as. Status moves now count as attacks for it
    (`attackedBy`), and the projection carries `knownType`.
  - A fainted Pokémon's queued move no longer sorts the Unaware holders
    when the queue is re-sorted (it isn't active any more), which drew an
    extra random number.
  - Opportunist's onEnd forgets its pending boosts (also on fainting).
  - Revival Blessing with nobody to revive fails after Protean and Libero
    act (its check is onTryHit), not before.
  - Struggle is typeless (`???`) rather than Stellar, so Protean and Libero
    leave it alone and it gets no STAB.
  - Each queued move keeps its own `originalTarget` (Stalwart, Snipe
    Shot): an Instructed move queued in front of the user's own no longer
    replaces the target the user's own move tracks.
  - Destiny Bond doesn't take down the user of a Future Sight that knocks
    out its holder (`futuremove`).
  - A Pokémon brought in by Baton Pass or Shed Tail starts with no
    record of past hits (`timesAttacked`, `attackedBy`), as
    `copyVolatileFrom`'s `clearVolatile` leaves it.
  - The AfterMove event collects no handlers when neither the user nor
    runMove's target is still active (a Copycat that called Memento), so
    White Herb waits for the next move.
  - Iron Ball's effectiveness handler returns at once under Gravity,
    Ingrain or Smack Down, so a grounded Bug/Flying holder resists Ground.
  - A residual ability handler suppressed by Gastro Acid still gets the
    faint check after it (a Perish Song faint shows before `upkeep`).
  - The AfterMove handlers leave out a Pokémon left with no HP (a user
    its own recoil knocked out), as `alliesAndSelf()` and `foes()` do.
  - Volatiles that Showdown adds with `addVolatile` now run the
    TryAddVolatile sort first, which draws when two handlers tie (two
    Sweet Veils): Protect's and Wide Guard's `stall`, Follow Me, Rage
    Powder, Perish Song and Throat Chop's secondary.
  - A status move records `attackedBy` only on the targets it took effect
    on past any substitute (`targetsCopy`).
  - Stalwart doesn't make Counter, Mirror Coat, Metal Burst and Comeuppance
    track their target (`move.target !== 'scripted'`): they still go to
    the last attacker.
  - A ModifyBoost event on a Pokémon that has left the field (a Future
    Sight's user) sorts no Unaware handlers.
  - Air Lock's and Cloud Nine's onEnd runs under Gastro Acid too (End
    isn't suppressed).
  - Healing Wish with nobody to switch in fails after Protean and Libero
    act (onTryHit), like Revival Blessing.
  - Baton Pass and Shed Tail clear the newcomer's last move and move
    results too (`copyVolatileFrom`'s `clearVolatile`).
  - A fainting Illusion holder's onFaint joins the Faint event's sort (it
    ties with an ally's Receiver at equal speed).
  - Cud Chew re-eating a berry under Magic Room (or Klutz) has no effect,
    as Showdown's suppressed `Eat` event leaves it.
  - A charging move called by another (Copycat) remembers the slot of its
    target after redirection (Lightning Rod), as `twoturnmove` does.
  - Clear Body, White Smoke and Full Metal Body stay silent for Octolock's
    drop.
  - A status move whose effect returns NOT_FAIL (Heal Pulse at full HP)
    doesn't count as an attack (`attackedBy`).
  - Event sorts collect a suppressed ability's handler too, as
    `findEventHandlers` does, and skip it when it runs: Gastro Acid, Mold
    Breaker, and a transformed Pokémon's `notransform` ability (a Ditto
    copying Morpeko's Hunger Switch), for Damp, No Guard, Pickpocket,
    Berserk, Unburden, Symbiosis, Sniper and the residual handlers.
  - Ally Switch's own AfterMoveSecondary event goes to the Pokémon that
    used it, in its new slot (it ran an ally's Berserk).
  - Magic Bounce bounces a side move (Spikes) even while its holder is
    mid-Dive: `onAllyTryHitSide` checks the move's first target.
  - Life Orb's recoil follows a Sheer Force move whose user lost Sheer
    Force during it (Wandering Spirit): `suppressingSecondaries()` checks
    the ability, not only the move.
  - Flower Veil (unlike Clear Body) still announces Octolock's drop.
  - Every side move runs TryHitSide's sort over its side's Magic Bounce,
    Sap Sipper and Soundproof holders; Sap Sipper drinks a Grass move
    aimed at its side, and Soundproof announces a sound one.
  - Replacing or suppressing Illusion (Simple Beam, Worry Seed,
    Entrainment, Gastro Acid) breaks the disguise first, as its onEnd does.
  - An ignored White Herb (Magic Room, Klutz) still sorts in AfterMove
    and AfterMega.
  - TryBoost's handlers (the target's own ability and each Flower Veil on
    its side) run in speed order: a faster ally's Flower Veil blocks a
    drop before Mirror Armor reflects it.
  - Life Orb, Expert Belt and resist berries join the ModifyDamage sort
    while ignored; Overcoat defers to a Grass type's own powder immunity.
  - Future Sight on a revived Pokémon not yet sent in calculates its
    damage and fails; a partial trap remembers its user while that user
    is off the field; a Pokémon off the field takes no status (Spicy Spray
    on a Future Sight user).
  - An ally's Pollen Puff rolls Stench's flinch secondary like King's
    Rock's; the ModifySecondaries sort (Shield Dust, Parental Bond) and
    each tryTrap's Immunity sort are drawn, with Magnet Rise, Dig and Dive
    among the Immunity handlers.
  - A regional forme keeps its species' Mega Stone (Slowbro-Galar and
    Slowbronite): most stones' onTakeItem goes by the base species' own
    base species. Found by parity on the 418-team coverage pool of
    just_a_simulator.
  - The `???` type never gets STAB (Struggle from a Pokémon Burn Up left
    `???`); Burn Up from a frozen user that isn't Fire type goes through
    the freeze check instead of thawing it; a terrain set during the
    residuals (Seed Sower hit by Future Sight) keeps its full duration,
    the old terrain's countdown ticking instead; Baton Pass doesn't pass on
    unknown types.
  - Stench's flinch on a move with its own secondary handler (Syrup Bomb,
    Throat Chop...) is applied, not handed to that handler; a damaging
    move aimed at its own user (a locked Thrash with no foe in range)
    checks the user's type immunity.
  - Shell Side Arm compares boosted stats without the ModifyBoost event,
    so Unaware doesn't hide the user's boosts; the residual sort collects
    every Pokémon in a slot, a revived one not yet sent back in included
    (with its ability).
  - Later hits of Population Bomb and Triple Axel: a fractional accuracy
    (after the stage table) takes no ModifyAccuracy modifier (Gravity,
    Compound Eyes...), as Showdown's runEvent modifies only whole numbers;
    Skill Link's removal of the per-hit check is decided once, so losing
    the ability mid-move (Wandering Spirit) changes nothing.
  - A status move's AfterMoveSecondary sort collects every handler
    (Pickpocket, Red Card, Eject Button, freeze), not only Berserk's; Heal
    Bell ignores a fainted ally's Good as Gold; Leftovers taken during the
    residuals (Symbiosis) still heals its old holder that turn.
  - A Pokémon revived in its slot and not yet sent back in counts as
    inactive: its speed collects no handlers (no Unaware sort), and a
    partial trap it set ends. A substitute's damage takes Unaware from
    Showdown's `activeTarget`, the last target of the accuracy step, so on
    a spread move another target's Unaware can ignore the user's stages.
  - A forced eat (Teatime) skips TryEatItem, so Ripen isn't announced;
    Oblivious and Own Tempo on a Pokémon with no HP announce themselves
    but can't remove the volatile (removeVolatile needs HP); a switch-in
    item handler belongs to the item it was collected for, so Symbiosis
    mid-switch-in skips the new holder's and still announces a given-away
    Air Balloon for its old holder.
  - Symbiosis handlers are collected in slot order (`alliesAndSelf`),
    which decides speed ties; Syrup Bomb stays on a holder with no HP
    (removeVolatile needs HP); a one-hit KO move on a semi-invulnerable
    target (No Guard) skips the level and Ice checks and keeps its own
    accuracy.
  - Perish Song's TryHit sees its type after Liquid Voice (Dry Skin,
    Water Absorb); Pickup on a Pokémon with no HP shows its message but
    gives no item; an Instructed move whose first action is a before-turn
    or priority-charge one (Mirror Coat) leaves no original target for the
    Pokémon's own queued move.
  - A fainted target's Pressure takes no extra PP (Future Sight aimed at
    it): an inactive Pokémon's ability is ignored.
  - A Zoroark whose Illusion is suppressed (Gastro Acid passed by Baton
    Pass) is revealed as it faints: onFaint is skipped, End isn't; Fling's
    item line shows even when Symbiosis already gave the item away; the
    drag itself runs DragOut again, so Guard Dog gained mid-move (Wandering
    Spirit) holds the target.
- `check_reference.py` and `check_chaos.py` choose again as often as
  Showdown refuses a choice for something hidden from the player (an
  Imprison-disabled move, then a switch out of a hidden Shadow Tag trap),
  not just once.

### Changed

- Enumerating joint choices and team-preview orders no longer allocates
  per choice; the internal random player is unchanged, and so is the
  fingerprint.

## 0.3.0 (2026-11-04)

Two fixes found by checking the engine on inputs nobody chose (games under
a fresh seed, and teams from public sources); every other seeded game gives
the same logs, requests and draws as 0.2.0, and the fingerprint is still
`6e2f85907f97e4e9`. The checks can now fail, and the wheels cover more of
the Python world.

### Changed

- **Wheels use the stable ABI**: one wheel per platform for CPython 3.12
  and every later version (3.14 included), and new wheels for Linux musl
  (Alpine; x86_64 and aarch64) and Windows on Arm.
- **The checks fail when they find a problem.** `check_reference.py`,
  `check_tracker.py` and `verify_engine.py` exited 0 whatever they found, so
  CI's parity step could not fail; they now exit 1 on a divergence, a
  tracker or world mismatch, or a failed comparison. CI also replays 200
  games of real teams (below).
- `ninjask.__all__` lists the package's public names, so
  `from ninjask import Battle` type-checks under `mypy --strict`.
- pyo3 0.25 → 0.30, which fixes RUSTSEC-2026-0176 and RUSTSEC-2026-0177
  (Ninjask called neither affected API). A crate that embeds Ninjask's
  classes (feature `python`) must build against pyo3 0.30 too.
- `scripts/verify_engine.py` checks Reg M-C by default (it checked the
  Champions doubles custom game); `--format` still picks another.

### Fixed

- Mimicry now changes its holder's type when the terrain ends while the
  holder is at 0 HP with its faint still pending, as Showdown does (the
  `-activate` and `-end typechange` lines were missing). Found by
  `check_reference.py` in 1 of 10,000 synthetic games; the fingerprint is
  unchanged.
- The damage calculation (`Battle::calc`, Python `Battle.damage`) gave Fling
  a base power of 0 (1 or 2 HP a roll) instead of its item's Fling power.
  `damage_check` on 704 teams from public replays found it: 6 of 87,591
  first hits disagreed with play, all Fling. Play itself was right.

### Added

- `pools/vgcpastes-regmc.txt`: 766 Reg M-C tournament teams from the
  [VGCPastes](https://x.com/VGCPastes) Repository, with each team's sheet ID
  and `scripts/build_vgcpastes_pool.py` to rebuild it. The README's
  real-team claims are measured on it (1,000 of 1,000 games; 766 of 766
  supported).
- README: known limitations, the stability promise before 1.0, where the
  Rust quick start's data comes from, legal choices and tracker feeding in
  Python, and speed figures re-measured with their spread and machine.

## 0.2.0 (2026-10-29)

Behaviour is unchanged: every seeded game gives the same logs, requests and
random draws as 0.1.0 (the fingerprint is still `6e2f85907f97e4e9`), except
for the one line noted under Changed.

### Faster

- About 21% fewer instructions per random game on a pool of real Reg M-C
  teams: roughly 7,000 random games per second on one core with logging off,
  and about 250 times Showdown's speed with logging on in both. The turn loop
  allocates far less (short handler and target lists are inline `SmallVec`s,
  a new dependency), event sorts and `eachEvent('Update')` skip work when no
  handler can act or draw, choice generation hoists per-Pokémon checks, and
  the release profile uses fat LTO.
- `ninjask.load()` parses each format export once per process (keyed on the
  file and its modification time), as `dex()` already did. The spec is
  shared, so treat it as read-only.

### Changed

- The open-team-sheets format `gen9championsvgc2026regmcots` reports the
  base format's name, as PKMN Arena and Showdown do, so its `|tier|` line no
  longer ends in "OTS". Its id and forced-open sheets are unchanged.
- LICENSE: the copyright holder's name is corrected to David Cabatingan
  (0.1.0's packages carry a misspelling).

### Added

- `Dex::mega_forme` and `EventHandlers::has_event`. No public type changed.
- `examples/quickstart.rs`, and `--log` for `examples/bench.rs`.
- `refsim/bench_showdown.js`: Showdown's own throughput on the same random
  games, for comparison.
- Documentation: the README reorganised around why to use Ninjask, how, and
  how to contribute; crate-level docs for docs.rs; CONTRIBUTING.md; issue and
  pull request templates.

## 0.1.0

First public release.

- Pokémon Champions VGC doubles (Reg M-C) engine in Rust, matching Pokémon
  Showdown at the pinned commit (`refsim/SHOWDOWN_COMMIT`) log line for log
  line in reference mode, on every supported move, item and ability.
- Python bindings (`ninjask`): `Dex`, `Battle`, `Tracker`, worlds for
  search, the damage and turn-order calculation, and the parity checks.
- The Python package bundles the format exports for Reg M-C (closed and open
  team sheets), Reg M-B and the Champions doubles custom game.
