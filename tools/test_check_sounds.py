#!/usr/bin/env python3
"""Looks whether `check_sounds.py` checks every sound again that a change may alter, then breaks each tool that it calls and looks whether it
fails: `python3 tools/test_check_sounds.py`."""
import contextlib
import io
import os
import re
import sys

import check_sounds
import evidence

REAL, said = check_sounds.run, {}
# What a broken tool says must not be kept as what was found.
check_sounds.keep = lambda *_: None


def ends_with(change):
    """The exit code for two sounds that pass, when `change` may alter the answer of each tool."""

    def run(command, *rest, **env):
        # The tools themselves are the same in every case, so each is asked only once.
        asked = repr((command, rest, sorted(env.items())))
        if asked not in said:
            said[asked] = REAL(command, *rest, **env)
        return change(str(command[0]), *said[asked])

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


def altered(file, text=None):
    """The models whose sounds are checked again when `file` changes, or comes new with this text."""
    asked = [sounds.split()[0] for sounds in check_sounds.PLAYED.values()]
    path, before = check_sounds.ROOT / file, check_sounds.keys(asked)
    was = None if text else path.read_bytes()
    read, listed = check_sounds.Path.read_bytes, check_sounds.files
    # Nothing is written: another program may be reading the sources.
    check_sounds.Path.read_bytes = lambda p: (was or b"") + b"changed" if p == path else read(p)
    if text:
        check_sounds.files = lambda *folders, **how: sorted([*listed(*folders, **how), file])
        check_sounds.Path.read_text, real = (lambda p, *a: text if p == path else real(p, *a)), check_sounds.Path.read_text
    try:
        after = check_sounds.keys(asked)
    finally:
        check_sounds.Path.read_bytes, check_sounds.files = read, listed
        if text:
            check_sounds.Path.read_text = real
    return {m for m, n in zip(check_sounds.PLAYED, asked) if before[n] != after[n]}


MODELS, LAB = "crates/instruments/src/", "experiments/instrument-models/"
ALL = set(check_sounds.PLAYED)
# Found by changing a number in each file and listening which instruments gave other bits. More may be checked again, but not fewer.
NEEDED = {
    MODELS + "free.rs": {"free"}, MODELS + "strings.rs": {"violin"}, MODELS + "violin.rs": {"violin"}, MODELS + "half.rs": {"free", "violin", "wind"},
    MODELS + "bars.rs": {"bars"}, MODELS + "voice.rs": {"voice"}, MODELS + "sine.rs": {"voice", "wind"}, MODELS + "tanh.rs": {"wind"}, MODELS + "bore.rs": {"wind"},
    MODELS + "wind.rs": {"wind"}, MODELS + "wind/four.rs": {"wind"}, MODELS + "plucked.rs": {"plucked"}, MODELS + "hands.rs": {"plucked", "violin"},
    MODELS + "generated_even.rs": {"plucked", "violin"}, "crates/instruments/winds.txt": {"wind"}, "crates/instruments/build.rs": {"wind"}, MODELS + "tube.rs": {"wind"},
    MODELS + "same.rs": ALL, MODELS + "lib.rs": ALL, "crates/plucked-string-core/src/simd.rs": ALL, "tools/pitch-check/src/lib.rs": ALL, "tools/noise-audit/src/lib.rs": ALL,
    "tools/check_sounds.py": ALL, LAB + "examples/check.rs": ALL, LAB + "examples/audition.rs": ALL, LAB + "src/measure.rs": ALL, "Cargo.lock": ALL,
}


def compiler_from(folder):
    """What counts as the compiler when the checks are started in `folder`."""
    here, check_sounds.compilers = os.getcwd(), b""
    os.chdir(folder)
    try:
        check_sounds.total([])
        return check_sounds.compilers
    finally:
        os.chdir(here)


def other_evidence(file):
    """Whether everything is run again when `file` changes."""
    path, read, before = check_sounds.ROOT / file, check_sounds.Path.read_bytes, evidence.everything()
    check_sounds.Path.read_bytes = lambda p: read(p) + (b"changed" if p == path else b"")
    try:
        return evidence.everything() != before
    finally:
        check_sounds.Path.read_bytes = read


failed = 0
for file in ("metadata/archive/docs/guide.md", "LICENSE", "metadata/presets.json", "crates/instruments/src/tests.rs", "tests/plugin/sounds.json", "rust-toolchain.toml", "tools/evidence.py"):
    good = other_evidence(file)
    failed += not good
    print(f"{'PASS' if good else 'FAIL'} a change of {file} asks for new evidence")
for file, needed in NEEDED.items():
    got = altered(file)
    failed += not needed <= got
    print(f"{'PASS' if needed <= got else 'FAIL'} a change of {file} checks again: {', '.join(sorted(got))}")
for what, good in {
    "a file that no model is known to use counts for all": altered(MODELS + "unheard_of.rs", "pub fn x() {}") == ALL,
    "a change of the free reeds leaves the others as they were found": altered(MODELS + "free.rs") == {"free"},
    # `table.rs` and `build.rs` only hand over what was practised before.
    "what is practised is named after all that it is made of": {check_sounds.Path(n).name for n in check_sounds.made_of()["wind"] if n.endswith(".rs")} - {"table.rs", "build.rs"}
    <= set(re.findall(r'include_str!\("(?:\w+/)?(\w+\.rs)"\)', (check_sounds.ROOT / MODELS / "practise.rs").read_text("utf-8"))),
    "the compiler is asked in the folder of this repository": compiler_from("/") == compiler_from(check_sounds.ROOT),
    "every sound has its model": sorted(n for names in check_sounds.PLAYED.values() for n in names.split()) == sorted(check_sounds.sounds()),
}.items():
    failed += not good
    print(f"{'PASS' if good else 'FAIL'} {what}")
for name, (want, change) in CASES.items():
    got = ends_with(change)
    failed += got != want
    print(f"{'PASS' if got == want else 'FAIL'} {name}: exit {got}")
sys.exit(1 if failed else 0)
