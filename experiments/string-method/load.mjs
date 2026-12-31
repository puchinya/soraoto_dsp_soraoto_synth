// Load of the prototypes in wasm: node load.mjs <wasm>. Short runs, taken in turn; the minimum is the least disturbed one.
import fs from "node:fs";
const m = new WebAssembly.Module(fs.readFileSync(process.argv[2]));
const frames = 24064;
const jobs = [];
for (const [strings, frets, hard, hz] of [[4, 0, 0, 8000], [4, 20, 0, 8000], [4, 20, 1, 8000], [4, 20, 1, 5000], [6, 20, 1, 8000]])
  for (const method of [0, 1, 2]) {
    const e = new WebAssembly.Instance(m, {}).exports;
    e.setup(strings, frets, hz);
    jobs.push({ e, method, hard, best: 1e9, name: `${["A", "B", "product"][method]} strings ${strings} frets ${frets} ${hard ? "hard" : "soft"}${method == 1 ? ` modes<${hz}Hz` : ""}` });
  }
for (let k = 0; k < 25; k++) for (const j of jobs) {
  const t = performance.now(); j.e.run(j.method, frames, j.hard); j.best = Math.min(j.best, performance.now() - t);
}
for (const j of jobs) console.log(`${j.name}: ${(j.best / (frames / 48)  * 100).toFixed(2)}%${Number.isFinite(j.e.sink()) ? "" : " NOT FINITE"}`);
