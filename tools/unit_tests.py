#!/usr/bin/env python3
"""`cargo test --workspace`, sooner: `python3 tools/unit_tests.py [--again]`.

Cargo runs one test program after the other. Here several run at once, and one that passed is not run again while it is the same program and the
files of its package are the same: cargo builds another program as soon as anything changes that the tests are made of. Every test of the
workspace is counted, whether it ran now or before. Ends with 1 if one failed."""
import hashlib
import json
import os
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from check_sounds import ROOT, files, keep, store


def main():
    built = subprocess.run(["cargo", "test", "--workspace", "--no-run", "--message-format=json-render-diagnostics"], cwd=ROOT, stdout=subprocess.PIPE, text=True)
    if built.returncode:
        sys.exit("FAIL: it does not compile")
    made = [json.loads(line) for line in built.stdout.split("\n") if line.startswith("{")]
    programs = sorted({(m["executable"], str(Path(m["manifest_path"]).parent)) for m in made if m.get("profile", {}).get("test") and m.get("executable")})
    known = store().parent / "tested"
    at_once = max(2, (os.cpu_count() or 4) // 2)

    def one(program):
        path, home = program
        # The files too, because a test may read them while it runs.
        of = hashlib.sha256(Path(path).read_bytes())
        for name in files(os.path.relpath(home, ROOT), but=(".md",)):
            of.update(f"{name}\0".encode() + (ROOT / name).read_bytes())
        name = f"{Path(home).name} {re.sub('-[0-9a-f]+$', '', Path(path).name)}"
        at = known / f"{of.hexdigest()[:24]}.json"
        if at.exists() and "--again" not in sys.argv:
            return name, json.loads(at.read_text("utf-8")), True
        start = time.time()
        done = subprocess.run([path], cwd=home, env={"RUST_TEST_THREADS": str(at_once), **os.environ}, capture_output=True, text=True)
        counts = re.findall(r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored", done.stdout, re.M)
        answer = {"code": done.returncode if counts else done.returncode or 1, "counts": [sum(int(c[i]) for c in counts) for i in range(3)], "seconds": round(time.time() - start, 1)}
        if answer["code"]:
            return name, {**answer, "text": done.stdout + done.stderr}, False
        keep(at, answer)
        return name, answer, False

    with ThreadPoolExecutor(at_once) as pool:
        docs = pool.submit(subprocess.run, ["cargo", "test", "--workspace", "--doc"], cwd=ROOT, capture_output=True, text=True)
        answers = list(pool.map(one, programs))
        docs = docs.result()
    for name, answer, before in answers:
        print(f"{'FAIL' if answer['code'] else 'PASS'} {name}: {answer['counts'][0]} passed, {answer['counts'][1]} failed, {answer['seconds']} s{', known from before' if before else ''}")
    print(f"{'FAIL' if docs.returncode else 'PASS'} examples in the documentation")
    for name, answer, _ in answers:
        if answer["code"]:
            print(f"\n== {name}\n{answer['text']}")
    if docs.returncode:
        print(docs.stdout + docs.stderr)
    passed, failed, ignored = (sum(a["counts"][i] for _, a, _ in answers) for i in range(3))
    for p, f, i in re.findall(r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored", docs.stdout, re.M):
        passed, failed, ignored = passed + int(p), failed + int(f), ignored + int(i)
    print(f"{passed} passed, {failed} failed, {ignored} ignored; {sum(not b for *_, b in answers)} programs ran now, {sum(b for *_, b in answers)} known from before")
    sys.exit(1 if docs.returncode or any(a["code"] for _, a, _ in answers) else 0)


if __name__ == "__main__":
    main()
