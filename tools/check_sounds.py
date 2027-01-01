#!/usr/bin/env python3
"""Every check of the prototype sounds that a program can decide, in one command: `python3 tools/check_sounds.py [name ...]`.

The limits stand in the tools that measure: `tools/pitch-check/src/lib.rs` (pitch), `examples/check.rs` (the whole range of an instrument),
`tools/analyze_samples.py` (noise). Nobody judges a number here. What is over a limit and still no fault stands with its reason and its own
limit in `experiments/instrument-models/exceptions.json`; everything else over a limit fails. An exception that is not needed any more
fails too. Ends with 1 if anything failed or could not run. What it cannot decide is how a sound pleases: that is for the owner's ears."""
import json
import os
import re
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LAB = ROOT / "experiments/instrument-models"
FILES = ROOT / "samples_out/physical"
MADE = LAB / "target/quick"
WASM = LAB / "target/wasm32-unknown-unknown/release/instrument_models.wasm"
# Here a smaller number is the worse one.
LOW_IS_BAD = {"PHASE"}


def run(command, cwd=LAB, **env):
    done = subprocess.run([str(c) for c in command], cwd=cwd, env={**os.environ, **env}, capture_output=True, text=True)
    return done.returncode, done.stdout + done.stderr


def must(command, cwd=LAB, **env):
    code, text = run(command, cwd, **env)
    if code:
        sys.exit(f"BLOCKED: {' '.join(str(c) for c in command)}\n{text[-4000:]}")
    return text


def sounds():
    text = (LAB / "examples/audition.rs").read_text("utf-8")
    return re.findall(r'\("([a-z_]+)", "', text[text.index("pub const ALL") :].split("];")[0])


def noise(name):
    """[(what, its numbers, the line that says why)]"""
    _, text = run([sys.executable, ROOT / "tools/analyze_samples.py", FILES / f"{name}_new.wav"])
    first, *rest = text.strip().split("\n")
    if "| OK" in first:
        return []
    if "WARN: " not in first:
        return [("NOT RUN", [], text[-500:])]
    why = {m[1]: line.strip() for line in rest if (m := re.match(r"\s+=> ([A-Z0-9_]+)", line))}
    return [(what, [abs(float(v)) if what == "DC" else float(v) for v in re.findall(r"(?:^|=)([-+]?[0-9.]+)", much)], why.get(what, "the whole file")) for what, much in re.findall(r"([A-Z0-9_]+)\(([^)]*)\)", first.split("WARN: ")[1])]


def main():
    want = sys.argv[1:] or sounds()
    cores = max(2, (os.cpu_count() or 4) - 2)
    must(["cargo", "build", "--profile", "quick", "--bins", "--example", "audition", "--example", "check"])
    must(["cargo", "build", "--release", "-p", "pitch-check"], ROOT)
    must(["cargo", "build", "--release", "--lib", "--target", "wasm32-unknown-unknown"])
    general = {}
    found = {name: [] for name in want}
    with ThreadPoolExecutor(cores) as pool:
        tools = {
            "the pitch check itself": pool.submit(run, ["cargo", "test", "--release", "-p", "pitch-check"], ROOT),
            "the noise audit itself": pool.submit(run, [sys.executable, ROOT / "tools/test_analyze_samples.py"]),
            "same bits in WebAssembly": pool.submit(run, ["node", "same.mjs", WASM, MADE / "bits"]),
        }
        made = pool.submit(run, [MADE / "examples/audition", *want], NEW="1")
        whole = pool.submit(run, [MADE / "examples/check", *want])
        code, text = made.result()
        general["every file is written, twice with the same bits"] = (code or "DIFFERENT BITS" in text or "not finite 0 |" not in text, "\n".join(l for l in text.split("\n") if "DIFFERENT" in l))
        for name, rows in zip(want, pool.map(noise, want)):
            found[name] += rows
        _, text = run([ROOT / "target/release/pitch-check", *[FILES / f"{n}_new.json" for n in want]])
        name = None
        for line in text.split("\n"):
            if m := re.match(r"(PASS|FAIL|NOT RUN) (\w+)_new:", line):
                name = m[2]
            elif name and line.startswith("     "):
                found[name].append(("pitch in the phrase", [], line.strip()))
        _, text = whole.result()
        name, seen = None, set()
        for line in text.split("\n"):
            if m := re.match(r"(PASS|FAIL) (\w+)$", line):
                name = m[2]
                seen.add(name)
            elif name and line.startswith("     "):
                what, much = line.strip().split(": ", 1)
                found[name].append((what, [], much))
        for name in set(want) - seen:
            found[name].append(("the whole range", [], "NOT RUN"))
        for what, job in tools.items():
            code, text = job.result()
            general[what] = (code, text[-1500:])
    if shutil.which("wasm-objdump"):
        _, text = run(["wasm-objdump", "-d", WASM])
        general["SIMD in the module, and none that differs between processors"] = ("f32x4.mul" not in text or "relaxed" in text, "")
    else:
        general["SIMD in the module"] = (1, "NOT RUN: wasm-objdump (wabt) is missing")

    allowed = [e for e in json.loads((LAB / "exceptions.json").read_text("utf-8")) if e["sound"] in want]
    used, failed = set(), 0
    for name in want:
        bad, fine = [], []
        for what, much, why in found[name]:
            at = next((i for i, e in enumerate(allowed) if e["sound"] == name and e["check"] == what), None)
            e = allowed[at] if at is not None else None
            if e and much and len(much) == len(e["limit"]) and all((v >= l if what in LOW_IS_BAD else v <= l) for v, l in zip(much, e["limit"])):
                used.add(at)
                fine.append(f"{what} {much}: {e['reason']}")
            else:
                bad.append(f"{what} {much or ''}: {why}" + (f" (the exception allows {e['limit']})" if e else ""))
        bad += [f"{e['check']}: the exception is not needed any more" for i, e in enumerate(allowed) if e["sound"] == name and i not in used and not any(f[0] == e["check"] for f in found[name])]
        failed += bool(bad)
        print(f"{'FAIL' if bad else 'PASS'} {name}")
        for line in bad:
            print(f"     {line}")
        for line in fine:
            print(f"     allowed: {line}")
    for what, (code, text) in general.items():
        failed += bool(code)
        print(f"{'FAIL' if code else 'PASS'} {what}" + (f"\n{text}" if code else ""))
    print(f"{failed} failed" if failed else "all passed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
