# ギターとベースの仲間の仕様

- 対象: Soraoto Synthの音源モデル10〜17。`electric_guitar` `electric_bass` `acoustic_bass` `upright_bass` `ukulele` `mandolin` `twelve_string` `banjo`
- 位置づけ: [`soraoto-synth-spec.md`](soraoto-synth-spec.md)に付随する規範
- 設計: [ギターとベースの仲間の設計](../design/fretted-instruments-design.md)

## 1. 楽器の形

Soraoto Synth 1つが、実際の楽器と同じ数の弦を持つ1台の楽器になる。弦1本(複弦は1組)は1つの音を鳴らすので、同時に鳴る音は弦の数までとする。

弦、胴、ピックアップの音と、機種ごとの違いは、楽器ごとの仕様書([エレキギター](electric-guitar-spec.md)、[エレキベース](electric-bass-spec.md)、[アコースティックベース](acoustic-bass-spec.md)、[ウッドベース](upright-bass-spec.md)、[ウクレレ](ukulele-spec.md)、[マンドリン](mandolin-spec.md)、[12弦ギター](twelve-string-spec.md)、[バンジョー](banjo-spec.md))が定める。ここでは、Soraoto Synthの中での動作だけを定める。

どの弦のどのフレットで鳴らすかは音源が決める。カポは曲の音程を変えない。

## 2. パラメータ

- 名前は、音源モデルの名前で始まる。範囲、既定値、説明は[`descriptor.json`](../../metadata/descriptor.json)が定め、楽器のcrateの値と一致する。楽器の側の音量だけは出さず、`master_gain`を使う。
- どのモデルにも、`chorus_*`、`saturation`、`output_width`、`master_gain`が効く。
- `electric_guitar`と`electric_bass`には、`filter_mode`、`filter_cutoff`、`filter_resonance`も効く。フィルターは楽器全体の出力に1つだけかかる。
- エンベロープ、LFO、変調の経路、発音方式、ペダル、音符ごとのパンは効かない。弦を響かせたままにするには、奏法の`let_ring`を使う。
- エレキギターとエレキベースは、アンプを通さない音を出す。アンプとひずみは別のエフェクトが受け持つ。

音符の表情は、音程、圧力、音色(弾く位置)が演奏中か発音時に効く。音量は、発音時の強さだけに効く。

## 3. ストローク

`electric_guitar`、`ukulele`、`mandolin`、`twelve_string`、`banjo`では、同じ時刻に始まる3つ以上の音を1回のストロークとする。向き、遅れ、早く離す間は[アコースティックギターの§3](acoustic-guitar-spec.md#3-ストローク)と同じで、同じ`guitar_strum_*`と`guitar_chord_change_gap`を使う。

ベースの3種類では、同じ時刻の音を同時に弾く。

手で押さえられない和音は、ストロークにせず、1音ずつ弦に割り当てる。

## 4. 奏法

[アコースティックギターの§4](acoustic-guitar-spec.md#4-奏法)の奏法に、`slap`と`pop`を加えたものを受け取る。`hammer`、`pull`、`slide`、`gliss`は、直前の音の弦で弾けるなら、その弦でつなげる。

`electric_bass_slap`を入れると、奏法を指定しない音を、低い弦では`slap`、高い2本では`pop`で弾く。

## 5. 適合

- 全モデルが鳴り、離鍵の後に消えて休止し、残り続ける音がない。
- 同じ曲を繰り返すと、同じ音になる。
- パラメータの範囲と既定値が、楽器のcrateと一致する。
- モデルを替えたとき、前の楽器の音が残らない。
- 48 kHzでの負荷が、同じ方法で測った`acoustic_guitar`を超えない。
- 実在の製品の正確な再現は約束しない。
