"""Plant one fault (throwaway control). Usage: plant.py T0|G0|T1|G1 read|both
T: the move's own onTryHit, G: the gem. 0: skipped though asked, 1: run though not asked. read: in the reading only; both: in the dealing too."""
import sys
fault, where = sys.argv[1:]
p = "src/moves/hit.rs"
s = open(p).read()
old = "if steps {\n                self.run_try_hit" if fault[0] == "T" else "if steps {\n                    self.run_source_try"
assert s.count(old) == 1
hit = "self.probe_reads_hit()" if where == "read" else "self.probe_run.is_some()"
cond = f"if steps && !{hit} {{" if fault[1] == "0" else f"if steps || {hit} {{"
open(p, "w").write(s.replace(old, old.replace("if steps {", cond)))
