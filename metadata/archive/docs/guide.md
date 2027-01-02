# Soraoto Synth

Start from the preset that is closest to the sound you want, then change a few parameters. The comment of each preset tells what it is for.

```soraoto
track Pad { sound: SoraotoSynth.warm_pad { filter_cutoff: 2400hz  amp_attack: 400ms } }
track Bass { sound: SoraotoSynth.round_bass }
track Lead { sound: SoraotoSynth.mono_lead { portamento: 40ms  lfo1_pitch: 8cent } }
```

## Instruments by name

| Family | Presets |
|---|---|
| Strings | `violin` `viola` `cello` `contrabass`, sections `strings_wide` `tremolo_strings` `pizzicato_strings` |
| Brass | `trumpet` `trombone` `french_horn` `tuba`, section `brass_pop` |
| Winds | `concert_flute` `piccolo` `recorder` `pan_flute` `shakuhachi` `clarinet` `oboe` `bassoon` `alto_sax` `tenor_sax` `harmonica` |
| Keys | `concert_grand` `ep_bell` `clavinet` `harpsichord` `church_organ` `celesta` `accordion` |
| Mallets | `vibraphone` `marimba` `xylophone` `glockenspiel` `music_box` `kalimba` |
| Guitars | `acoustic_guitar` `nylon_guitar` `twelve_string_guitar` `clean_guitar` `driven_guitar` `jazz_guitar` |
| Relatives of the guitar | `ukulele` `mandolin` `banjo` `open_back_banjo` `tenor_banjo` |
| Plucked | `koto` `shamisen` `sitar` `harp_glass` |
| Bass | `finger_bass` `picked_bass` `slap_bass` `fretless_bass` `acoustic_bass` `upright_bass` |
| Voices | `choir_aah` `choir_ooh` `vocal_ah` |

Write notes in the range that the real instrument has; far outside it the sound loses its character.

## Engine models

`engine_model` decides how the sound is made. The parameters of a model begin with its prefix and do nothing in the others. A preset has already set the model, so it is seldom needed in a song.

| Model | Sound | Its parameters |
|---|---|---|
| `wavetable` | synthesizer: basses, leads, pads, effects | `osc_`, `unison_`, `sub_`, `noise_`, `fm_`, `ring_mix`, `hard_sync`, `phase_distortion`, `pulse_width` |
| `pluck` | light plucked string for synthetic plucks | `pluck_` |
| `tine` | bell-like electric piano | `tine_` |
| `bowed` | light bowed string for pads | `bow_` |
| `flute` | light flute | `flute_` |
| `reed` | light reed | `reed_` |
| `brass` | light brass | `brass_` |
| `vocal` | light voice | `vocal_` |
| `concert_grand` | grand piano | `piano_` |
| `acoustic_guitar` | acoustic guitar with steel or nylon strings | `guitar_` |
| `electric_guitar` | electric guitar without an amplifier | `electric_guitar_` |
| `electric_bass` | electric bass, also fretless and slapped | `electric_bass_` |
| `acoustic_bass` | acoustic bass guitar with frets | `acoustic_bass_` |
| `upright_bass` | plucked double bass | `upright_bass_` |
| `ukulele` | soprano, concert or tenor ukulele | `ukulele_` |
| `mandolin` | mandolin with four pairs of strings | `mandolin_` |
| `twelve_string` | acoustic guitar with six pairs of strings | `twelve_string_` |
| `banjo` | banjo with five strings, or tenor banjo with four | `banjo_` |
| `solo_strings` | violin, viola, cello, double bass | `solo_strings_` |
| `string_section` | string section, sustained or tremolo | `string_section_` |
| `woodwind` | clarinet, oboe, bassoon, saxophones, flutes, recorder, shakuhachi, pan flute | `woodwind_` |
| `orchestral_brass` | trumpet, trombone, horn, tuba, brass section | `orchestral_brass_` |
| `pipe_organ` | organ with four stops | `pipe_organ_` |
| `free_reed` | accordion, harmonica | `free_reed_` |
| `plucked_string` | harp, harpsichord, koto, shamisen, sitar, clavinet, pizzicato | `plucked_string_` |
| `chromatic_percussion` | marimba, xylophone, vibraphone, glockenspiel, celesta, music box, kalimba, electric piano | `chromatic_percussion_` |
| `singer` | one singer or a choir | `singer_` |

Envelopes, filter, LFOs, pan, chorus and saturation work for the models from `wavetable` to `vocal`. The models from `concert_grand` on (piano, guitars, basses, orchestral instruments, organ, percussion, singers) take their own parameters, `chorus_`, `saturation`, `output_width` and `master_gain`. `electric_guitar` and `electric_bass` also take `filter_mode`, `filter_cutoff` and `filter_resonance`, for the whole instrument.

In `bowed`, `flute`, `reed`, `brass` and `vocal`:

- `unison_voices` is the number of players or singers: 1 is a soloist, 5 to 8 a section or a choir. Each has a vibrato of its own.
- `unison_detune` and `stereo_spread` set how far apart they are.
- Hard notes are brighter, not only louder.
- The pressure of a note changes brightness and loudness, except in `vocal`. The timbre of a note changes the brightness, and in `vocal` the vowel.

## Guitars, basses and their relatives

One track is one instrument with its real number of strings. It chooses strings and frets by itself, and a string plays one note at a time. This is true for the models from `acoustic_guitar` to `banjo`.

- Three or more notes that start together are a stroke, on every instrument but the basses. Write the lowest first for a down stroke and the highest first for an up stroke. An up stroke reaches only the upper `guitar_strum_up_strings` strings. `guitar_strum_` and `guitar_chord_change_gap` work for all of them.
- `technique` of a note is played: `hammer`, `pull`, `slide`, `gliss`, `bend`, `vibrato`, `mute`, `palm_mute`, `harmonic`, `dead_note`, `brush`, on basses also `slap` and `pop`. So are `articulation: "let_ring"`, `"staccato"` and `"accent"`.
- There are no pedals. Use `let_ring` to keep strings sounding.
- A capo (`guitar_capo`, `electric_guitar_capo`, `twelve_string_capo`, `banjo_capo`) and `guitar_tuning_preset` change which strings are used, not the pitch of the song.
- `electric_guitar` and `electric_bass` are the signal at the jack. Put `AmpSimulator` after them for an amplifier; `saturation` alone is only a little dirt.
- `electric_bass_slap` slaps plain notes on the low strings and pops them on the two high ones. `electric_bass_fretless` takes the frets away.
- `electric_bass_string_count: 5` and the same for the other basses add a low B. `ukulele_low_g` tunes the fourth string an octave lower.
- `mandolin_tremolo_rate` above 1 repeats held notes, about 12 for a quick tremolo.

## Strings, winds, percussion and singers

The models from `solo_strings` to `singer` compute the strings, tubes, reeds, bars and throats themselves. Choose an instrument by its preset.

- Solo instruments (`solo_strings`, `woodwind`, `orchestral_brass` but its section, `singer` but its choir) play one line. Let a note overlap the next one for a slur; leave a gap for a new attack. `articulation: "legato"` also slurs notes that only touch, and `"staccato"` shortens the bow.
- Notes of a solo instrument that start together are a chord: double stops on strings, up to four players on winds. For chords use a section: `strings_wide`, `brass_pop`, `choir_aah`.
- Velocity is the bow, the breath or the stroke: louder and mostly brighter. `church_organ` and `harpsichord` keep their loudness; for the organ open and shut its stops.
- The pressure of a note swells a note that is held. Its volume fades it.
- The sustain pedal holds sections, organ, accordion, plucked strings and percussion, but not solo strings, winds and singers.
- `singer_vowel` moves the mouth while a note is held. The `_vibrato` parameters are factors: 0 none, 1 usual, 2 twice as much.
- There is no envelope and no filter. For another attack change the velocity; for a darker tone put `EQ` after it.

## Which parameter for which wish

| Wish | Change |
|---|---|
| darker, softer | lower `filter_cutoff` |
| brighter | raise `filter_cutoff`; for `wavetable` also `osc_a_position` towards 0.29 |
| shorter, plucked | short `amp_decay`, low `amp_sustain`, short `amp_release` |
| swells in | longer `amp_attack` |
| rings on | longer `amp_release` |
| fatter, wider | `unison_voices` 3 to 7 with `unison_detune` 8 to 25, `stereo_spread`, `chorus_mix` |
| more weight | `sub_level` |
| alive, moving | `lfo2_position` 0.03, `voice_drift` 3, `voice_age_motion` |
| vibrato | `lfo1_pitch` 5cent to 15cent at `lfo1_rate` 5hz |
| vibrato that grows while the note is held | `mod1_source: note_age  mod1_destination: vibrato  mod1_amount: 0.25` |
| a section instead of a soloist | `unison_voices` 5 to 8, `unison_detune` 7 to 14, `stereo_spread` 0.8 |
| a snap or squelch at the start | low `filter_cutoff`, `filter_env_amount` 0.4 to 0.8, short `filter_decay`; more `filter_resonance` squelches |
| glide between notes | `voice_mode: legato` with `portamento` 20 to 80 ms |
| dirt | `saturation`, `filter_drive` |
| thinner or rounder guitar, bass, banjo | its `pick_position` or `pluck_position`: small is thin, large is round |
| older or damped strings | its `string_damping` |

## Waveforms of `wavetable`

`osc_a_position` and `osc_b_position` go through eight waves and blend between them: 0 sine, 0.14 triangle, 0.29 saw, 0.43 square, 0.57 thin pulse, 0.71 vowel-like, 0.86 metallic, 1 bright and hollow.

## Routes

Four routes connect a source to a destination: `mod1_source`, `mod1_destination`, `mod1_amount`, and so on to `mod4_`. This opens the filter while a note is held:

```soraoto
track Swell { sound: SoraotoSynth.dark_pad { mod1_source: note_age  mod1_destination: filter_cutoff  mod1_amount: 0.3 } }
```

## Balance and cost

- Set the balance of a mix with `gain` and `pan` of the track, not with `master_gain`.
- Many unison voices, `oversample: x4` and long releases cost the most time.
