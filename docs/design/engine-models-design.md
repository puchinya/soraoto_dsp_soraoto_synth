# Soraoto Synth 音源モデルの設計

- 仕様: [`engine-models-spec.md`](../specs/engine-models-spec.md)

## 1. 範囲

`EngineModel`の各値が、処理でどう呼び分けられるかを記録する。列挙値の順序とパラメータの構成は`descriptor.json`、発音の状態は`src/voice.rs`が担当する。製品としての役割は仕様が定める。値1〜7の計算方法は[物理モデル音源の設計](physical-model-design.md)に書く。

## 2. 呼び分け

| 値 | モデル | レンダラーと状態の担当 |
|---:|---|---|
| 0 | `wavetable` | `voice.rs`。2系統のオシレーター、ユニゾン、サブ、ノイズ。波形表は`tables.rs` |
| 1 | `pluck` | `soraoto-synth-physical`の`Pluck`。遅延線は音源が発音ごとに持つ |
| 2 | `tine` | 同`Tine`: タインの部分音、磁束を拾うピックアップ、胴 |
| 3 | `bowed` | 同`Bowed`: 弓に付いて滑る弦ののこぎり波、胴と開放弦 |
| 4 | `flute` | 同`Flute`: 歌口で振れる噴流、息、胴 |
| 5 | `reed` | 同`Reed`: リードが開閉するパルス、息、胴 |
| 6 | `brass` | 同`Brass`: 唇の波形、力で切り立つ管、マウスピースとベル |
| 7 | `vocal` | 同`Vocal`: 声門の波形、母音で動く5つのフォルマント、鼻腔と胸 |
| 8 | `concert_grand` | `soraoto-synth-grand-piano`: 鍵が弦を持つモーダルピアノ。詳細は[グランドピアノ設計](grand-piano-design.md) |
| 9 | `acoustic_guitar` | `soraoto-synth-acoustic-guitar`: 弦6本と胴を持つ1本のギター。詳細は[その設計](acoustic-guitar-design.md) |
| 10〜17 | `electric_guitar`から`banjo` | `soraoto-synth-fretted`: 選ばれた1台の弦と胴。詳細は[その設計](fretted-instruments-design.md) |
| 18〜26 | `solo_strings`から`singer` | `soraoto-synth-instruments`: 選ばれた1つの種類の奏者と楽器。詳細は[その設計](full-physical-models-design.md) |

列挙値と呼び分けを一致させる。値の順序を変えない。モデル名から新しいPlugin IDを作らない。

## 3. 発音と描画の共通部分

全モデルが、共通の発音のライフサイクル、音符ごとの表情の平滑化、エンベロープ、モジュレーション、パンと出力の段を使い、処理中にメモリを確保しない。

`pluck`は、発音の開始時と、レガートで鍵を替えたときに弦をはじき直す。`bowed`、`flute`、`reed`、`brass`は連続的に鳴るモデルで、音高が連続的に変わる間も共鳴の状態を保つ。この4つと`vocal`は、ユニゾンの数を奏者の人数として使う。

`concert_grand`は、発音ごとにハンマーだけを持ち、88鍵の弦と響板を実体で1組共有する。`acoustic_guitar`から後のモデルも、弦と胴を実体で1組持ち、音符を直接受け取る。ほかのモデルは、発音ごとに共鳴器を持つ。

## 4. 音源の選択とメタデータ

音源モデルは、`engine_model`パラメータとfactory presetが指定する。プリセットは`presets.json`に書き、生成したdescriptorは`build/`に置く。

## 5. 検証との対応

| 対象 | 証拠 |
|---|---|
| 各モデルの音程と発音 | `soraoto-synth-physical`と`soraoto-synth`の単体試験 |
| 全プリセットの音と音量 | `tests/plugin/sounds.test.ts` |
| 種類ごとに画面へ出るパラメータ | `tests/plugin/screen.test.ts` |
| ギター、ベースとその仲間 | `soraoto-synth-acoustic-guitar`と`soraoto-synth-fretted`の単体試験 |
| 弦、管、声、鍵盤打楽器 | `soraoto-synth-instruments`の単体試験と`tools/check_sounds.py` |
| ピアノ | `soraoto-synth-grand-piano`の単体試験と`recordings/recordings.test.ts` |

モデルの動作を変えるときは、合格条件と、それに合う試験を加える。

## 6. パラメータの効く時期

`concert_grand`では、ユニゾン、非調和性、ハンマーの硬さと雑音は打鍵時に読み、共有の響板の大きさは次の処理ブロックで効く([グランドピアノ仕様](../specs/grand-piano-spec.md#5-観察できる動作))。パラメータの届き方、要求した値の読み出し、保存の形は、ほかのモデルと同じである。
