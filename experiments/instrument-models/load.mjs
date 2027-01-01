// Load as WebAssembly: `cargo build --release --lib --target wasm32-unknown-unknown && node load.mjs`
// Each row is one voice, and a chord of six keys as the preset plays it. No chord may cost more than the six strings of `acoustic_guitar`,
// measured here in the same way. On a busy machine all numbers grow together: compare them within one run.
import { readFileSync } from "node:fs";
const rows = [["acoustic_guitar（6弦）", 12, 1], ["violin（4弦。1つの楽器）", 0, 1], ["strings_wide、tremolo_strings", 1, 6], ["clarinet", 2, 6], ["concert_flute", 3, 6], ["trumpet", 4, 6], ["trombone", 13, 6], ["brass_pop（鍵1つに2本）", [4, 13], 6],
  ["church_organ（鍵1つに4本）", 5, 24], ["accordion", 6, 6], ["vibraphone", 7, 6], ["harp_glass（6音を実測）", 9, 1], ["sitar", 10, 6], ["choir_aah（鍵1つに4人）", 11, 6]];
const wasm = new WebAssembly.Module(readFileSync("target/wasm32-unknown-unknown/release/instrument_models.wasm"));
const block = 128 / 48000 * 1000;
const voices = new Map([...new Set(rows.flatMap((r) => r[1]))].map((i) => { const { exports } = new WebAssembly.Instance(wasm, {}); exports.setup(i); exports.run(400); return [i, { exports, best: Infinity }]; }));
// Turn by turn, so that other work on the machine hits all alike; the quickest turn counts.
for (let k = 0; k < 15; k++) for (const v of voices.values()) { const from = performance.now(); v.exports.run(188); v.best = Math.min(v.best, (performance.now() - from) / 188); }
let most = 0, heavy = 0;
for (const [name, which, count] of rows) {
  const one = [which].flat().reduce((sum, i) => sum + 100 * voices.get(i).best / block, 0), chord = one * count;
  most ||= chord;
  if (chord > most) heavy++;
  console.log(`${chord > most ? "FAIL" : "PASS"} ${name}\t${one.toFixed(2)}%\t${chord.toFixed(2)}%`);
}
process.exit(heavy ? 1 : 0);
