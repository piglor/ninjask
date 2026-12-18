"""scripts/areneon/rerecord_rows.py: the candidates it makes again for a switch request are the reference enumerator's."""
import importlib.util
from pathlib import Path

from n1_fixtures import battles, dex, scenarios

PATH = Path(__file__).resolve().parents[2] / "scripts" / "areneon" / "rerecord_rows.py"
spec = importlib.util.spec_from_file_location("rerecord_rows", PATH)
rerecord_rows = importlib.util.module_from_spec(spec)
spec.loader.exec_module(rerecord_rows)


def test_the_engines_switch_candidates_equal_the_recorded_reference_lists():
    checked = 0
    for row in battles():
        for (viewer, i), legal in rerecord_rows.engine_legal(row, dex()).items():
            recorded = row["requests"][viewer][i].get("legal")
            assert recorded is not None and legal == recorded, (row["id"], viewer, i)
            checked += 1
    assert checked > 0


def test_a_pokemon_whose_switch_is_queued_is_not_a_candidate_of_the_switch_request():
    row, _ = next(c for c in scenarios() if c[0]["id"] == "switchin-already-in-emergency-exit")
    legal = rerecord_rows.engine_legal(row, dex())
    assert legal and all("switch 4" not in entry["choices"] for entry in legal.values())


def test_rerecord_makes_the_switch_candidates_again_and_keeps_the_other_fields():
    import copy

    old = copy.deepcopy([r for r in battles() if any(q["phase"] == "forceSwitch" for v in ("p1", "p2") for q in r["requests"][v])][:2])
    assert old
    new = copy.deepcopy(old)
    traces = [{"id": r["id"], "writes": []} for r in old]
    truth = copy.deepcopy(old)
    for row in old:  # a stale list on every switch request, with the request hash unchanged
        for v in ("p1", "p2"):
            for q in row["requests"][v]:
                if q["phase"] == "forceSwitch":
                    q["legal"] = {"choices": ["stale"], "pending": []}
    kept, left_out = rerecord_rows.rerecord(old, new, traces, dex())
    assert left_out == [] and len(kept) == len(old)
    for (row, _), real in zip(kept, truth):
        assert row["requests"] == real["requests"]
        assert row["channels"] == real["channels"] and row["id"] == real["id"]


def test_engine_legal_refuses_a_choice_that_brings_two_requests(monkeypatch):
    import pytest

    row = next(r for r in battles())

    class Twice:
        def __init__(self, *a, **k):
            pass

        def reset(self, *a):
            pass

        def channel(self, *a):
            return ["|request|{}", "|request|{}"]

    import ninjask

    monkeypatch.setattr(ninjask, "Batch", Twice)
    with pytest.raises(ValueError, match="2 requests"):
        rerecord_rows.engine_legal(row, dex())
