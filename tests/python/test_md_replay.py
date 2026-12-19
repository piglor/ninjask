"""A recorded Regulation M-D battle replayed on Showdown and the engine, compared after every input.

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
    """Stands in for the `random.Random` of `check_reference.play`: the recorded choices, in the order they were sent."""

    def __init__(self, choices: list[str]) -> None:
        self.choices = list(choices)
        self.sent = 0

    def choice(self, options):
        assert self.choices, f"the recording has no choice left after {self.sent}"
        self.sent += 1
        return self.choices.pop(0)


def replay(world, name: str) -> int:
    module, sim, d = world
    recording = json.loads((REPLAYS / f"{name}.json").read_text())
    assert recording["format"] == FORMAT
    script = _Script([c["choice"] for c in recording["choices"]])
    module.play(sim, d, recording["seed"], recording["teams"]["p1"], recording["teams"]["p2"], script, False)
    assert not script.choices, f"{len(script.choices)} recorded choices were not used"
    return script.sent


@needs_showdown
def test_b189_agrees_with_showdown_after_every_input(world):
    """The battle in which a Flareon in the sun burns a Umbreon down with Flamethrower on turn 8."""
    assert replay(world, "b189") == 33
