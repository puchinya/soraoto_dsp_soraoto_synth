// Plays the built plugin in the engine of soraotoDSL. SORAOTO_DSL_DIR is a checkout of it in which `node engine/build.ts` was run;
// without it the folder next to this repository.
import { existsSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

export const root = resolve(import.meta.dirname, "../.."), dsl = resolve(process.env.SORAOTO_DSL_DIR ?? resolve(root, "../soraoto_dsl"));
/** A source of soraotoDSL. */
export const from = (path: string): Promise<any> => import(pathToFileURL(resolve(dsl, path)).href);

const module = (file: string) => {
  if (!existsSync(file)) throw new Error(`${file} is missing: run python3 tools/build_plugin.py here and node engine/build.ts in ${dsl}`);
  return new WebAssembly.Module(readFileSync(file));
};

export async function start(sampleRate = 48000): Promise<{ engine: any; synth: WebAssembly.Module; rate: number }> {
  const { createEngine } = await from("engine/host/engine.ts"), [engine, relay] = ["engine-wasm", "relay"].map((n) => module(resolve(dsl, `build/engine/${n}.wasm`)));
  return { engine: await createEngine({ engine, relay, sampleRate, workers: 1 }), synth: module(resolve(root, "dist/plugin.wasm")), rate: sampleRate };
}

export type Note = [beat: number, length: number, pitch: number, velocity: number, channel: number, articulation: number, expressions: unknown[]];

/** Plays notes with one preset, or with the default values and `params`, a beat a second. Returns both channels. */
export async function play({ engine, synth, rate }: Awaited<ReturnType<typeof start>>, preset: string | undefined, notes: Note[], seconds: number, memory: "shared" | "isolated" = "shared", params: Record<string, unknown> = {}) {
  const song = await engine.load({
    tempo: [[0, null, 60, 60, 0]], length: seconds, master: 1, plugins: [{}], channels: [{ id: "a", source: 0, inserts: [] }, { id: "master" }],
    edges: [{ id: "e", from: 0, to: 1 }], tracks: [{ id: "a", instrument: 0, notes }],
  }, [{ module: synth, preset, memory, params }]);
  const out = [0, 1].map(() => new Float32Array(Math.ceil(seconds * rate / 128) * 128));
  let at = 0;
  await song.render({ onBlock: (...block: Float32Array[]) => { block.forEach((x, c) => out[c].set(x, at)); at += 128; } });
  const { faults } = song.status();
  await song.dispose();
  if (faults) throw new Error(`${preset}: ${faults} faults`);
  return out;
}
