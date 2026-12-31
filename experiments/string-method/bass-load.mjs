// node bass-load.mjs <string_method.wasm>: part of one core for 48 kHz in blocks of 128. The best of short runs, against a busy Mac.
// The electric guitar (humbucker, one pickup) is taken in turn, for comparison.
import fs from "node:fs";
const m = new WebAssembly.Module(fs.readFileSync(process.argv[2]));
const jobs = [];
for (const [model, fretless, name] of [[0, 0, "SplitCoil"], [1, 0, "TwinSingle"], [1, 1, "TwinSingle fretless"], [2, 0, "Active"]])
  for (const [way, how] of ["plucked", "vibrato", "slapped"].entries()) {
    const { exports: x } = new WebAssembly.Instance(m, {});
    x.bass_setup(model, fretless);
    jobs.push({ name: `${name} ${how}`, run: () => x.bass_run(188, way), best: 1e9 });
  }
const { exports: g } = new WebAssembly.Instance(m, {});
g.electric_setup(2, 1);
jobs.push({ name: "electric guitar", run: () => g.electric_run(188, 0), best: 1e9 });
for (const j of jobs) { j.run(); j.run(); }
for (let i = 0; i < 25; i++) for (const j of jobs) { const t = performance.now(); j.run(); j.best = Math.min(j.best, performance.now() - t); }
for (const j of jobs) console.log(`${j.name}: ${(j.best / (188 * 128 / 48) * 100).toFixed(2)}%`);
