#!/usr/bin/env python3
"""Builds dist/soraoto-synth.soraotoplug, and next to it its checksum, the values of the presets and the licenses. Needs only Python and the Rust of rust-toolchain.toml."""
import hashlib
import json
import os
import subprocess
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIST = ROOT / "dist"
NAME = "soraoto-synth"
# A module for shared memory that the engine can put anywhere: the form that soraotoDSL loads.
FLAGS = ["-Ctarget-feature=+simd128,+atomics,+bulk-memory", "-Crelocation-model=pic"] + [
    f"-Clink-arg={a}" for a in ("--shared-memory", "--import-memory", "--max-memory=4294967296", "-shared", "--experimental-pic")]


def build() -> bytes:
    env = {**os.environ, "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(FLAGS)}
    # Only the module: with the library for the examples next to it, Cargo leaves out the optimization over all crates.
    subprocess.run(["cargo", "rustc", "--release", "--target", "wasm32-unknown-unknown", "-Zbuild-std=core", "-p", NAME, "--lib", "--crate-type", "cdylib"], cwd=ROOT, env=env, check=True)
    return (ROOT / "target/wasm32-unknown-unknown/release/soraoto_synth.wasm").read_bytes()


def package(wasm: bytes) -> Path:
    path = DIST / f"{NAME}.soraotoplug"
    # The same input gives the same bytes: no time, no system.
    entry = zipfile.ZipInfo("plugin.wasm", (1980, 1, 1, 0, 0, 0))
    entry.compress_type, entry.create_system = zipfile.ZIP_DEFLATED, 0
    with zipfile.ZipFile(path, "w", compresslevel=9) as z:
        z.writestr(entry, wasm, compresslevel=9)
    return path


def licenses() -> str:
    folder = ROOT / "metadata"
    descriptor = json.loads((folder / "descriptor.json").read_text("utf-8"))
    parts = []
    for item in [{"name": descriptor["name"], **descriptor["license"]}, *descriptor["third_party"]]:
        head = "\n".join(str(item[k]) for k in ("name", "copyright", "license", "url", "note") if item.get(k))
        parts.append(f"{head}\n\n{(folder / item['source']).read_text('utf-8').strip()}\n")
    parts.append("Rust standard library\nCopyright (c) The Rust Project Contributors\nMIT OR Apache-2.0\nhttps://github.com/rust-lang/rust\n")
    return ("\n" + "-" * 80 + "\n\n").join(parts)


def main() -> None:
    DIST.mkdir(exist_ok=True)
    wasm = build()
    (DIST / "plugin.wasm").write_bytes(wasm)
    path = package(wasm)
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    (DIST / f"{path.name}.sha256").write_text(f"{digest}  {path.name}\n")
    # The descriptor in the plugin has only the names of the presets.
    (DIST / f"{NAME}.presets.json").write_bytes((ROOT / "metadata/presets.json").read_bytes())
    (DIST / "THIRD_PARTY_LICENSES.txt").write_text(licenses(), "utf-8")
    print(f"{path.relative_to(ROOT)}: {path.stat().st_size} bytes, module {len(wasm)} bytes, sha256 {digest}")


if __name__ == "__main__":
    main()
