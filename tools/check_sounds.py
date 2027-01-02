#!/usr/bin/env python3
"""Every check of the prototype sounds that a program can decide, in one command: `python3 tools/check_sounds.py [name ...]`.

The limits stand in the tools that measure: `tools/pitch-check/src/lib.rs` (pitch), `examples/check.rs` (the whole range of an instrument),
`tools/noise-audit/src/lib.rs` (noise). Nobody judges a number here. What is over a limit and still no fault stands with its reason and its own
limit in `experiments/instrument-models/exceptions.json`; everything else over a limit fails. An exception that is not needed any more
fails too. Ends with 1 if anything failed or could not run. What it cannot decide is how a sound pleases: that is for the owner's ears.

What was found is kept for exactly these sources, for every checkout of this repository on this computer: a sound that was checked already is
not checked again until a source changes. `--again` checks it all the same."""
import hashlib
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


def sources(also=(), but=(".md", "/src/tests.rs", ".test.ts")):
    """The sum of all that decides what the checks find: the code, the data, the tools, the compiler. Texts and unit tests do not."""
    listed = subprocess.run(["git", "ls-files", "-co", "--exclude-standard", "crates", "tools", "metadata", "experiments/instrument-models", "Cargo.toml", "Cargo.lock", *also], cwd=ROOT, capture_output=True, text=True, check=True).stdout.split("\n")
    total = hashlib.sha256(subprocess.run(["rustc", "-vV"], capture_output=True, check=True).stdout)
    total.update(subprocess.run(["node", "--version"], capture_output=True, check=True).stdout)
    for name in sorted(n for n in set(listed) if n and not n.endswith(but) and (ROOT / n).is_file()):
        total.update(f"{name}\0".encode() + hashlib.sha256((ROOT / name).read_bytes()).digest())
    return total.hexdigest()


def store():
    """Shared by the checkouts of this repository, and not taken away by `cargo clean`."""
    shared = subprocess.run(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip()
    return Path(shared).parent / "samples_out/checked"


def keep(path, what):
    path.parent.mkdir(parents=True, exist_ok=True)
    part = path.with_suffix(f".{os.getpid()}")
    part.write_text(json.dumps(what, ensure_ascii=False), "utf-8")
    part.replace(path)


def noise(name):
    """[(what, its numbers, the line that says why)]"""
    _, text = run([ROOT / "target/release/noise-audit", FILES / f"{name}_new.wav"])
    first, *rest = text.strip().split("\n")
    if "| OK" in first:
        return []
    if "WARN: " not in first:
        return [("NOT RUN", [], text[-500:])]
    why = {m[1]: line.strip() for line in rest if (m := re.match(r"\s+=> ([A-Z0-9_]+)", line))}
    return [(what, [abs(float(v)) if what == "DC" else float(v) for v in re.findall(r"(?:^|=)([-+]?[0-9.]+)", much)], why.get(what, "the whole file")) for what, much in re.findall(r"([A-Z0-9_]+)\(([^)]*)\)", first.split("WARN: ")[1])]


def main():
    again = "--again" in sys.argv
    asked = [a for a in sys.argv[1:] if a != "--again"] or sounds()
    key = sources()
    place = store() / key[:16]
    known = {p.stem: json.loads(p.read_text("utf-8")) for p in place.glob("*.json")} if not again else {}
    general, together = known.get("tools", {}).get("general", {}), []
    want = [n for n in asked if n not in known] or ([] if general else asked[:1])
    found = {n: known[n]["found"] for n in asked if n in known}
    if want:
        fresh, more, together = check(want)
        # Sources that changed meanwhile would make this the answer to another question.
        if sources() != key:
            sys.exit("BLOCKED: a source changed while the checks ran. Run them again.")
        general = {**general, **more}
        found.update(fresh)
        if not any(code for code, _ in more.values()):
            keep(place / "tools.json", {"general": general})
            for name in want:
                if not any("NOT RUN" in str(f) for f in fresh[name]) or name in together:
                    keep(place / f"{name}.json", {"found": fresh[name], "together": name in together})
    together = sorted({*together, *(n for n in asked if known.get(n, {}).get("together"))})
    print(f"Sources {key[:16]}: {len(want)} checked now, {len([n for n in asked if n not in want])} known from before with the same sources")
    report(asked, found, general, together)


def check(want):
    cores = max(2, (os.cpu_count() or 4) - 2)
    must(["cargo", "build", "--profile", "quick", "--bins", "--example", "audition", "--example", "check"])
    must(["cargo", "build", "--release", "-p", "pitch-check", "-p", "noise-audit"], ROOT)
    must(["cargo", "build", "--release", "--lib", "--target", "wasm32-unknown-unknown"])
    general = {}
    found = {name: [] for name in want}
    with ThreadPoolExecutor(cores) as pool:
        tools = {
            "the pitch check itself": pool.submit(run, ["cargo", "test", "--release", "-p", "pitch-check"], ROOT),
            "the noise audit itself": pool.submit(run, ["cargo", "test", "--release", "-p", "noise-audit"], ROOT),
            "same bits in WebAssembly": pool.submit(run, ["node", "same.mjs", WASM, MADE / "bits"]),
        }
        made = pool.submit(run, [MADE / "examples/audition", *want], NEW="1")
        whole = pool.submit(run, [MADE / "examples/check", *want])
        code, text = made.result()
        general["the files are written"] = (code, text[-1500:])
        rows = {m[1]: m for m in re.finditer(r"^(\w+) +native load .*?% (same bits|DIFFERENT BITS) not finite (\d+) \|", text, re.M)}
        for name in want:
            if name not in rows:
                found[name].append(("the file", [], "NOT RUN"))
            elif rows[name][2] != "same bits" or rows[name][3] != "0":
                found[name].append(("the file", [], f"{rows[name][2]}, {rows[name][3]} samples not finite"))
        for name, rows in zip(want, pool.map(noise, want)):
            found[name] += rows
        code, text = run([ROOT / "target/release/pitch-check", *[FILES / f"{n}_new.json" for n in want]])
        name, answers = None, {}
        for line in text.split("\n"):
            if m := re.match(r"(PASS|FAIL|NOT RUN) (\w+)_new:", line):
                name = m[2]
                answers[name] = m[1]
            elif name and line.startswith("     "):
                found[name].append(("pitch in the phrase", [], line.strip()))
        # Where all notes sound together, `check` judges them one by one and says so if it did not; here that is no fault.
        for name in set(want) - set(answers):
            found[name].append(("pitch in the phrase", [], "NOT RUN"))
        # 1 is its answer for a wrong note, and for files in which no note sounds alone.
        alone = [a for a in answers.values() if a != "NOT RUN"]
        general["the pitch check came to its end"] = (code != (1 if "FAIL" in alone or not alone else 0) or len(answers) != len(want), text[-1500:])
        together = sorted(n for n, a in answers.items() if a == "NOT RUN")
        code, text = whole.result()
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
        general["the check of the whole range came to its end"] = (code not in (0, 1) or f" of {len(want)} pass" not in text, text[-1500:])
        for what, job in tools.items():
            code, text = job.result()
            general[what] = (code, text[-1500:])
    if shutil.which("wasm-objdump"):
        _, text = run(["wasm-objdump", "-d", WASM])
        general["SIMD in the module, and none that differs between processors"] = ("f32x4.mul" not in text or "relaxed" in text, "")
    else:
        general["SIMD in the module"] = (1, "NOT RUN: wasm-objdump (wabt) is missing")
    return found, general, together


def report(want, found, general, together):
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
    if together:
        print(f"In these phrases no note sounds alone, so their pitch is judged only in the whole range: {', '.join(together)}")
    print(f"{failed} failed" if failed else "all passed")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
