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
