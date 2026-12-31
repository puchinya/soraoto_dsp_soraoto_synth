// Every preset gives the samples recorded in sounds.json, and the presets and the engine models are as loud as the specification asks. After an intended change of a sound: --update.
// With --isolated the plugin runs in its own memory, which must not change a sample.
import { createHash } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { from, type Note, play, start } from "./engine.ts";

const file = new URL("sounds.json", import.meta.url), memory = process.argv.includes("--isolated") ? "isolated" : "shared";
const { descriptorOf } = await from("engine/host/engine.ts"), { blocks, momentary } = await from("engine/host/loudness.ts");
const host = await start(), presets: string[] = descriptorOf(host.synth).factory_presets.map((p: any) => p.meta.name);
const BASS = new Set(["acid_bass", "acoustic_bass", "contrabass", "electric_bass", "finger_bass", "fretless_bass", "picked_bass", "pluck_bass", "reese_bass", "round_bass", "slap_bass", "sub_bass", "synth_bass", "tuba", "upright_bass"]);
const HIGH = new Set(["glockenspiel", "piccolo", "xylophone"]);

const models: string[] = descriptorOf(host.synth).parameters.find((p: any) => p.path === "engine_model").enum_values;
const TARGET = -24, TOLERANCE = 0.5, PEAK = -6; // docs/specs/soraoto-synth-spec.md §5
type Level = { lufs: number; peak: number };
const found: Record<string, string> = {}, levels: Record<string, Level> = {}, modelLevels: Record<string, Level> = {};
const jobs = [...presets.map((name) => ({ name, model: false })), ...models.map((name) => ({ name, model: true }))];
await Promise.all(Array.from({ length: 4 }, async () => {
  for (let job; (job = jobs.shift());) {
    const { name, model } = job, keys = BASS.has(name) ? [28, 33, 38, 43] : HIGH.has(name) ? [79, 84, 91, 96] : [55, 60, 67, 72];
    const out = await play(host, model ? undefined : name, keys.map((k, i): Note => [i * 1.5, 1, k, 0.7, 0xffff, 0, []]), 6, memory, model ? { engine_model: name } : {}), hash = createHash("sha256");
    for (const x of out) hash.update(new Uint8Array(x.buffer));
    if (!model) found[name] = hash.digest("hex").slice(0, 16);
    const power = blocks(out);
    (model ? modelLevels : levels)[name] = {
      lufs: keys.reduce((sum, _, i) => sum + momentary(Math.max(...power.slice(i * 15, i * 15 + 12))), 0) / keys.length,
      peak: 20 * Math.log10(out.reduce((most, x) => x.reduce((m, v) => Math.max(m, Math.abs(v)), most), 0)),
    };
  }
}));

const check = (name: string, bad: string[]) => { if (bad.length) process.exitCode = 1; console.log(`${bad.length ? "FAIL" : "PASS"} ${name}${bad.length ? `: ${bad.join(", ")}` : ""}`); };
if (process.argv.includes("--update") && memory === "shared") writeFileSync(file, `${JSON.stringify(Object.fromEntries(Object.entries(found).sort()), null, 1)}\n`);
const kept = existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : {};
check(`${presets.length} presets sound as recorded, ${memory}`, [...new Set([...Object.keys(kept), ...presets])].filter((n) => kept[n] !== found[n]));
for (const [what, list, count] of [["presets", levels, presets.length], ["engine models with their default values", modelLevels, models.length]] as const) {
  check(`${count} ${what} are at ${TARGET} LUFS`, Object.entries(list).filter(([, l]) => !(Math.abs(l.lufs - TARGET) <= TOLERANCE)).map(([n, l]) => `${n} ${l.lufs.toFixed(1)}`));
  check(`${count} ${what} peak at ${PEAK} dBFS or below`, Object.entries(list).filter(([, l]) => !(l.peak <= PEAK)).map(([n, l]) => `${n} ${l.peak.toFixed(1)}`));
}
