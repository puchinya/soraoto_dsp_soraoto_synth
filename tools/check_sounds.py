#!/usr/bin/env python3
"""Every check of the prototype sounds that a program can decide, in one command: `python3 tools/check_sounds.py [name ...]`.

The limits stand in the tools that measure: `tools/pitch-check/src/lib.rs` (pitch), `examples/check.rs` (the whole range of an instrument),
`tools/noise-audit/src/lib.rs` (noise). Nobody judges a number here. What is over a limit and still no fault stands with its reason and its own
limit in `experiments/instrument-models/exceptions.json`; everything else over a limit fails. An exception that is not needed any more
fails too. Ends with 1 if anything failed or could not run. What it cannot decide is how a sound pleases: that is for the owner's ears.

What was found is kept for every checkout of this repository on this computer. A sound is checked again when a source changes that it is made
of: a change of the winds leaves the strings as they were found. `--again` checks it all the same."""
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


def files(*folders, but=(".md", "/src/tests.rs", ".test.ts")):
    listed = subprocess.run(["git", "ls-files", "-co", "--exclude-standard", *folders, "Cargo.toml", "Cargo.lock"], cwd=ROOT, capture_output=True, text=True, check=True).stdout.split("\n")
    return sorted(n for n in set(listed) if n and not n.endswith(but) and (ROOT / n).is_file())


def total(names):
    """The sum of these sources and the compiler."""
    global compilers
    compilers = compilers or b"".join(subprocess.run(c, cwd=ROOT, capture_output=True, check=True).stdout for c in (["rustc", "-vV"], ["node", "--version"]))
    of = hashlib.sha256(compilers)
    for name in names:
        of.update(f"{name}\0".encode() + hashlib.sha256((ROOT / name).read_bytes()).digest())
    return of.hexdigest()


compilers = b""


def sources():
    """The sum of all that the checks are made of. Texts and unit tests are not."""
    return total(files("crates", "tools", "metadata", "experiments/instrument-models"))


MODELS = "crates/instruments/"
# The model that each sound is played on.
PLAYED = {
    "violin": "violin viola cello contrabass strings_wide tremolo_strings",
    "wind": "clarinet oboe bassoon alto_sax tenor_sax sax_warm concert_flute flute_air piccolo recorder shakuhachi pan_flute trumpet trombone french_horn tuba brass_pop church_organ",
    "free": "accordion harmonica",
    "plucked": "harp_glass harpsichord koto shamisen sitar clavinet pizzicato_strings",
    "bars": "ep_keys ep_bell celesta kalimba music_box marimba xylophone vibraphone glockenspiel",
    "voice": "vocal_ah choir_aah choir_ooh",
}


def made_of():
    """{model: the files of `crates/instruments` that it uses, and those they use}, read from the files themselves: a module
    reaches another one only by `crate::`, `super::`, `use` and `mod`, or takes in the file by its name."""
    own = [n for n in files(MODELS) if n.startswith(MODELS)]
    called = [n for n in own if Path(n).name not in ("lib.rs", "build.rs", "Cargo.toml")]
    uses = {}
    for n in own:
        text = re.sub(r"^\s*//.*$|\s//\s.*$", "", (ROOT / n).read_text("utf-8"), flags=re.M) if n.endswith(".rs") else ""
        ways = " ".join(re.findall(r"\buse\s[^;]*;|\b(?:crate|super|self)::\w+|\bmod\s+\w+\s*;", text))
        taken = {Path(t).name for t in re.findall(r"\"([^\"\n]*\.(?:rs|txt))\"", text)}
        uses[n] = {m for m in called if m != n and (Path(m).name in taken or re.search(rf"\b{re.escape(Path(m).stem)}\b", ways))}
        # What the build script wrote.
        if "OUT_DIR" in text and not n.endswith("build.rs"):
            uses[n].add(MODELS + "build.rs")
    found = {}
    for model in PLAYED:
        # The winds of the checks practise: `practise.rs` stands between.
        todo = {f"{MODELS}src/{m}.rs" for m in ([model, "practise"] if model == "wind" else [model])}
        found[model] = set()
        while todo:
            n = todo.pop()
            found[model].add(n)
            todo |= uses[n] - found[model]
    return found


def keys(names):
    """{sound: the sum of what it is made of}"""
    model = {n: m for m, all_ in PLAYED.items() for n in all_.split()}
    made = made_of()
    somewhere = set().union(*made.values())
    # The checks play the models without the player of the product, and the exceptions are only looked at in the report.
    beside = {MODELS + "src/player.rs", "experiments/instrument-models/exceptions.json"}
    shared = files("crates/instruments", "crates/plucked-string-core", "tools/pitch-check", "tools/noise-audit", "tools/check_sounds.py", "experiments/instrument-models")
    sums = {m: total(n for n in shared if n not in beside and (n in made[m] or n not in somewhere)) for m in made}
    # A sound that is not in the list depends on everything.
    return {n: sums[model[n]] if n in model else sources() for n in names}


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
    whole, key = sources(), keys(asked)
    at = lambda name: store() / name / f"{key[name][:16]}.json"
    tools = store() / "tools" / f"{whole[:16]}.json"
    read = lambda path: json.loads(path.read_text("utf-8")) if path.exists() and not again else {}
    known = {n: k for n in asked if (k := read(at(n)))}
    general, together = read(tools), []
    # The tools and the bits of the module are checked with one sound if nothing else is asked.
    want = [n for n in asked if n not in known] or ([] if general else asked[:1])
    found = {n: known[n]["found"] for n in known}
    if want:
        fresh, more, together = check(want)
        # Sources that changed meanwhile would make this the answer to another question.
        if sources() != whole:
            sys.exit("BLOCKED: a source changed while the checks ran. Run them again.")
        general = more
        found.update(fresh)
        if not any(code for code, _ in more.values()):
            keep(tools, general)
            for name in want:
                if not any("NOT RUN" in str(f) for f in fresh[name]) or name in together:
                    keep(at(name), {"found": fresh[name], "together": name in together})
    together = sorted({*together, *(n for n in known if n not in want and known[n]["together"])})
    print(f"{len(want)} checked now, {len(asked) - len(want)} known from before, whose sources are the same")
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
