// node electric-load.mjs <string_method.wasm>: part of one core for 48 kHz in blocks of 128. The best of short runs, against a busy Mac.
import fs from "node:fs";
const { exports: x } = new WebAssembly.Instance(new WebAssembly.Module(fs.readFileSync(process.argv[2])), {});
for (const [model, name] of ["TripleSingle", "TwinSingle", "Humbucker", "Hollow"].entries())
  for (const [pickup, vibrato] of [[1, 0], [0.5, 0], [0.5, 1]]) {
    x.electric_setup(model, pickup);
    x.electric_run(376, vibrato);
    let best = 1e9;
    for (let i = 0; i < 25; i++) { const t = performance.now(); x.electric_run(188, vibrato); best = Math.min(best, performance.now() - t); }
    console.log(`${name} ${pickup === 0.5 ? "two pickups" : "one pickup"}${vibrato ? " vibrato" : ""}: ${(best / (188 * 128 / 48) * 100).toFixed(2)}%`);
  }
