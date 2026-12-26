"""Recorded Regulation M-D battles replayed on Showdown and the engine, compared after every input.

`tests/fixtures/areneon/replays/b189.json` is a synthetic battle (seed, both packed teams, every choice in the order it was
sent) of Areneon's search-fidelity corpus. The replay plays it through `check_reference.py` (Showdown and the engine, the log,
the state, the requests and the random number generator compared after every input) and fails on the first difference.
"""

from __future__ import annotations

import importlib.util
import json
import os

import pytest

ninjask = pytest.importorskip("ninjask")

from ninjask.paths import ENGINE_ROOT, SHOWDOWN_DIR  # noqa: E402
from ninjask.refsim import RefSim  # noqa: E402

FORMAT = "gen9championsvgc2026regmd"
REPLAYS = ENGINE_ROOT / "tests" / "fixtures" / "areneon" / "replays"

needs_showdown = pytest.mark.skipif(
    not (SHOWDOWN_DIR / "dist").exists(),
    reason="Pokémon Showdown not built (scripts/setup_showdown.sh)",
)


@pytest.fixture(scope="module")
def world():
    """check_reference.py read for Regulation M-D, a reference simulator and the engine's dex."""
    saved = os.environ.get("NINJASK_FORMAT")
    os.environ["NINJASK_FORMAT"] = FORMAT
    try:
        path = ENGINE_ROOT / "scripts" / "check_reference.py"
        spec = importlib.util.spec_from_file_location("check_reference_md_replay", path)
        assert spec and spec.loader
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
    finally:
        if saved is None:
            del os.environ["NINJASK_FORMAT"]
        else:
            os.environ["NINJASK_FORMAT"] = saved
    sim = RefSim()
    yield module, sim, ninjask.dex(FORMAT)
    sim.close()


class _Script:
    """Stands in for the `random.Random` of `check_reference.play`: each player's recorded choices, in the order they were sent.

    `play` builds the legal choices of the request it answers just before it picks one, so the player is read there
    (`module.joint_choices` and `module.team_preview_choices` are wrapped to note whose request it is).
    """

    def __init__(self, choices: list[dict]) -> None:
        self.queues = {p: [c["choice"] for c in choices if c["player"] == p] for p in ("p1", "p2")}
        self.side = ""
        self.sent = 0

    def note(self, request: dict) -> None:
        self.side = request["side"]["id"]

    def choice(self, options):
        queue = self.queues[self.side]
        assert queue, f"the recording has no choice left for {self.side} after {self.sent} sent"
        self.sent += 1
        return queue.pop(0)


def replay(world, name: str) -> int:
    module, sim, d = world
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert recording["format"] == FORMAT
    script = _Script(recording["choices"])
    joint, preview, limit = module.joint_choices, module.team_preview_choices, module.TURN_LIMIT
    skipped = module.SKIP

    def noting(real):
        def wrapped(request, *args, **kwargs):
            script.note(request)
            return real(request, *args, **kwargs)

        return wrapped

    module.joint_choices, module.team_preview_choices = noting(joint), noting(preview)
    module.TURN_LIMIT = 1001  # a recording is played to its end; Showdown ends every battle at turn 1000
    module.SKIP = tuple(start for start in skipped if start != "|-hint|")  # hints are lines of the battle too
    try:
        module.play(sim, d, recording["seed"], recording["teams"]["p1"], recording["teams"]["p2"], script, False)
    finally:
        module.joint_choices, module.team_preview_choices, module.TURN_LIMIT = joint, preview, limit
        module.SKIP = skipped
    assert not any(script.queues.values()), f"recorded choices were not used: {script.queues}"
    return script.sent


@needs_showdown
def test_b189_agrees_with_showdown_after_every_input(world):
    """The battle in which a Flareon in the sun burns a Umbreon down with Flamethrower on turn 8."""
    assert replay(world, "b189") == 33


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "once-terrain-pulse",
        "once-weather-ball",
        "once-infiltrator-screen",
        "once-infiltrator-substitute",
        "once-stalwart-substitute",
        "fresh-219777",
    ],
)
def test_what_is_fixed_once_per_move_use_does_not_change_between_its_hits(world, name):
    """The first hit starts a terrain or weather, or costs the user its ability: the second hit keeps the power, the
    screens it ignores and the substitute it bypasses, as `onModifyMove` runs once per use (the recording says which)."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
def test_a_forced_switch_answered_while_the_partners_switch_waits(world):
    """Golisopod leaves at once by Emergency Exit while the partner's switch to Heliolisk waits (Areneon #1859)."""
    recording = json.loads((REPLAYS / "waiting-switch-targeted-17975.json").read_text())
    assert replay(world, "waiting-switch-targeted-17975") == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "fainted-mortal-spin-leech-seed",
        "fainted-rapid-spin-trap",
        "fainted-thief-sticky-hold",
        "fainted-covet-sticky-hold",
        "targeted-13539",
    ],
)
def test_what_follows_a_hit_whose_user_a_contact_reaction_knocked_out(world, name):
    """The Champions mod runs a move's `onAfterHit` for a user with no HP left, and `removeVolatile` does nothing to it:
    its Leech Seed or trap stays, and Thief and Covet still ask the target for its item (the recording says which)."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "second-hit-immune-doublehit",
        "second-hit-immune-drainpunch",
        "second-hit-immune-hammerarm",
        "second-hit-immune-outrage",
        "second-hit-immune-dragondarts",
        "second-hit-scrappy-doublehit",
        "targeted-53262",
    ],
)
def test_type_immunity_is_asked_at_every_hit(world, name):
    """Soak made Mimikyu a Water type; the first hit breaks its Disguise, it is Ghost and Fairy again, and the second hit has
    no effect. What the move ignores stays as it was when it was used: a Scrappy user hits twice."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
def test_the_accuracy_event_runs_for_the_targets_left_after_flash_fire(world):
    """Flash Fire makes the shared move sure to hit, but the Accuracy event still runs for the other target of a spread move:
    two equally fast No Guard users draw their order there."""
    recording = json.loads((REPLAYS / "flash-fire-spread-equal-no-guards.json").read_text())
    assert replay(world, "flash-fire-spread-equal-no-guards") == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "immunity-order-sandstorm",
        "immunity-order-yawn",
        "immunity-order-toxic",
        "immunity-order-helping-hand",
        "immunity-order-confusion",
        "immunity-order-throat-chop",
        "immunity-order-rage-powder",
    ],
)
def test_the_immunity_event_draws_the_order_of_dig_and_magnet_rise(world, name):
    """Both volatiles of an underground Dedenne answer the Immunity event with equal priority and Speed: sandstorm damage, a
    status, a new volatile and Rage Powder each ask for them, and each draws their order."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize("name", ["side-event-equal-stats", "side-event-equal-speeds"])
def test_a_move_aimed_at_a_side_goes_by_the_current_speed(world, name):
    """Sap Sipper and Soundproof answer a move aimed at their side in the order of their current Speed (only Magic Bounce goes
    by the plain stat): a draw when those are equal, none when only the stats are."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
def test_a_thrown_berry_draws_the_order_of_ripen_and_liquid_ooze(world):
    """The thrower is the source of the berry's heal: its Liquid Ooze ties with the Ripen of an equally fast target."""
    recording = json.loads((REPLAYS / "fling-berry-ripen-liquid-ooze.json").read_text())
    assert replay(world, "fling-berry-ripen-liquid-ooze") == len(recording["choices"])


@needs_showdown
def test_taunt_ends_once(world):
    """Mental Herb ends Taunt in the residual step, after the handlers were collected: Taunt's own turn to end does nothing."""
    recording = json.loads((REPLAYS / "taunt-ends-once.json").read_text())
    assert replay(world, "taunt-ends-once") == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name", ["red-cards-in-magic-room", "gigaton-hammer-again-sweet-veil", "gigaton-hammer-again-fainted"]
)
def test_what_does_nothing_still_counts(world, name):
    """A Red Card its holder ignores still sorts, and so do the handlers for the volatile that marks a repeated Gigaton Hammer;
    that volatile does not come off a user with no HP left, which then gets no hint."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "protect-broken-by-a-lost-ability",
        "revived-leftovers-holder-in-the-residual-sort",
        "revived-flame-orb-holder-in-the-residual-sort",
    ],
)
def test_what_was_kept_and_who_is_counted(world, name):
    """The ability that went through Protect is named at every hit, also after a hit took it from the user; the item of a
    Pokémon revived in its slot counts in the residual sort before that Pokémon is back in."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "baneful-bunker-infiltrator-safeguard",
        "grassy-glide-protean-quick-guard",
        "sparkling-aria-receiver-sheer-force",
        "expanding-force-protean-wide-guard",
    ],
)
def test_the_move_in_use_keeps_what_it_started_with(world, name):
    """Showdown marks the move in use (`infiltrates`, `priority`, `target`, `hasSheerForce`) and reads the mark later: a user whose
    ability or type changed meanwhile does not change it, and another move's status has no mark (the recording says which)."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize("name", ["suppressed-shadow-tag-in-the-trap-sort", "suppressed-receiver-in-the-faint-sort"])
def test_a_suppressed_ability_still_sorts(world, name):
    """An ability under Gastro Acid ties with an equally fast handler, which draws, and is skipped when it is run."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "draws-suppressed-shadow-tag",
        "draws-suppressed-poison-heal",
        "draws-revived-leftovers",
        "draws-thawing-move",
        "draws-mega-beside-focus-punch",
        "draws-choice-specs-on-a-curse-at-an-ally",
        "draws-choice-specs-on-expanding-force",
        "draws-fairy-lock-beside-two-guards",
    ],
)
def test_only_the_requests_show_a_draw_of_another_shape_or_place(world, name):
    """A handler that ties with nobody still counts in the length of the shuffle between the others, and a Mega Evolution's
    Speed is asked before Focus Punch's target. A move whose own handler changed its target type draws a target before a Choice
    item adds its volatile. Fairy Lock's handler comes after a side's guards once it has trapped. Without any of these the generator moves on alike, and only the requests
    differ: the recording holds Showdown's draws after every step."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert recording["format"] == FORMAT
    teams = recording["teams"]
    battle = ninjask.Battle.reference(
        world[2], teams["p1"], teams["p2"], recording["seed"], names=("p1", "p2"), record_draws=True
    )

    def as_tuples(draws):
        return [(method, list(args), list(result)) for method, args, result in draws]

    assert battle.take_draws() == as_tuples(recording["start"])
    for number, step in enumerate(recording["steps"]):
        for c in step["choices"]:
            battle.choose(c["player"], c["choice"])
        assert battle.take_draws() == as_tuples(step["draws"]), number


@needs_showdown
def test_a_dragged_in_pokemon_shares_the_switch_in_event_of_the_queued_ones(world):
    """Round moves the next Round to the front of the queue, between a switch and its `runSwitch`. Its user is dragged out by
    a Red Card there: the Pokémon that comes in and the one still queued answer one SwitchIn event, the faster first."""
    recording = json.loads((REPLAYS / "dragged-in-beside-a-queued-switch-in.json").read_text())
    assert replay(world, "dragged-in-beside-a-queued-switch-in") == len(recording["choices"])


@needs_showdown
def test_stench_and_a_held_kings_rock_add_one_flinch_chance(world):
    """Each of the two adds its chance only to a move without a flinch; the thrown King's Rock then adds its own."""
    recording = json.loads((REPLAYS / "stench-throws-a-kings-rock.json").read_text())
    assert replay(world, "stench-throws-a-kings-rock") == len(recording["choices"])


@needs_showdown
def test_a_curse_that_became_a_move_at_its_user_asks_no_accuracy_event(world):
    """Golurk chose Curse as a Ghost and is a Water type when it moves: a status move at its user is sure to hit, and two
    equally fast No Guard draw nothing."""
    recording = json.loads((REPLAYS / "curse-of-a-ghost-that-lost-its-type.json").read_text())
    assert replay(world, "curse-of-a-ghost-that-lost-its-type") == len(recording["choices"])


@needs_showdown
def test_unaware_leaves_the_special_defense_stages_that_body_press_uses_in_wonder_room(world):
    """Unaware of the target ignores the user's stages of Attack, Defense and Special Attack only."""
    recording = json.loads((REPLAYS / "body-press-in-wonder-room-at-unaware.json").read_text())
    assert replay(world, "body-press-in-wonder-room-at-unaware") == len(recording["choices"])


@needs_showdown
def test_a_balloon_handed_on_during_a_hit_still_reports_that_it_is_gone(world):
    """One hit reaches two Pokémon. The first uses its Weakness Policy, and the second hands it an Air Balloon by
    Symbiosis. The balloon's reaction was collected before that, so it runs for a holder that has no item any more."""
    recording = json.loads((REPLAYS / "a-balloon-handed-on-during-a-hit.json").read_text())
    assert replay(world, "a-balloon-handed-on-during-a-hit") == len(recording["choices"])


@needs_showdown
def test_a_balloon_handed_on_during_a_hit_counts_as_used_by_its_first_holder(world):
    """Both Pokémon have Symbiosis: the item event of the first holder makes the other one hand the balloon back."""
    recording = json.loads((REPLAYS / "a-balloon-handed-on-and-back-during-a-hit.json").read_text())
    assert replay(world, "a-balloon-handed-on-and-back-during-a-hit") == len(recording["choices"])


@needs_showdown
def test_a_balloon_is_ignored_once_its_holder_was_given_klutz_by_the_same_hit(world):
    """Wandering Spirit swaps the abilities before the balloon's reaction runs, and its holder ignores items then."""
    recording = json.loads((REPLAYS / "a-balloon-ignored-after-a-swap-of-abilities.json").read_text())
    assert replay(world, "a-balloon-ignored-after-a-swap-of-abilities") == len(recording["choices"])


@needs_showdown
def test_an_item_handed_on_before_its_own_reaction_finds_nothing_to_use(world):
    """Weakness Policy and Mirror Herb use up their own item only (`useItem`): once Symbiosis has handed them on,
    their reaction to the same event does nothing. These two were right before the balloon's was."""
    for name in ("a-weakness-policy-handed-on-during-a-hit", "a-mirror-herb-handed-on-after-a-move"):
        recording = json.loads((REPLAYS / f"{name}.json").read_text())
        assert replay(world, name) == len(recording["choices"])


@needs_showdown
def test_a_thrown_mental_herb_does_not_use_the_item_that_replaced_it(world):
    """Symbiosis replaces the thrown item in the same Update. `useItem` refuses an item other than the one whose
    reaction calls it."""
    recording = json.loads((REPLAYS / "a-thrown-mental-herb-replaced-by-symbiosis.json").read_text())
    assert replay(world, "a-thrown-mental-herb-replaced-by-symbiosis") == len(recording["choices"])


@needs_showdown
def test_a_thrown_berry_does_not_eat_the_item_that_replaced_it(world):
    """The same for `eatItem`: Heal Block kept the Sitrus Berry uneaten until the Fling, and a Focus Sash follows it."""
    recording = json.loads((REPLAYS / "a-thrown-sitrus-berry-replaced-by-symbiosis.json").read_text())
    assert replay(world, "a-thrown-sitrus-berry-replaced-by-symbiosis") == len(recording["choices"])


@needs_showdown
def test_long_reach_takes_the_contact_that_shell_side_arm_has_gained(world):
    """The move's own ModifyMove makes it physical and gives it contact. The user's Long Reach (from Skill Swap)
    answers the event after that, so Rocky Helmet does not hurt the user."""
    recording = json.loads((REPLAYS / "shell-side-arm-with-long-reach.json").read_text())
    assert replay(world, "shell-side-arm-with-long-reach") == len(recording["choices"])


@needs_showdown
def test_a_physical_shell_side_arm_makes_contact(world):
    """The control: the same battle without Long Reach. Rocky Helmet hurts the user."""
    recording = json.loads((REPLAYS / "shell-side-arm-with-contact.json").read_text())
    assert replay(world, "shell-side-arm-with-contact") == len(recording["choices"])


@needs_showdown
def test_a_mega_stone_gained_in_battle_gives_no_mega_evolution(world):
    """Showdown asks once, when the battle starts, whether a Pokémon can Mega Evolve (`canMegaEvo`): Delphox takes the
    Delphoxite of a foe by Magician, and its next request offers no Mega Evolution."""
    recording = json.loads((REPLAYS / "mega-stone-gained-in-battle.json").read_text())
    assert replay(world, "mega-stone-gained-in-battle") == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "rampage-blocked-after-instruct",
        "rampage-blocked-by-kings-shield",
        "rampage-blocked-by-spiky-shield",
        "rampage-blocked-by-baneful-bunker",
        "rampage-bounced-move-blocked-by-protect",
        "rampage-bounced-move-blocked-by-wide-guard",
        "rampage-bounced-move-blocked-by-quick-guard",
    ],
)
def test_a_guard_drops_a_rampage_that_began_this_turn(world, name):
    """Every guard deletes the `lockedmove` of the user it blocks when that began or went on this turn, without the
    confusion. The user needs a second move in the turn: Raging Fury by Instruct, or a move that Magic Bounce sends back."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "magic-bounce-after-sap-sipper",
        "magic-bounce-after-overcoat",
        "magic-bounce-before-good-as-gold",
        "quick-guard-before-wide-guard",
    ],
)
def test_the_try_hit_handlers_of_a_spread_move_run_in_showdowns_order(world, name):
    """One event for all targets: by priority, then by the target's place, then in the order the handlers were added. The
    Good as Gold battle guards the priority; the others found a handler out of its place."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "bounced-spread-move-keeps-keen-eye",
        "bounced-spread-move-unaware-user",
        "bounced-spread-move-unaware-target",
    ],
)
def test_a_spread_move_that_was_sent_back_goes_on_to_its_other_target(world, name):
    """Magic Bounce uses a new move inside the first one. The first keeps its own mark (`ignoreEvasion` of Keen Eye), and the
    holder is Showdown's `activePokemon` from then on, so Unaware ignores no stage for the target that is left."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize("name", ["no-power-left-hits-for-0", "no-power-left-focus-band", "no-power-left-substitute"])
def test_a_move_without_power_left_hits_for_0(world, name):
    """`getDamage` returns 0 when the BasePower event leaves no power (Dragon Energy at 1 HP, halved by Misty Terrain): no roll and
    no HP lost, but the hit still runs the Damage event, shows its damage line and reaches a substitute."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name", ["hit-for-0-cursed-body", "hit-for-0-red-card", "hit-for-0-focus-punch", "hit-for-0-anger-point"]
)
def test_a_hit_for_0_still_counts_as_a_hit(world, name):
    """What follows a hit does not ask for its damage: Cursed Body rolls, Red Card is used, Focus Punch loses its focus and a
    critical hit reaches Anger Point."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize("name", ["damage-above-65535-is-cut", "damage-of-65536-is-0"])
def test_damage_is_cut_to_16_bits(world, name):
    """`modifyDamage` ends with a cut to 16 bits, after its minimum of 1. Stored Power with every boost gets there: 65573 deals 37,
    and 65536 deals 0 but still counts as a super effective hit for Weakness Policy."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name", ["aftermath-damp-tie", "aftermath-magic-guard-before-damp", "aftermath-damp-before-magic-guard"]
)
def test_damp_stops_aftermath_in_the_damage_event(world, name):
    """The event sorts its handlers before Damp stops the damage: two equally fast Damp holders draw, and an attacker with
    Magic Guard that is faster than the Damp holder still names Aftermath (a slower one does not: a guard)."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "try-heal-drain-from-suppressed-liquid-ooze",
        "try-heal-heal-pulse-from-liquid-ooze",
        "try-heal-life-dew-from-liquid-ooze",
        "try-heal-pollen-puff-from-liquid-ooze",
        "try-heal-shell-bell-from-liquid-ooze",
        "try-heal-teatime-from-liquid-ooze",
    ],
)
def test_every_heal_from_another_pokemon_sorts_the_try_heal_handlers(world, name):
    """Ripen of the healed Pokemon and Liquid Ooze of an equally fast source draw their order at any heal, also where
    Liquid Ooze does nothing (suppressed, or neither a drain nor Leech Seed nor Strength Sap)."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
def test_download_draws_nothing_beside_two_unaware_holders(world):
    """Download reads the unmodified stats, for which Showdown runs no ModifyBoost event."""
    recording = json.loads((REPLAYS / "download-beside-two-unaware.json").read_text())
    assert replay(world, "download-beside-two-unaware") == len(recording["choices"])


@needs_showdown
def test_octolock_lets_go_when_its_user_has_fainted_and_nobody_replaced_it(world):
    """The user falls to Perish Song after Octolock's own residual step; the target may switch at the next choice."""
    recording = json.loads((REPLAYS / "octolock-user-fainted-with-no-replacement.json").read_text())
    assert replay(world, "octolock-user-fainted-with-no-replacement") == len(recording["choices"])


@needs_showdown
def test_octolock_lets_go_when_its_user_was_revived_in_its_slot(world):
    """Revived by the last move of the turn, the user is not on the field in the residual step: no stat falls."""
    recording = json.loads((REPLAYS / "octolock-user-revived-in-its-slot.json").read_text())
    assert replay(world, "octolock-user-revived-in-its-slot") == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "future-sight-on-a-pokemon-revived-in-its-slot",
        "future-sight-on-a-revived-pokemon-behind-two-screens",
    ],
)
def test_future_sight_with_neither_pokemon_on_the_field_asks_nobody(world, name):
    """The target was revived in its slot and the user has left: two equally fast Unaware holders draw nothing, and
    neither do two screens on the target's side."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
def test_a_pokemon_that_passed_its_switch_request_runs_no_second_update(world):
    """Golisopod passes, its ally's Volt Switch asks the side again, then it leaves: `skipPursuit` still holds."""
    recording = json.loads((REPLAYS / "switch-request-passed-by-emergency-exit.json").read_text())
    assert replay(world, "switch-request-passed-by-emergency-exit") == len(recording["choices"])


@needs_showdown
def test_a_user_killed_by_rocky_helmet_uses_no_magician(world):
    """The hit loop resolves the faint first; the Sticky Hold holder is not asked for its item."""
    recording = json.loads((REPLAYS / "magician-user-killed-by-rocky-helmet.json").read_text())
    assert replay(world, "magician-user-killed-by-rocky-helmet") == len(recording["choices"])


@needs_showdown
def test_a_user_killed_by_rocky_helmet_uses_no_shell_bell(world):
    """No TryHeal event runs for it. The engine drew no order for any Shell Bell once, so an older one passes too."""
    recording = json.loads((REPLAYS / "shell-bell-user-killed-by-rocky-helmet.json").read_text())
    assert replay(world, "shell-bell-user-killed-by-rocky-helmet") == len(recording["choices"])


@needs_showdown
def test_tailwind_does_not_reach_a_pokemon_revived_in_its_slot(world):
    """Its plain Speed is below the other holder's, the double above: the order of two Future Sights shows it."""
    recording = json.loads((REPLAYS / "future-sight-order-with-a-revived-pokemon-in-tailwind.json").read_text())
    assert replay(world, "future-sight-order-with-a-revived-pokemon-in-tailwind") == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize("name", ["raging-fury-locked-before-the-recharge", "raging-fury-locked-before-dig"])
def test_of_two_locks_the_older_one_decides(world, name):
    """Instruct starts Infernape's rampage, then it makes its own move: the next request offers Raging Fury."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
def test_parting_shot_into_a_suppressed_mirror_armor_keeps_its_user_in(world):
    """`!target.hasAbility('mirrorarmor')` is asked with Gastro Acid: when no stat can fall any more, the user stays."""
    recording = json.loads((REPLAYS / "parting-shot-into-suppressed-mirror-armor.json").read_text())
    assert replay(world, "parting-shot-into-suppressed-mirror-armor") == len(recording["choices"])


@needs_showdown
def test_a_wish_that_never_comes_says_so_to_the_next_one(world):
    """The Wish of turn 256 is stuck in its slot (an 8-bit turn count); every later Wish there prints a hint and fails."""
    recording = json.loads((REPLAYS / "wish-stuck-after-turn-256.json").read_text())
    assert replay(world, "wish-stuck-after-turn-256") == len(recording["choices"])


@needs_showdown
def test_baton_pass_leaves_counter_behind(world):
    """Counter is `noCopy`. Blaziken chooses it after a failed Baton Pass and is Encored into that Baton Pass: the newcomer has
    no Counter volatile, so one handler fewer ties with those of an equally fast foe in the residual step."""
    recording = json.loads((REPLAYS / "baton-pass-leaves-counter.json").read_text())
    assert replay(world, "baton-pass-leaves-counter") == len(recording["choices"])


@needs_showdown
def test_psychic_terrain_stops_a_priority_that_an_ability_raised(world):
    """A guard, no fault was found here: Prankster's Thunder Wave and Gale Wings' Brave Bird fail at grounded targets."""
    recording = json.loads((REPLAYS / "psychic-terrain-raised-priority.json").read_text())
    assert replay(world, "psychic-terrain-raised-priority") == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "hit-tie-spiky-shield-over-focus-punch",
        "hit-tie-decorate-on-the-holder",
        "hit-tie-block-that-fails",
        "hit-tie-after-you-that-fails",
        "hit-tie-life-dew-at-full-hp",
        "hit-tie-roar-at-the-holder",
        "hit-tie-unseen-fist-through-the-shield",
        "hit-tie-unseen-fist-knocks-the-holder-out",
        "hit-tie-three-handlers-own-tempo",
        "hit-tie-three-handlers-anger-point",
        "hit-tie-ditto-transformed-into-chesnaught",
        "hit-tie-heal-bell-on-the-ally",
        "hit-tie-heal-bell-that-cures",
        "hit-tie-future-sight-lands-on-the-holder",
        "hit-control-spiky-shield-without-encore",
        "hit-control-encored-into-protect",
        "hit-control-heal-bell-beside-the-first-slot",
    ],
)
def test_two_volatiles_that_answer_the_hit_event_draw_their_order(world, name):
    """Encore turns a chosen Focus Punch into last turn's Spiky Shield. Both volatiles have an `onHit`, equal in all that
    `comparePriority` reads, so every move that reaches the Pokémon draws once more: the shield itself, and each later one
    that passes it, also when its effect fails (the recording says which). The generator is compared after every input, so
    each of these draws counts; the controls have one handler."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@pytest.mark.parametrize(
    "name",
    [
        "order-trick-hands-over-a-white-herb",
        "order-tie-red-card-and-berserk",
        "order-tie-eject-button-and-color-change",
        "order-tie-herbs-after-mega",
    ],
)
def test_handlers_are_asked_in_the_order_showdown_lists_them(world, name):
    """Showdown lists an event's handlers in a fixed order (status, volatiles, ability, item; the target's side before
    its foes) and sorts that list by swapping. So the place of one handler decides, with the same draws, which of two
    equal others comes first. The recording says which list each battle is about."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "blizzard-in-snow-with-mega-sol",
        "blizzard-in-snow",
        "thunder-in-rain-with-mega-sol",
        "aurora-veil-in-snow-with-mega-sol",
    ],
)
def test_mega_sol_changes_the_weather_a_pokemon_sees_and_not_the_fields(world, name):
    """Mega Sol lives in `Pokemon.effectiveWeather()`. Blizzard and Aurora Veil ask `field.isWeather` instead, so in snow
    they work for a user that took Mega Sol by Skill Swap as for any other; Thunder asks its target and drops to 50."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "teatime-electrified",
        "teatime-with-prankster-in-psychic-terrain",
        "teatime-with-prankster-into-quick-guard",
    ],
)
def test_teatime_asks_each_pokemon_the_whole_try_hit_event(world, name):
    """Teatime's `onHitField` runs TryHit for every active Pokémon, with the type and the priority the move has now: an
    electrified one is taken by Motor Drive, Volt Absorb and Lightning Rod, and Psychic Terrain keeps one with priority from
    a grounded foe. Quick Guard is the control: it stops only what Protect stops, which Teatime is not."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "future-sight-with-mega-sol-in-sand",
        "future-sight-after-its-mega-sol-user-left",
        "future-sight-into-a-substitute-beside-unaware",
        "future-sight-of-an-unaware-user-into-a-substitute",
    ],
)
def test_a_landing_future_sight_names_its_user_and_its_target(world, name):
    """`trySpreadMoveHit` with `notActive` makes Future Sight's user the active Pokémon and the Pokémon it hits the active
    target. A sandstorm asks the first (Mega Sol, here from Trace), Unaware asks both when a Substitute takes the hit. The
    control's user has left the field, so it has no ability and the sandstorm protects the Rock type."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "fainted-levitate-holder-keeps-a-queued-grassy-glide",
        "fainted-iron-ball-holder-keeps-a-queued-grassy-glide",
    ],
)
def test_a_fainted_pokemon_s_queued_grassy_glide_ignores_its_ability_and_item(world, name):
    """Its priority decides whether the move ties with that of an equally fast Pokémon, and a tie draws."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "poltergeist-twice-in-a-random-battle",
        "poltergeist-twice-after-the-berry-is-eaten",
        "poltergeist-twice-with-the-item-kept",
    ],
)
def test_each_hit_of_poltergeist_names_the_item_held_then(world, name):
    """Its TryHit runs at both hits of Parental Bond. After a berry eaten between them the line names no item."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "emergency-exit-after-a-berry-between-two-hits",
        "no-emergency-exit-from-half-without-a-heal",
    ],
)
def test_emergency_exit_adds_the_move_s_damage_to_the_hp_after_the_last_hit(world, name):
    """A berry eaten between two hits counts as HP the target had before the move."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])


@needs_showdown
@pytest.mark.parametrize(
    "name",
    [
        "magician-after-dragon-darts-leaves-the-first-item",
        "magician-after-dragon-darts-takes-the-second-item",
    ],
)
def test_magician_after_dragon_darts_asks_the_second_target_only(world, name):
    """`move.hitTargets` keeps the targets with an entry in the hit loop's result, and the first of two has none."""
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert replay(world, name) == len(recording["choices"])
