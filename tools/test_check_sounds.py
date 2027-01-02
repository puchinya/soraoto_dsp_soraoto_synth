#!/usr/bin/env python3
"""Breaks each tool that `check_sounds.py` calls and looks whether it then fails: `python3 tools/test_check_sounds.py`."""
import contextlib
import io
import re
import sys

import check_sounds

REAL = check_sounds.run
# What a broken tool says must not be kept as what was found.
check_sounds.keep = lambda *_: None


def ends_with(change):
    """The exit code for two sounds that pass, when `change` may alter the answer of each tool."""

    def run(command, *rest, **env):
        return change(str(command[0]), *REAL(command, *rest, **env))

    check_sounds.run, sys.argv = run, ["check_sounds.py", "--again", "celesta", "harp_glass"]
    with contextlib.redirect_stdout(io.StringIO()):
        try:
            check_sounds.main()
        except SystemExit as end:
            return end.code


CASES = {
    "nothing is broken": (0, lambda tool, code, text: (code, text)),
    "the pitch check crashes": (1, lambda tool, code, text: (101, "panicked") if tool.endswith("release/pitch-check") else (code, text)),
    "the pitch check stops after one file": (1, lambda tool, code, text: (101, text.split("\n")[0]) if tool.endswith("release/pitch-check") else (code, text)),
    "one of two sounds is not finite": (1, lambda tool, code, text: (code, re.sub(r"(celesta .*not finite) 0", r"\1 5000", text)) if tool.endswith("audition") else (code, text)),
    "the check of the whole range crashes": (1, lambda tool, code, text: (101, "") if tool.endswith("examples/check") else (code, text)),
}
failed = 0
for name, (want, change) in CASES.items():
    got = ends_with(change)
    failed += got != want
    print(f"{'PASS' if got == want else 'FAIL'} {name}: exit {got}")
sys.exit(1 if failed else 0)
