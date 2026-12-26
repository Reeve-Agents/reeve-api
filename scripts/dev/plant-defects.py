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
    # T-VF-751, with SPECS=docs/06-design/delivery/INC-10-planted-defects.jsonl.
    "promises": "sh scripts/dev/rust-queue.sh test -p reeve-app --locked --test all -- promises_attack::",
    "desk": "sh scripts/dev/rust-queue.sh test -p reeve-app --locked --test all -- desk::",
    # T-PL-969, with SPECS=docs/06-design/delivery/INC-4R-planted-defects.jsonl.
    "erase": "sh scripts/dev/rust-queue.sh test -p reeve-app --locked --test all -- erase_attack::",
    # T-VF-973, with SPECS=docs/06-design/delivery/INC-5-pay-planted-defects.jsonl: the pay computed twice.
    # The pay tests of both crates; the chain stops at the first test that turns red.
    "pay": "sh scripts/dev/rust-queue.sh test -p reeve-control --locked --lib -- pay_ && sh scripts/dev/rust-queue.sh test -p reeve-control --locked --test all -- pay_ && sh scripts/dev/rust-queue.sh test -p reeve-app --locked --test all -- pay ${SKIP:+--skip pay_random:: --skip pay_hold::}",
    # T-VF-975, with SPECS=docs/06-design/delivery/INC-5-planted-defects.jsonl.
    "money": "sh scripts/dev/rust-queue.sh test -p reeve-app --locked --test all -- money_attack::",
    "audit5": "sh scripts/dev/rust-queue.sh test -p reeve-app --locked --test all -- audit_inc5::",
    "figures": "sh scripts/dev/rust-queue.sh test -p reeve-app --locked --test all -- audit_inc4r:: tell_figures::",
    # T-VF-755, with SPECS=docs/06-design/delivery/INC-11-planted-defects.jsonl: the book computed twice.
    "book": "sh scripts/dev/rust-queue.sh test -p reeve-app --locked --test all -- book_attack::",
    "control": "cargo test -p reeve-control --locked --test all",
    "verify": "cargo test -p reeve-verify --locked",
    # The suites of T-VF-940 alone: a defect is only counted when one of them turns red.
    "inj-control": "cargo test -p reeve-control --locked --test all -- inc4_injection_suite::",
    "val-control": "cargo test -p reeve-control --locked --test all -- inc4_message_validation_suite::",
    "inj-app": "cargo test -p reeve-app --locked --test all inc4_injection::",
    # The program is built with the defect, then the whole path is walked in a browser window.
    "e2e": "cargo build -p reeve-app --bin reeve --locked && node scripts/e2e/runnable-reeve.mjs --lang en",
    # T-VF-952 and T-VF-954: the same, with one walk of an owner each (English, desktop, no window).
    "walk-kinds": "cargo build -p reeve-app --bin reeve --locked && node scripts/e2e/runnable-reeve.mjs --lang en --only walk-kinds --headless",
    "walk-runs": "cargo build -p reeve-app --bin reeve --locked && node scripts/e2e/runnable-reeve.mjs --lang en --only walk-runs --headless",
}
BROWSER = ("e2e", "walk-kinds", "walk-runs")
SPECS = os.path.join(ROOT, os.environ.get("SPECS", "docs/06-design/delivery/INC-4-planted-defects.jsonl"))


def main(prefixes):
    specs = [json.loads(line) for line in open(SPECS) if line.strip()]
    if prefixes:
        specs = [s for s in specs if s["id"].startswith(tuple(prefixes))]
    gaps = 0
    for s in specs:
        # A defect that is guarded in more than one place has `also`: more edits, planted together.
        edits = [(s["file"], s["old"], s["new"])] + [(a["file"], a["old"], a["new"]) for a in s.get("also", [])]
        originals = {}
        try:
            for file, old, new in edits:
                path = os.path.join(ROOT, file)
                text = open(path).read()
                originals.setdefault(path, text)
                assert text.count(old) == 1, ("text not found exactly once", s["id"])
                open(path, "w").write(text.replace(old, new, 1))
            r = subprocess.run(RUN[s["run"]], shell=True, capture_output=True, text=True)
        finally:
            for path, text in originals.items():
                open(path, "w").write(text)
        failed = [
            l.strip()[5:-9]
            for l in (r.stdout + r.stderr).splitlines()
            if l.strip().startswith("test ") and l.strip().endswith("FAILED")
        ]
        if s["run"] in BROWSER:
            # The script ends with 1 when a step fails; a build that fails ends with another code.
            walked = "scenario(s) failed" in r.stdout
            verdict = "SURVIVED" if r.returncode == 0 else "CAUGHT" if walked else "BUILD-ERROR"
        elif r.returncode == 0:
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
    if any(s["run"] in BROWSER for s in specs):
        # The program that is left in target/ must be the real one again.
        subprocess.run(RUN["e2e"].split(" && ")[0], shell=True, capture_output=True)
    print(f"{len(specs)} planted, {gaps} gaps")
    return 1 if gaps else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
