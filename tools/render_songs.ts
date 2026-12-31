// Plays a short piece with every fretted preset in the engine of soraotoDSL, writes samples_out/<preset>.wav, and prints the load.
// node tools/render_songs.ts [preset ...]
import { mkdirSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { type Note, play, root, start } from "../tests/plugin/engine.ts";

const GUITAR = [[43, 47, 50, 55, 59, 67], [40, 47, 52, 55, 59, 64], [48, 52, 55, 60, 64], [50, 57, 62, 66]], POWER = [[43, 50, 55], [40, 47, 52], [48, 55, 60], [50, 57, 62]];
const JAZZ = [[43, 53, 59, 64], [40, 50, 55, 59], [45, 55, 60, 64], [50, 60, 66, 69]], SMALL = [[62, 67, 71], [64, 67, 71, 76], [60, 64, 67, 72], [62, 66, 69, 74]];
const note = (beat: number, length: number, pitch: number, velocity: number, articulation = 0): Note => [beat, length, pitch, velocity, 0xffff, articulation, []];
/** Down and up strokes, two for each beat of the hand. */
const strum = (chords: number[][]) => [
  ...Array.from({ length: 16 }, (_, b) => { const c = chords[b >> 2]; return (b % 2 ? [...c].reverse().slice(0, 4) : c).map((p) => note(b / 2, 0.48, p, b % 4 ? 0.6 : 0.85)); }).flat(), ...chords[0].map((p) => note(8, 2.5, p, 0.8))];
const arpeggio = (up: number) => [...Array.from({ length: 16 }, (_, b) => { const c = GUITAR[b >> 2]; return note(b / 2, 0.9, c[[0, 3, 2, Math.min(4, c.length - 1)][b % 4]] + up, 0.7); }), note(8, 2, GUITAR[0][0] + up, 0.7)];
const line = (articulation = 0) => [...[43, 43, 55, 43, 40, 40, 52, 47, 36, 48, 43, 45, 38, 50, 45, 42].map((p, i) => note(i / 2, 0.42, p, i % 4 ? 0.65 : 0.85, articulation)), note(8, 2, 43, 0.8)];
const melody = [...[67, 71, 74, 79, 78, 74, 71, 69, 67, 64, 67, 71, 69, 66, 62, 66].map((p, i) => note(i / 2, 0.48, p, 0.7)), note(8, 2, 67, 0.8)];
const VIBRATO = 7;
const SONGS: Record<string, Note[]> = {
  acoustic_guitar: strum(GUITAR), nylon_guitar: arpeggio(0), twelve_string_guitar: strum(GUITAR), clean_guitar: strum(GUITAR), driven_guitar: strum(POWER), jazz_guitar: strum(JAZZ),
  finger_bass: line(), picked_bass: line(), slap_bass: line(), fretless_bass: line(VIBRATO), acoustic_bass: line(), upright_bass: line(),
  ukulele: strum(SMALL), mandolin: melody, banjo: arpeggio(12), open_back_banjo: arpeggio(12), tenor_banjo: strum(SMALL),
};

const SECONDS = 12, host = await start(), folder = resolve(root, "samples_out"), wanted = process.argv.slice(2);
mkdirSync(folder, { recursive: true });
for (const [preset, notes] of Object.entries(SONGS)) {
  if (wanted.length && !wanted.includes(preset)) continue;
  const began = performance.now(), out = await play(host, preset, notes, SECONDS), load = (performance.now() - began) / SECONDS / 10;
  const most = out.reduce((m, c) => c.reduce((a, v) => Math.max(a, Math.abs(v)), m), 1e-9), frames = SECONDS * host.rate, wav = Buffer.alloc(44 + frames * 4);
  wav.write("RIFF"); wav.writeUInt32LE(36 + frames * 4, 4); wav.write("WAVEfmt ", 8); wav.writeUInt32LE(16, 16); wav.writeUInt16LE(1, 20); wav.writeUInt16LE(2, 22);
  wav.writeUInt32LE(host.rate, 24); wav.writeUInt32LE(host.rate * 4, 28); wav.writeUInt16LE(4, 32); wav.writeUInt16LE(16, 34); wav.write("data", 36); wav.writeUInt32LE(frames * 4, 40);
  // All files are equally high, for listening.
  for (let i = 0; i < frames; i++) out.forEach((c, n) => wav.writeInt16LE(Math.round(c[i] * 0.7 / most * 32767), 44 + i * 4 + n * 2));
  writeFileSync(resolve(folder, `${preset}.wav`), wav);
  console.log(`${preset.padEnd(22)} load ${load.toFixed(2)} %  peak ${(20 * Math.log10(most)).toFixed(1)} dBFS`);
}
process.exit(0);
