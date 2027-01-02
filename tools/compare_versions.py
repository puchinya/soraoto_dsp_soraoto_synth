#!/usr/bin/env python3
"""Runs one small program against several versions of the instruments and shows what each says:
`python3 tools/compare_versions.py probe.rs [revision ...]`, without a revision `HEAD` and the working tree (`.`).

The program is a `main.rs` that uses `soraoto_synth_instruments` and `plucked_string_core`. Versions are built and run at the same time. What
was built of a revision is kept for every checkout of this repository on this computer, so that only the program itself is compiled again.
A run ends after a minute (`PROBE_SECONDS` for more): measure in threads, and in as little time as the answer needs."""
import hashlib
import io
import os
import subprocess
import sys
import tarfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from check_sounds import ROOT, store

# The same bits as a release, built much sooner.
PROFILE = '[profile.quick]\ninherits = "release"\nlto = false\ncodegen-units = 16\n'


def git(*command, **how):
    return subprocess.run(["git", *command], cwd=ROOT, capture_output=True, check=True, **how).stdout


def prepare(version):
    """(what it is called, where its sources are, where its program lives)"""
    shelf = store().parent / "versions"
    if version == ".":
        return "working tree", ROOT, shelf / f"tree-{hashlib.sha256(str(ROOT).encode()).hexdigest()[:12]}"
    commit = git("rev-parse", "--verify", f"{version}^{{commit}}", text=True).strip()
    home = shelf / commit[:12]
    if not (home / "sources/Cargo.toml").exists():
        part = home / f"part-{os.getpid()}"
        part.mkdir(parents=True)
        tarfile.open(fileobj=io.BytesIO(git("archive", commit, "crates", "tools", "Cargo.toml", "Cargo.lock"))).extractall(part, filter="data")
        part.rename(home / "sources")
    return f"{version} ({commit[:12]})", home / "sources", home


def ask(program, version):
    name, sources, home = prepare(version)
    # Each program has its own folder, so that two reviewers do not take each other's away. What both need is built once.
    probe = home / f"probe-{hashlib.sha256(program).hexdigest()[:12]}"
    (probe / "src").mkdir(parents=True, exist_ok=True)
    (probe / "src/main.rs").write_bytes(program)
    (probe / "Cargo.toml").write_text(
        f'[package]\nname = "{probe.name}"\nversion = "0.0.0"\nedition = "2024"\n[dependencies]\n'
        f'soraoto-synth-instruments = {{ path = "{sources}/crates/instruments", features = ["practice"] }}\n'
        f'plucked-string-core = {{ path = "{sources}/crates/plucked-string-core" }}\n[workspace]\n{PROFILE}', "utf-8")
    (probe / "Cargo.lock").write_bytes((sources / "Cargo.lock").read_bytes())
    built = subprocess.run(["nice", "cargo", "build", "--quiet", "--profile", "quick", "--target-dir", str(home / "target")], cwd=probe, capture_output=True, text=True)
    if built.returncode:
        return name, 1, "BLOCKED: it does not compile\n" + built.stderr[-4000:]
    try:
        done = subprocess.run(["nice", str(home / "target/quick" / probe.name)], capture_output=True, text=True, timeout=float(os.environ.get("PROBE_SECONDS", 60)))
    except subprocess.TimeoutExpired as late:
        return name, 1, f"{(late.stdout or b'').decode()}BLOCKED: not done in time"
    return name, done.returncode, done.stdout + done.stderr[-4000:]


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    program, versions = Path(sys.argv[1]).read_bytes(), sys.argv[2:] or ["HEAD", "."]
    with ThreadPoolExecutor(len(versions)) as pool:
        answers = list(pool.map(lambda v: ask(program, v), versions))
    for name, code, text in answers:
        print(f"== {name}{f', exit {code}' if code else ''}\n{text.rstrip()}")
    if len(answers) > 1:
        print("== all the same" if len({a[1:] for a in answers}) == 1 else "== they differ")
    sys.exit(any(code for _, code, _ in answers))


if __name__ == "__main__":
    main()
