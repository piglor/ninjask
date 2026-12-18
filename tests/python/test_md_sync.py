"""The engine at the Regulation M-D pin: what changed in Showdown's battle core, replayed.

Each test plays synthetic games of `check_reference.py` (Showdown and the engine, compared after every
input) and asserts that no game diverges on the named behaviour; a divergence of another kind is
left to the other checks of the pin sync.
"""

from __future__ import annotations

import importlib.util

import pytest

ninjask = pytest.importorskip("ninjask")

from ninjask.paths import ENGINE_ROOT, SHOWDOWN_DIR  # noqa: E402

needs_showdown = pytest.mark.skipif(
    not (SHOWDOWN_DIR / "dist").exists(),
    reason="Pokémon Showdown not built (scripts/setup_showdown.sh)",
)


def _check_reference():
    spec = importlib.util.spec_from_file_location("check_reference", ENGINE_ROOT / "scripts" / "check_reference.py")
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


@pytest.fixture(scope="module")
def reference():
    cr = _check_reference()
    cr._init_worker(False, (), True, None)
    return cr


def _divergences(reference, games):
    found = []
    for g in games:
        _, _, divergence = reference.run_game((g, 0))
        if divergence is not None:
            found.append((g, str(divergence)))
    return found


@needs_showdown
def test_a_fainted_active_with_nobody_to_switch_in_keeps_its_status(reference):
    """Showdown's `checkFainted` skips a side that cannot switch: its fainted actives get no `fnt`
    status and no switch flag (at the pin, 1146 of 1297 divergent synthetic games differed here)."""
    wrong = [d for d in _divergences(reference, range(40)) if 'showdown null, engine "fnt"' in d[1]]
    assert not wrong, [g for g, _ in wrong]


@needs_showdown
def test_a_switch_request_runs_the_update_event_before_the_switch(reference):
    """`runPursuitActivation` runs BeforeSwitchOut and eachEvent('Update') when the switch is
    requested (U-turn, Eject Button), once; with a speed tie its sort draws before the request."""
    games = [53, 101, 232, 264, 370]
    wrong = [d for d in _divergences(reference, games) if "runPursuitActivation" in d[1]]
    assert not wrong, [g for g, _ in wrong]


@needs_showdown
def test_a_bench_pokemon_queued_to_switch_in_is_not_a_switch_option(reference):
    """`possibleSwitches` leaves out the Pokémon already queued to switch in: with both sides
    replacing a fainted active, the side that passed has nobody left to switch in, so no second
    switch request is made (the battle used to stop after the first replacement)."""
    games = [92, 399, 502, 719, 748]
    assert _divergences(reference, games) == []
