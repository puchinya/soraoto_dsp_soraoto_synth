# Soraoto Synth

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-no__std-orange?logo=rust)
![WebAssembly](https://img.shields.io/badge/WebAssembly-simd128-654FF0?logo=webassembly&logoColor=white)

[soraotoDSL](https://github.com/puchinya/soraoto_dsl) 向けの総合音源プラグインです。ウェーブテーブルのシンセサイザーから、グランドピアノ、ギター、ベース、管弦楽器、歌声まで、27種類の音源モデルを1つにまとめています。

録音サンプルは使わず、すべての音を計算で合成します。

## 特徴

- **103個のプリセット:** 楽器名やシンセサイザーの音色名で選べます。音量はすべてそろえてあります。
- **弦1本ずつの物理モデル:** ギター、ベース、ウクレレ、マンドリン、12弦ギター、バンジョーは、弦、胴、ピックアップの振動を計算します。
- **管弦楽器と声も1つずつ:** 弓と松脂、リード、唇、管の中の空気、音板、声帯の動きを計算し、スラーは1本の楽器のままつなぎます。
- **人が弾くようなストローク:** 3音以上の和音は、弦ごとに時間をずらして鳴ります。書く順序でダウンとアップを選べます。
- **奏法に対応:** ハンマリング、プリング、スライド、パームミュート、ハーモニクス、スラップなどを使えます。
- **専用画面:** 選んだ音源に効くつまみだけを表示します。日本語と英語に対応しています。
- **軽い処理:** WebAssembly SIMDを使い、演奏中にメモリを確保しません。同じ曲は、いつも同じ音になります。

### 音源モデル

| 種類 | モデル |
| --- | --- |
| シンセサイザー | `wavetable` |
| 鍵盤 | `concert_grand` |
| ギター | `acoustic_guitar` `twelve_string` `electric_guitar` |
| ベース | `electric_bass` `acoustic_bass` `upright_bass` |
| 撥弦楽器 | `ukulele` `mandolin` `banjo` `plucked_string` |
| 弦楽器 | `solo_strings` `string_section` |
| 管楽器 | `woodwind` `orchestral_brass` `pipe_organ` `free_reed` |
| 鍵盤打楽器 | `chromatic_percussion` |
| 声 | `singer` |
| 軽い物理モデル | `pluck` `tine` `bowed` `flute` `reed` `brass` `vocal` |

## インストール

soraotoDSLに同梱されているので、入れる必要はありません。soraotoDSLは、[Releases](https://github.com/puchinya/soraoto_dsp_soraoto_synth/releases)のファイルを使います。

自分で作るときは、[ビルド](#ビルド)を見てください。

## クイックスタート

`import`を書かずに、`SoraotoSynth`の名前で使います。

```soraoto
track Guitar { sound: SoraotoSynth.clean_guitar }
track Bass { sound: SoraotoSynth.finger_bass }
track Pad { sound: SoraotoSynth.warm_pad { filter_cutoff: 2400hz  amp_attack: 400ms } }
```

プリセットの一覧とパラメータの選び方は、プラグインに入っている[ガイド](metadata/archive/docs/guide.md)にあります。

## ビルド

[Rust](https://www.rust-lang.org/tools/install)とPython 3が必要です。Rustの版は`rust-toolchain.toml`で決まり、自動で入ります。

```bash
python3 tools/build_plugin.py
```

`dist/`に次のファイルができます。

| ファイル | 内容 |
| --- | --- |
| `soraoto-synth.soraotoplug` | プラグイン |
| `soraoto-synth.soraotoplug.sha256` | チェックサム |
| `soraoto-synth.presets.json` | プリセットの値。soraotoDSLが音源の一覧を作るときに使う |
| `THIRD_PARTY_LICENSES.txt` | 使っているもののライセンス |
| `plugin.wasm` | 試験用のモジュール |

### 音を確かめる

プラグインを使わずに、プリセットをWAVファイルに書き出せます。

```bash
cargo run --release -p soraoto-synth --example render -- clean_guitar upright_bass
```

名前を省くと、すべてのプリセットを`samples_out/`に書き出します。

ギターとベースの仲間は、楽器だけを鳴らすデモもあります。オプションは`--electric`、`--bass`、`--acoustic-bass`、`--upright-bass`、`--ukulele`、`--mandolin`、`--twelve-string`、`--banjo`です。省くと、アコースティックギターを鳴らします。

```bash
cargo run --release -p instrument-demos -- --banjo
```

## テスト

```bash
cargo test --workspace
```

次の試験は、ビルドしたプラグインを本物のエンジンで鳴らします。[Node.js](https://nodejs.org/) 24以降と、`node engine/build.ts`を済ませた[soraoto_dsl](https://github.com/puchinya/soraoto_dsl)が必要です。場所は`SORAOTO_DSL_DIR`で指定します。省くと、隣の`../soraoto_dsl`を使います。

```bash
# 全プリセットの音と音量（意図して音を変えたら --update を付ける）
node tests/plugin/sounds.test.ts

# 専用画面
node tests/plugin/screen.test.ts

# グランドピアノと録音の比較
node crates/grand-piano/recordings/recordings.test.ts

# ギターとベースの短い曲を samples_out/ に書き出し、負荷を測る
node tools/render_songs.ts
```

## ディレクトリ構成

```text
crates/
  soraoto-synth/     プラグイン本体（パラメータ、発音、フィルタ、変調、出力）
  physical/          弦、管、リード、金管、声の物理モデル
  grand-piano/       グランドピアノ
  acoustic-guitar/   アコースティックギターを音源モデルとして鳴らす
  instruments/       弦、管、オルガン、声、鍵盤打楽器の物理モデルと奏者
  fretted/           そのほかのギター、ベースの仲間を音源モデルとして鳴らす
  plucked-string-core/  弦、胴、ピックアップ、奏法の共通の部品
  *-core/            楽器そのもの（エレキギター、ベース、ウクレレ、バンジョーなど）
metadata/            パラメータ、プリセット、専用画面、ガイド
tests/plugin/        ビルドしたプラグインの試験
tools/               ビルド、試聴、データの生成、ピアノの調整の道具
samples/             デモで鳴らす曲
experiments/         弦の計算方式の試作、管弦楽器の検査と試聴、負荷の測定
docs/                仕様書、設計書
```

## ドキュメント

- [ドキュメント目次](docs/README.md)
- [製品仕様](docs/specs/soraoto-synth-spec.md)
- [音源モデル仕様](docs/specs/engine-models-spec.md)
- [設計](docs/design/soraoto-synth-design.md)

## コントリビューション

不具合の報告や提案はIssuesへ、修正はPull Requestでお送りください。

## ライセンス

[MIT License](LICENSE)

グランドピアノの一部の値は、Salamander Grand Piano V3（Alexander Holm、[CC BY 3.0](https://creativecommons.org/licenses/by/3.0/)）の録音を分析して合わせました。録音そのものは含みません。
