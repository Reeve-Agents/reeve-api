#!/usr/bin/env python3
"""Plants the defects of docs/06-design/delivery/INC-4-planted-defects.jsonl one at a time.

For each line: replace `old` by `new` once in `file`, run the test command of its `run` group,
put the file back, and say CAUGHT (a test failed), SURVIVED (all tests passed) or BUILD-ERROR.
Exit code 1 when a defect that is meant to be caught was not. Run it from the repository root, with
nothing else building: it edits files in place and puts each back (also when stopped with Ctrl-C).

    python3 scripts/dev/plant-defects.py                 # all
    python3 scripts/dev/plant-defects.py slot- files-    # only ids that start with these
"""
import json, os, subprocess, sys

ROOT = os.getcwd()
RUN = {
    "control": "cargo test -p reeve-control --locked --test all",
    "verify": "cargo test -p reeve-verify --locked",
}
SPECS = os.path.join(ROOT, "docs/06-design/delivery/INC-4-planted-defects.jsonl")


def main(prefixes):
    specs = [json.loads(line) for line in open(SPECS) if line.strip()]
    if prefixes:
        specs = [s for s in specs if s["id"].startswith(tuple(prefixes))]
    gaps = 0
    for s in specs:
        path = os.path.join(ROOT, s["file"])
        original = open(path).read()
        assert original.count(s["old"]) == 1, ("text not found exactly once", s["id"])
        open(path, "w").write(original.replace(s["old"], s["new"], 1))
        try:
            r = subprocess.run(RUN[s["run"]], shell=True, capture_output=True, text=True)
        finally:
            open(path, "w").write(original)
        failed = [
            l.strip()[5:-9]
            for l in (r.stdout + r.stderr).splitlines()
            if l.strip().startswith("test ") and l.strip().endswith("FAILED")
        ]
        # The builder crate has one test that fails on a few machines; it is not in these groups.
        if r.returncode == 0:
            verdict = "SURVIVED"
        elif failed:
            verdict = "CAUGHT"
        else:
            verdict = "BUILD-ERROR"
        expected = s["status"] == "caught"
        if expected and verdict != "CAUGHT":
            gaps += 1
        mark = "" if expected == (verdict == "CAUGHT") else "  <-- GAP" if expected else "  (equivalent, as noted)"
        print(f"{verdict:11} {s['id']:10} {s['what']}{mark}", flush=True)
    print(f"{len(specs)} planted, {gaps} gaps")
    return 1 if gaps else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
