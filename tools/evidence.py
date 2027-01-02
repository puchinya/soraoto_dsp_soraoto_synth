#!/usr/bin/env python3
"""Runs every check that a change of the instruments needs and keeps what each said: `python3 tools/evidence.py`.

Prints a table for the pull request and the folder with the whole output of each check, for the reviewer to read. What passed or failed with
exactly these sources, in any checkout of this repository on this computer, is not run again; `--again` runs it all the same.
`--list` only shows what is there. Ends with 1 if a check failed or did not run."""
import json
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

from check_sounds import LAB, ROOT, keep, sources, store

NODE = "node"
# (name, command, folder). Those of one group run at the same time. The load needs the computer for itself.
GROUPS = [
    [("unit tests", ["cargo", "test", "--workspace"], ROOT)],
    [("plugin", [sys.executable, "tools/build_plugin.py"], ROOT)],
    [("sounds of the presets", [NODE, "tests/plugin/sounds.test.ts"], ROOT), ("sounds, isolated", [NODE, "tests/plugin/sounds.test.ts", "--isolated"], ROOT),
     ("screen", [NODE, "tests/plugin/screen.test.ts"], ROOT), ("recordings", [NODE, "crates/grand-piano/recordings/recordings.test.ts"], ROOT),
     ("lab for the load", ["cargo", "build", "--release", "--lib", "--target", "wasm32-unknown-unknown"], LAB)],
    [("load", [NODE, "load.mjs"], LAB)],
    [("sound checks", [sys.executable, "tools/check_sounds.py"], ROOT)],
]


def short(name, text):
    """What a check says in a few words."""
    if name == "unit tests":
        counts = [re.findall(r"(\d+) (passed|failed|ignored)", line) for line in text.split("\n") if line.startswith("test result")]
        total = {what: sum(int(n) for line in counts for n, w in line if w == what) for what in ("passed", "failed", "ignored")}
        return ", ".join(f"{n} {what}" for what, n in total.items() if n or what != "ignored")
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


def main():
    key = sources(also=("tests",), but=(".md",))
    place = store().parent / "evidence" / key[:16]
    log = lambda name: place / (name.replace(",", "").replace(" ", "-") + ".txt")

    def one(check):
        name, command, folder = check
        known = log(name).with_suffix(".json")
        if known.exists() and "--again" not in sys.argv:
            return name, json.loads(known.read_text("utf-8"))
        if "--list" in sys.argv:
            return name, {"state": "NOT RUN", "seconds": 0, "says": ""}
        start = time.time()
        done = subprocess.run(["nice", *command], cwd=folder, capture_output=True, text=True)
        text = done.stdout + done.stderr
        answer = {"state": "BLOCKED" if "BLOCKED" in text else "FAIL" if done.returncode else "PASS", "seconds": round(time.time() - start), "says": short(name, text)}
        if sources(also=("tests",), but=(".md",)) != key:
            return name, {**answer, "state": "BLOCKED", "says": "a source changed meanwhile"}
        place.mkdir(parents=True, exist_ok=True)
        log(name).write_text(text, "utf-8")
        if answer["state"] != "BLOCKED":
            keep(known, answer)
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
