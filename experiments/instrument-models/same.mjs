// Does a voice give the same bits as WebAssembly and on this machine? `node same.mjs <module.wasm> <the program bits>`; ends with 1 if not.
import { readFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
const names = ["バイオリン", "弦の合奏", "クラリネット", "フルート", "トランペット", "オルガン管", "フリーリード", "クロマチックパーカッション", "ハープ1音", "ハープ6音", "シタール", "合唱", "トロンボーン", "ホルンのスラー", "クラリネットのスラー"];
const here = execFileSync(process.argv[3], { encoding: "utf8" }).trim().split("\n").map(Number);
const wasm = new WebAssembly.Module(readFileSync(process.argv[2]));
let wrong = 0;
names.forEach((name, i) => {
  const { exports } = new WebAssembly.Instance(wasm, {});
  exports.setup(i < 12 ? i : i + 1);
  const same = (exports.bits(375) >>> 0) === here[i];
  if (!same) wrong++;
  console.log(`${same ? "PASS" : "FAIL"} ${name}`);
});
process.exit(wrong ? 1 : 0);
