#!/usr/bin/env python3
"""Runs every check that a change of the instruments needs and keeps what each said: `python3 tools/evidence.py`.

Prints a table for the pull request and the folder with the whole output of each check, for the reviewer to read. What passed or failed with
exactly these sources, in any checkout of this repository on this computer, is not run again; `--again` runs it all the same.
`--list` only shows what is there. Ends with 1 if a check failed or did not run."""
import hashlib
import json
import os
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from check_sounds import LAB, ROOT, WASM, files, keep, store, total

NODE = "node"
# (name, command, folder). Those of one group run at the same time. The load needs the computer for itself.
GROUPS = [
    [("unit tests", [sys.executable, "tools/unit_tests.py"], ROOT)],
    [("plugin", [sys.executable, "tools/build_plugin.py"], ROOT)],
    [("sounds of the presets", [NODE, "tests/plugin/sounds.test.ts"], ROOT), ("sounds, isolated", [NODE, "tests/plugin/sounds.test.ts", "--isolated"], ROOT),
     ("screen", [NODE, "tests/plugin/screen.test.ts"], ROOT), ("recordings", [NODE, "crates/grand-piano/recordings/recordings.test.ts"], ROOT),
     ("lab for the load", ["cargo", "build", "--release", "--lib", "--target", "wasm32-unknown-unknown"], LAB)],
    [("load", [NODE, "load.mjs"], LAB)],
    [("sound checks", [sys.executable, "tools/check_sounds.py"], ROOT)],
]
# What a check builds, and what others read that is not a source of this repository: a file that was built, or the engine of soraotoDSL.
MAKES = {"plugin": ROOT / "dist/plugin.wasm", "lab for the load": WASM}
READS = {"sounds of the presets": ("plugin", "engine"), "sounds, isolated": ("plugin", "engine"), "screen": ("plugin", "engine"), "recordings": ("plugin", "engine"), "load": ("lab for the load",)}


def engine(folder):
    """The sum of the engine of soraotoDSL in `folder`, or nothing."""
    built = [folder / "build/engine" / n for n in ("engine-wasm.wasm", "relay.wasm")]
    if not all(n.is_file() for n in built):
        return None
    listed = subprocess.run(["git", "ls-files", "-co", "--exclude-standard", "engine"], cwd=folder, capture_output=True, text=True, check=True).stdout.split("\n")
    of = hashlib.sha256()
    for file in [*built, *(folder / n for n in sorted(listed) if n.endswith((".ts", ".json")))]:
        if file.is_file():
            of.update(str(file.relative_to(folder)).encode() + file.read_bytes())
    return of.hexdigest()


def short(name, text):
    """What a check says in a few words."""
    if name == "unit tests":
        return (re.search(r"^\d+ passed, \d+ failed.*$", text, re.M) or [""])[0]
    if name == "plugin":
        return (re.search(r"sha256 \w+", text) or [""])[0][:23]
    if name == "load":
        rows = [line.split("\t") for line in text.split("\n") if line.count("\t") == 2]
        most = lambda moving: max((float(r[2]) for r in rows if r[0].endswith(" moving") == moving and "acoustic_guitar" not in r[0]), default=0.0)
        return f"at most {most(False):.2f} of the guitar, {most(True):.2f} while both move"
    if name == "sound checks":
        sounds = re.findall(r"^(PASS|FAIL) \w+$", text, re.M)
        return f"{sounds.count('PASS')} sounds pass, {sounds.count('FAIL')} fail"
    return ""


def everything():
    """The sum of every source that a check is made of. The texts of `metadata` and the license are packed into the plugin."""
    return total([*files("crates", "tools", "experiments/instrument-models", "tests", "rust-toolchain.toml", "LICENSE", but=(".md",)), *files("metadata", but=("Cargo.toml", "Cargo.lock"))])


def main():
    key = everything()
    place = store().parent / "evidence" / key[:16]
    log = lambda name: place / (name.replace(",", "").replace(" ", "-") + ".txt")

    # Another checkout of this repository has no soraotoDSL next to it.
    dsl = Path(os.environ.get("SORAOTO_DSL_DIR") or store().parent.parent.parent / "soraoto_dsl").resolve()
    there = lambda what: engine(dsl) if what == "engine" else hashlib.sha256(MAKES[what].read_bytes()).hexdigest() if MAKES[what].is_file() else None

    def known(name):
        """What was found, if that still holds for what the check read."""
        at = log(name).with_suffix(".json")
        if not at.exists() or "--again" in sys.argv:
            return None
        found = json.loads(at.read_text("utf-8"))
        for what in READS.get(name, ()):
            if found["read"][what] != (there(what) if what == "engine" else (known(what) or {}).get("made")):
                return None
        return found

    def one(check):
        name, command, folder = check
        found = known(name)
        # What others still have to read must be what was built from these sources.
        missing = name in MAKES and "--list" not in sys.argv and any(name in reads and not known(reader) for reader, reads in READS.items()) and there(name) != (found or {}).get("made")
        if found and not missing:
            return name, found
        if "--list" in sys.argv:
            return name, {"state": "NOT RUN", "seconds": 0, "says": ""}
        start, read = time.time(), {what: there(what) for what in READS.get(name, ())}
        done = subprocess.run(["nice", *command], cwd=folder, env={**os.environ, "SORAOTO_DSL_DIR": str(dsl)}, capture_output=True, text=True)
        text = done.stdout + done.stderr
        answer = {"state": "BLOCKED" if "BLOCKED" in text else "FAIL" if done.returncode else "PASS", "seconds": round(time.time() - start), "says": short(name, text), "read": read, "made": there(name) if name in MAKES else None}
        if everything() != key or read != {what: there(what) for what in read}:
            return name, {**answer, "state": "BLOCKED", "says": "a source or what it read changed meanwhile"}
        place.mkdir(parents=True, exist_ok=True)
        log(name).write_text(text, "utf-8")
        if answer["state"] != "BLOCKED":
            keep(log(name).with_suffix(".json"), answer)
        return name, answer

    rows = []
    for group in GROUPS:
        with ThreadPoolExecutor(len(group)) as pool:
            rows += zip(group, pool.map(one, group))
    commit = subprocess.run(["git", "rev-parse", "--short", "HEAD"], cwd=ROOT, capture_output=True, text=True).stdout.strip()
    dirty = subprocess.run(["git", "status", "--porcelain"], cwd=ROOT, capture_output=True, text=True).stdout.strip()
    print(f"Commit `{commit}`{' with changes that are not committed' if dirty else ''}, sources `{key[:16]}`\n\n| Check | Command | Result | |\n| --- | --- | --- | --- |")
    for (name, command, _), (_, answer) in rows:
        shown = " ".join("python3" if c == sys.executable else c for c in command)
        print(f"| {name} | `{shown}` | {answer['state']} | {answer['says']} |")
    print(f"\nThe whole output: {place}")
    sys.exit(any(a["state"] != "PASS" for _, (_, a) in rows))


if __name__ == "__main__":
    main()
