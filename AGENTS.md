# Repository Agent Workflow

This is the shared repository entry point for AI agents, including Codex and Claude Code. `CLAUDE.md` is only the Claude Code router and must defer to this file for shared rules.

Use `rtk` before shell commands. Use `rtk gh` for GitHub operations and `rtk git` for local Git operations.

## Scope and authority

`soraoto_dsp_soraoto_synth` builds Soraoto Synth, the bundled instrument plugin (`.soraotoplug`) of [soraotoDSL](https://github.com/puchinya/soraoto_dsl). `soraoto_dsl` uses only the released file, never the sources here.

- Start documentation lookup at [`docs/README.md`](docs/README.md).
- [`docs/specs/`](docs/specs/) owns the product contract (WHAT), [`docs/design/`](docs/design/) the implementation decisions (HOW). Neither can redefine the soraotoDSL language or the Plugin ABI, which `soraoto_dsl` owns (`docs/specs/soraotoDSL/`).
- [`metadata/descriptor.json`](metadata/descriptor.json) owns parameters, enum values and articulations; [`metadata/presets.json`](metadata/presets.json) owns presets. Do not copy their contents into documents.
- The instruments themselves (guitars, basses, ukulele, mandolin, banjo) are the crates `crates/*-core`. They know nothing of the plugin; `crates/fretted` and `crates/acoustic-guitar` play them as engine models. Strings, winds, organ, percussion and singers, together with their players, are in `crates/instruments`; `experiments/instrument-models` holds their checks and the listening page. They came from `soraoto_dsp_guitar_phys`, which is no longer developed: never look there for the current state.
- `src/generated_*.rs` of `crates/acoustic-guitar-core` is written by `python3 tools/generate_acoustic_guitar.py`. Do not edit it by hand. Nor edit `crates/instruments/winds.txt` and `src/generated_even.rs`: `cargo run --release --bin make_tables` in `experiments/instrument-models` writes them, and has to run again after a change to the calculation of winds, bowed or plucked strings.

## Documents and versions

- Keep only the latest specification and design. Edit them in place; do not add `-v2`, amendment, or review files.
- Put no version number in the filename of a specification, design, source, test, or data file.
- The plugin's version is the workspace `version` in `Cargo.toml` only.
- Before 1.0 the owner does not ask for compatibility: write no compatibility code, legacy shims, or migration steps.
- Write Markdown documents in Japanese. Files for AI agents (`AGENTS.md`, `CLAUDE.md`) and the guide inside the plugin (`metadata/archive/docs/guide.md`) are in English.

## Wording and terms

- Use established DAW terms (Logic Pro official user guide first) in UI strings, messages, and guides.
- In every document, UI string, Issue, pull request and message to the owner, use the established term of music or of DTM/DAW (GM categories included) before a description of your own or a literal translation: クロマチックパーカッション, not 打たれる棒; 持続音 and 減衰音, not 続く音 and 減衰する音; サワリ, not 駒のびりつき. Terms of acoustics come next. Only where no term exists, describe it in plain words.
- Write コンピューター (never PC), デバイス, スマートフォン (never スマホ), and product terms (接続 / 切断 / 使用する, etc.).
- Never promise the exact sound of a real product, and use no brand names for models or presets.

## Engineering rules

- **Physics first:** a physical model reproduces the real instrument and the player as correctly as it can. One string, tube or reed stays one in the model, also between two notes; what the player changes (breath, lips, bow, fingers) changes over time as a player moves it. A fault is fixed at its cause in the model, never hidden with crossfades, overlapped voices, gates, level corrections or exceptions for single notes. A simplification is allowed only where the correct model is too heavy or unknown, and only when it is written in the design with what it leaves out, why, and how far the sound may be off. If a check passes only because of such a means, it counts as FAIL.
- **Plugin ABI:** the module is `no_std`, position-independent, with `simd128` and shared memory. Nothing is allocated while playing.
- **SIMD is a rule:** write DSP loops with explicit SIMD wherever possible.
- **Same bits:** every function gives the same bits on wasm32 and natively, and the same notes give the same bits after a reset.
- **Small stack:** the engine has a stack of 64 KB. Build large states in place in zeroed memory (`Heap::take`, `init`).
- **Load:** a new instrument is not heavier than `acoustic_guitar`, measured the same way.
- **Loudness:** every preset and every engine model with its default values is at the level of [the product specification §5](docs/specs/soraoto-synth-spec.md#5-音量の基準): -24 LUFS ±0.5. Presets are set with `master_gain`, engine models with `LEVELS` in `crates/soraoto-synth/src/lib.rs`.
- **Sound checks before listening:** before you ask the owner to listen to a new or changed sound, run every check that [the design of the sound checks](docs/design/sound-checks-design.md) asks for: those for all sounds (among them `tools/noise-audit` on the rendered files) and those of the model that changed. For each failure or warning that is left, fix it or write down why it is not a fault, and name it when you ask. `python3 tools/check_sounds.py` runs what a program can decide for the prototypes. **Everything that can be decided deterministically is decided by a program with a fixed limit, never by a person or an agent:** pitch is right within 10 cents unless the specification of the instrument gives another value with its reason, and an octave or a twelfth off always fails. What is over a limit but no fault needs an entry with its own limit and reason in the exception table. Never loosen a limit to pass. A new tool that checks sound gets its row in that design.
- **Fast checks first:** before a round of tuning that will run the same check again and again, measure where that check spends its time and make it fast first: keep what was already computed, use all cores, check only the sounds that changed, and run the whole set once at the end. Checks that take long are written in Rust and built optimized. Never buy speed with looser limits or fewer notes, and show that the faster check gives the same verdicts.
- **Approval by ear:** a new or changed sound is done only when the owner has listened and approved it. Tests do not replace this.
- After a change to `crates/*-core`, render the demos of every instrument (`cargo run --release -p instrument-demos`) before and after, and report which files changed.
- Recordings and other audio are never part of this repository or the plugin.

## Work and verification

- Work follows an Issue and a pull request. Commit, push, merge, tag and publish only when the owner asked for it.
- After any branch switch, run `rtk cargo clean` before building, here and in `experiments/string-method`.
- Run what the change touches (`python3 tools/evidence.py` runs all of it and repeats nothing that is unchanged): `cargo test --workspace` or `python3 tools/unit_tests.py`, which is the same but sooner, `python3 tools/build_plugin.py`, `node tests/plugin/sounds.test.ts` (also with `--isolated`), `node tests/plugin/screen.test.ts`, `node crates/grand-piano/recordings/recordings.test.ts`. Set `SORAOTO_DSL_DIR` to a built checkout of `soraoto_dsl`.
- `tests/plugin/sounds.json` records every preset. A hash may change only for a sound that was meant to change.
- After a pull request is opened, an independent reviewer that did not write the change reviews it and leaves its findings as a comment on the pull request. Fix every finding that is a fault, then let the same reviewer look again, until none is left. A fault outside the recommended range of an instrument (a key outside it, or a note bent to a pitch outside it) does not hold up the pull request: carry it over to an Issue. Give the reviewer the list of results and where the whole output is (`python3 tools/evidence.py`), and the table of what is judged (`docs/design/full-physical-models-evaluation.md`). The reviewer reads those, the code and the tests, does not run the same tests again, and runs only what nobody has run yet, to settle a doubt: with `python3 tools/compare_versions.py`, in parallel and in about a minute. What a review measures and can break again becomes a test and a row of that table. Merge only when the owner asks for it.
- Report each check as PASS, FAIL, NOT RUN, or BLOCKED with the command and result.
