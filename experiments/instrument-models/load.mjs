// Load as WebAssembly: `cargo build --release --lib --target wasm32-unknown-unknown && node load.mjs`
// Each row is an instrument as the plugin plays it, with a chord of six keys. None may cost more than the six strings of `acoustic_guitar`,
// measured here in the same way. On a busy machine all numbers grow together: compare them within one run.
import { readFileSync } from "node:fs";
import { names } from "./names.mjs";
const wasm = new WebAssembly.Module(readFileSync("target/wasm32-unknown-unknown/release/instrument_models.wasm"));
const block = 128 / 48000 * 1000;
const rows = [["acoustic_guitar", 12], ...names.map((n, i) => [n, 100 + i])].map(([name, i]) => { const { exports } = new WebAssembly.Instance(wasm, {}); exports.setup(i); exports.run(100); return { name, exports, best: Infinity }; });
// Turn by turn, so that other work on the machine hits all alike; the quickest turn counts. Short turns, or none of them is free of other work.
for (let k = 0; k < 60; k++) for (const v of rows) { const from = performance.now(); v.exports.run(5); v.best = Math.min(v.best, (performance.now() - from) / 5); }
const most = rows[0].best;
let heavy = 0;
for (const { name, best } of rows) { if (best > most) heavy++; console.log(`${best > most ? "FAIL" : "PASS"} ${name}\t${(100 * best / block).toFixed(2)}%\t${(best / most).toFixed(2)}`); }
process.exit(heavy ? 1 : 0);
