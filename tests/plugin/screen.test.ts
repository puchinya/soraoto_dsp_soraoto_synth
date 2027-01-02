// The screen fits the plugin, no word is missing, no description is too long, and each engine model shows its own settings and nothing that is only for another one.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { dsl, from, root } from "./engine.ts";

const { descriptorOf } = await from("engine/host/engine.ts"), { filesOf } = await from("engine/ui/archive.ts"), { catalogEntry } = await from("engine/compiler/catalog.ts");
const { profileOf } = await from("engine/ui/profile.ts"), { readScreen } = await from("engine/ui/screen.ts");
const module = new WebAssembly.Module(readFileSync(resolve(root, "dist/plugin.wasm"))), files: Map<string, Uint8Array> = await filesOf(module), names = [...files.keys()];
const entry = catalogEntry(descriptorOf(module), "soraoto-synth"), { screen, diagnostics } = readScreen(new TextDecoder().decode(files.get("ui/main.soraotoui")), profileOf(entry, new Set(names.filter((n) => /\.(?:png|webp)$/.test(n)))));
const check = (name: string, wrong: string[]) => { if (wrong.length) process.exitCode = 1; console.log(`${wrong.length ? "FAIL" : "PASS"} ${name}${wrong.length ? `: ${wrong.join(", ")}` : ""}`); };
check(`screen, read by ${dsl}`, diagnostics.map((d: any) => `${d.line}: ${d.message}`));

// soraotoDSL takes no longer ones, because its answers for an agent have no room for them.
const MOST = 220, texts = (p: any): [string, string][] => [[p.path, p.description ?? ""], ...(p.values ?? []).map((v: string, i: number) => [`${p.path}: ${v}`, p.values_about?.[i] ?? ""])];
check("descriptions", [["the plugin", entry.about.description], ...Object.entries<string>(entry.presets_about), ...entry.parameters.filter((p: any) => !p.hidden).flatMap(texts)].filter(([, t]) => !t.trim() || t.length > MOST).map(([n]) => n));

/** What the screen shows on all of its pages while a model is chosen. */
function shownWith(model: string): Set<string> {
  const out = new Set<string>();
  const visit = (p: any): void => {
    if (p.kind === "when") {
      if (p.test.name !== "engine_model" || p.test.compare !== "==") throw new Error("the screen asks for something else");
      (p.test.value === model ? p.then : p.else).forEach(visit);
    } else if (p.kind === "tabs") p.pages.forEach((page: any) => page.children.forEach(visit));
    else { p.targets.forEach((t: string) => out.add(t)); if (p.name === "envelope") for (const k of ["attack", "decay", "sustain", "release"]) out.add(String(p.settings[k])); p.children.forEach(visit); }
  };
  screen.parts.forEach(visit);
  return out;
}

const WAVES = /^(?:osc_|sub_|noise_|unison_|fm_|ring_|pulse_|hard_|sync_|phase_|stereo_spread|timbre_to_position|lfo2_position|voice_timbre_spread)/;
const PLAYERS = "unison_voices|unison_detune|stereo_spread", STRUM = "guitar_strum_|guitar_chord_", FILTER = "filter_(?:mode|cutoff|resonance)$", PEDALS = /^(?:sustain|sostenuto)_pedal$/, SUSTAIN = "sustain_pedal$";
/** The settings that belong to a model alone, and those that it takes from the others. */
const own: Record<string, [string | RegExp, string?]> = {
  wavetable: [WAVES], pluck: ["pluck_"], tine: ["tine_"], bowed: ["bow_", PLAYERS], flute: ["flute_", PLAYERS], reed: ["reed_", PLAYERS], brass: ["brass_", PLAYERS], vocal: ["vocal_", PLAYERS],
  concert_grand: ["piano_", PEDALS.source], acoustic_guitar: ["guitar_"], electric_guitar: ["electric_guitar_", `${STRUM}|${FILTER}`], electric_bass: ["electric_bass_", FILTER], acoustic_bass: ["acoustic_bass_"],
  upright_bass: ["upright_bass_"], ukulele: ["ukulele_", STRUM], mandolin: ["mandolin_", STRUM], twelve_string: ["twelve_string_", STRUM], banjo: ["banjo_", STRUM],
  solo_strings: ["solo_strings_"], string_section: ["string_section_", SUSTAIN], woodwind: ["woodwind_"], orchestral_brass: ["orchestral_brass_"], pipe_organ: ["pipe_organ_", SUSTAIN], free_reed: ["free_reed_", SUSTAIN],
  plucked_string: ["plucked_string_", SUSTAIN], chromatic_percussion: ["chromatic_percussion_", SUSTAIN], singer: ["singer_"],
};
const is = (what: string | RegExp | undefined, path: string) => what !== undefined && (typeof what === "string" ? new RegExp(`^(?:${what})`) : what).test(path);
const ALWAYS = ["engine_model", "master_gain", "chorus_mix", "chorus_rate", "chorus_depth", "chorus_feedback", "saturation", "output_width"];
const all: string[] = entry.parameters.filter((p: any) => !p.hidden && !p.readOnly).map((p: any) => p.path), models: string[] = entry.parameters.find((p: any) => p.path === "engine_model").values;
check("models", models.filter((m) => !own[m]));
for (const [i, model] of models.entries()) {
  const voices = i < models.indexOf("concert_grand"), [mine, more] = own[model];
  const wanted = all.filter((p) => ALWAYS.includes(p) || is(mine, p) || is(more, p) || (voices && !Object.entries(own).some(([m, [r]]) => m !== model && is(r, p))));
  const shown = shownWith(model);
  check(`${model}: ${shown.size} settings`, [...wanted.filter((p) => !shown.has(p)).map((p) => `no ${p}`), ...[...shown].filter((p) => !wanted.includes(p)).map((p) => `${p} is not for it`)]);
}
