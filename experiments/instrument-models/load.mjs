// Load of one voice as WebAssembly: `cargo build --release --lib --target wasm32-unknown-unknown && node load.mjs`
import { readFileSync } from "node:fs";
const names = ["バイオリン（4弦）", "弦の合奏（4人）", "クラリネット", "フルート", "トランペット", "オルガン管1本", "フリーリード4枚", "打たれる棒", "ハープ1音", "ハープ6音", "シタール1音", "合唱（4人）"];
const wasm = new WebAssembly.Module(readFileSync("target/wasm32-unknown-unknown/release/instrument_models.wasm"));
const block = 128 / 48000 * 1000;
names.forEach((name, i) => {
  const { exports } = new WebAssembly.Instance(wasm, {});
  exports.setup(i); exports.run(400);
  const times = [];
  for (let k = 0; k < 9; k++) { const from = performance.now(); exports.run(375); times.push((performance.now() - from) / 375); }
  times.sort((a, b) => a - b);
  console.log(`${name}\t${(times[4] * 1000).toFixed(1)} µs/block\t${(100 * times[4] / block).toFixed(2)}%`);
});
