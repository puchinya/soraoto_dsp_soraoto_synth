// Load as WebAssembly: `cargo build --release --lib --target wasm32-unknown-unknown && node load.mjs`
// Each row is an instrument as the plugin plays it, with a chord of six keys. None may cost more than the six strings of `acoustic_guitar`,
// measured here in the same way: still against still, and, while bend, pressure, volume and settings move, against the guitar that moves too. On a busy machine all numbers grow together: compare them within one run.
import { readFileSync } from "node:fs";
import { names } from "./names.mjs";
const wasm = new WebAssembly.Module(readFileSync("target/wasm32-unknown-unknown/release/instrument_models.wasm"));
const all = JSON.parse(readFileSync("../../metadata/descriptor.json")).parameters, first = all.findIndex((p) => p.path === "guitar_model");
const usual = all.slice(first, first + 37).map((p) => Math.max(p.enum_values?.indexOf(p.default) ?? -1, Number(p.default) || 0));
const block = 128 / 48000 * 1000;
const rows = [["acoustic_guitar", 12], ["acoustic_guitar moving", 99], ...names.map((n, i) => [n, 100 + i]), ...names.map((n, i) => [`${n} moving`, 200 + i])].map(([name, i]) => { const { exports } = new WebAssembly.Instance(wasm, {}); usual.forEach((v, k) => exports.give(k, v)); exports.setup(i); exports.run(100); return { name, exports, best: Infinity }; });
// Turn by turn, so that other work on the machine hits all alike; the quickest turn counts. Short turns, or none of them is free of other work.
for (let k = 0; k < 60; k++) for (const v of rows) { const from = performance.now(); v.exports.run(5); v.best = Math.min(v.best, (performance.now() - from) / 5); }
let heavy = 0;
for (const { name, best } of rows) { const most = rows[name.endsWith(" moving") ? 1 : 0].best; if (best > most) heavy++; console.log(`${best > most ? "FAIL" : "PASS"} ${name}\t${(100 * best / block).toFixed(2)}%\t${(best / most).toFixed(2)}`); }
process.exit(heavy ? 1 : 0);
