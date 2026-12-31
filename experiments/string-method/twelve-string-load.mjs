// node twelve-string-load.mjs <string_method.wasm>: part of one core for 48 kHz in blocks of 128. The best of short runs, against a busy Mac.
// The electric bass (split coil) is taken in turn, for comparison.
import fs from "node:fs";
const m = new WebAssembly.Module(fs.readFileSync(process.argv[2]));
const jobs = [];
for (const [model, name] of ["Dreadnought", "Jumbo", "Auditorium"].entries())
  for (const [way, how] of ["strummed", "vibrato", "slapped"].entries()) {
    const { exports: x } = new WebAssembly.Instance(m, {});
    x.twelve_string_setup(model);
    jobs.push({ name: `${name} ${how}`, run: () => x.twelve_string_run(188, way), best: 1e9 });
  }
const { exports: b } = new WebAssembly.Instance(m, {});
b.bass_setup(0, 0);
jobs.push({ name: "electric bass", run: () => b.bass_run(188, 0), best: 1e9 });
for (const j of jobs) { j.run(); j.run(); }
for (let i = 0; i < 25; i++) for (const j of jobs) { const t = performance.now(); j.run(); j.best = Math.min(j.best, performance.now() - t); }
for (const j of jobs) console.log(`${j.name}: ${(j.best / (188 * 128 / 48) * 100).toFixed(2)}%`);
