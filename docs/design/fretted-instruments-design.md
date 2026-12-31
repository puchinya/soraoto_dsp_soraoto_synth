# ギターとベースの仲間の設計

- 仕様: [`fretted-instruments-spec.md`](../specs/fretted-instruments-spec.md)

## 1. 層

楽器そのものは、`crates/`の楽器ごとのcrateが計算する。その作りは[撥弦楽器の設計](plucked-string-design.md)が定める。ここでは、それをSoraoto Synthの音源モデルとして鳴らす層を扱う。

## 2. 分担

| 場所 | 担当 |
|---|---|
| `crates/<楽器>-core` | 弦、胴、ピックアップ、奏法、単音の弦の割り当て |
| `crates/plucked-string-core`の`instrument` | 全楽器に共通のtrait `Instrument`と、指板の形`Fretboard` |
| 同`strum` | ストロークの弦ごとの時刻、強さ、向き |
| `crates/fretted`の`lib.rs` | 1台分の置き場所、楽器の切り替え、パラメータの受け渡し、休止 |
| 同`hand.rs` | 音符の待ち行列、和音の割り当て、ストローク、表情、スラップの選び方 |
| `crates/soraoto-synth`の`lib.rs` | パラメータの並び、フィルタ、コーラスの手前の出力 |

## 3. 置き場所

楽器の状態は1台で73〜411 KBある。同時に使うのは1台なので、最も大きいものが入る場所を1つだけ持つ。モデルが選ばれたときに、0で埋めたメモリの上へ`init`で直接作る。エンジンのスタックは64 KBなので、スタックを経由しない。演奏中にメモリを確保しない。

楽器の呼び分けには`dyn Instrument`を使う。呼び出しは1ブロックに数回なので、負荷には現れない。

## 4. パラメータの並び

descriptorでは、楽器ごとのパラメータを、楽器のcrateの番号の順(2番の機種から)に続けて並べる。そのため、値の列をそのまま渡せる。範囲と既定値の一致は、`soraoto-synth`の単体試験で確かめる。前と同じ値は渡さない。機種や弦を替えると弦を張り直し、鳴っている音は止まる。

`electric_bass_slap`は楽器のcrateになく、`hand.rs`が奏法に置き換える。

## 5. 和音の割り当て

弦を開放弦の高い順に並べ、使う弦のすべての組み合わせ(最大で64通り)を調べる。高い音ほど高い弦に置き、押さえる幅が最も小さく、次にフレットの合計が最も小さい組を選ぶ。ウクレレの4弦やバンジョーの5弦のように、低い側に高い弦があっても、この順なら手の形が正しくなる。

弦の数より音が多いときは、高い方の音と一番低い音を残す。

## 6. 休止と再現性

弦が止まり、出力が−120 dBを下回ったら計算をやめ、0を出す。乱数の種は固定で、resetで元に戻る。

## 7. 測った負荷

2026-12-31に、開発機(Apple M2 Pro)のNodeで、`tools/render_songs.ts`の12秒の曲を48 kHzで鳴らして測った。値は実時間に対する割合である。

| プリセット | 負荷 | プリセット | 負荷 |
|---|---:|---|---:|
| `acoustic_guitar`(基準) | 4.25% | `fretless_bass` | 1.23% |
| `twelve_string_guitar` | 2.71% | `slap_bass` | 1.15% |
| `clean_guitar` | 1.78% | `finger_bass` | 1.13% |
| `driven_guitar` | 1.60% | `picked_bass` | 1.07% |
| `jazz_guitar` | 1.40% | `banjo` | 1.00% |
| `upright_bass` | 1.36% | `ukulele` | 0.97% |
| `mandolin` | 1.27% | `acoustic_bass` | 0.95% |

## 8. 検証との対応

| 対象 | 証拠 |
|---|---|
| 全楽器の発音、休止、くり返し、ストローク、和音の形、レガートの弦、スラップ、音色の表情 | `soraoto-synth-fretted`の単体試験 |
| パラメータの一致、切り替え、フィルタ、reset | `soraoto-synth`の単体試験 |
| 全プリセットの音の記録と音量 | `tests/plugin/sounds.test.ts` |
| 画面に出るパラメータ | `tests/plugin/screen.test.ts` |
