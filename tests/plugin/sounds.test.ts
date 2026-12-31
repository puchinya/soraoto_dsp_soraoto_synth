// Every preset gives the samples recorded in sounds.json, and all are equally loud. After an intended change of a sound: --update.
// With --isolated the plugin runs in its own memory, which must not change a sample.
import { createHash } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { from, type Note, play, start } from "./engine.ts";

const file = new URL("sounds.json", import.meta.url), memory = process.argv.includes("--isolated") ? "isolated" : "shared";
const { descriptorOf } = await from("engine/host/engine.ts"), { blocks, momentary } = await from("engine/host/loudness.ts");
const host = await start(), presets: string[] = descriptorOf(host.synth).factory_presets.map((p: any) => p.meta.name);
const BASS = new Set(["acid_bass", "acoustic_bass", "contrabass", "finger_bass", "fretless_bass", "picked_bass", "pluck_bass", "reese_bass", "round_bass", "slap_bass", "sub_bass", "synth_bass", "tuba", "upright_bass"]);
const HIGH = new Set(["glockenspiel", "piccolo", "xylophone"]);

const found: Record<string, string> = {}, levels: Record<string, number> = {}, jobs = [...presets];
await Promise.all(Array.from({ length: 4 }, async () => {
  for (let preset; (preset = jobs.shift());) {
    const keys = BASS.has(preset) ? [28, 33, 38, 43] : HIGH.has(preset) ? [79, 84, 91, 96] : [55, 60, 67, 72];
    const out = await play(host, preset, keys.map((k, i): Note => [i * 1.5, 1, k, 0.7, 0xffff, 0, []]), 6, memory), hash = createHash("sha256");
    for (const x of out) hash.update(new Uint8Array(x.buffer));
    found[preset] = hash.digest("hex").slice(0, 16);
    const power = blocks(out);
    levels[preset] = keys.reduce((sum, _, i) => sum + momentary(Math.max(...power.slice(i * 15, i * 15 + 12))), 0) / keys.length;
  }
}));

const check = (name: string, bad: string[]) => { if (bad.length) process.exitCode = 1; console.log(`${bad.length ? "FAIL" : "PASS"} ${name}${bad.length ? `: ${bad.join(", ")}` : ""}`); };
if (process.argv.includes("--update") && memory === "shared") writeFileSync(file, `${JSON.stringify(Object.fromEntries(Object.entries(found).sort()), null, 1)}\n`);
const kept = existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : {};
check(`${presets.length} presets sound as recorded, ${memory}`, [...new Set([...Object.keys(kept), ...presets])].filter((n) => kept[n] !== found[n]));
check("the presets are equally loud, -27 LUFS", Object.entries(levels).filter(([, l]) => Math.abs(l + 27) > 1.5).map(([n, l]) => `${n} ${l.toFixed(1)}`));
