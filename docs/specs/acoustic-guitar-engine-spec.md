# アコースティックギターの音源仕様書

- **対象**: `acoustic-guitar-core`（音源モデル2 `acoustic_guitar`）
- **関連文書**: [Soraoto Synthの中での動作](acoustic-guitar-spec.md) / [物理モデル・数理仕様書](acoustic-guitar-model-spec.md) / [作り込みの範囲](acoustic-guitar-scope-spec.md) / [撥弦楽器の設計](../design/plucked-string-design.md)

音源そのものの機能、パラメータ、イベント、検証基準を定義する。Soraoto Synthでは、パラメータ名の前に`guitar_`が付く。範囲と既定値の正本は[descriptor.json](../../metadata/descriptor.json)である。

---

## 1. 概要・非機能仕様

6 弦物理モデリング・アコースティックギター音源である。ABIに依存しない。

| 項目 | 仕様 |
| --- | --- |
| オーディオ出力 | ステレオ 2ch（Main Out: L / R, `f32`） |
| 必須 WASM 拡張 | `simd128` |
| 処理レイテンシ | **0 サンプル**（Partition 0 時間領域 FIR + 256 点 Overlap-Save 分割畳み込み） |
| 推奨テイル長 | $4.5 \times f_s$ サンプル |
| 対応サンプルレート | `8,000 Hz 〜 192,000 Hz`（主要検証: `44.1 / 48 / 96 kHz`） |
| 決定性・不変性 | **完全ビット決定性**、**ブロックサイズ不変**（任意ブロック分割でビット一致） |
| パラメータ | 全 **37** パラメータ / 全 **4** 物理モデル |
| Body IR 構成 | 全 **8** 本の因果最小位相 6144-tap（128.0 ms @ 48 kHz）ステレオ IR（4 モデル × Rosewood / Mahogany） |

---

## 2. ギターモデル仕様

### 2.1 物理ベースモデル（全 4 モデル）

| Model Enum (`guitar_model`) | 表示名 | 基準ボディモード（Rosewood 時） | 音響キャラクター・想定用途 |
| --- | --- | --- | --- |
| `steel_dreadnought` (`0`) | Steel Dreadnought | A0 ≈ 98 Hz / T(1,1) ≈ 192 Hz / B1 ≈ 250 Hz | スプルース表板ドレッドノート（Martin D-28 / D-18 系）。伴奏ストローク・弾き語り向け。 |
| `steel_fingerstyle` (`1`) | Steel Fingerstyle OM | A0 ≈ 103 Hz / T(1,1) ≈ 200 Hz / B1 ≈ 262 Hz | 小ぶりな OM / コンサートボディ（OM-28 / OM-18 系）。フィンガーピッキング・ソロギター向け。 |
| `steel_bright_pick` (`2`) | Steel Bright Pick | A0 ≈ 99 Hz / T(1,1) ≈ 195 Hz / B1 ≈ 254 Hz | ブリッジ寄りピッキングと明瞭な高域設定。16 ビートカッティング・ポップス伴奏向け。 |
| `nylon_classical` (`3`) | Nylon Classical Concert | A0 ≈ 92 Hz / T(1,1) ≈ 182 Hz / B1 ≈ 232 Hz | ファンブレーシング・シダー表板クラシックギター。低非調和性ナイロン弦（1〜3 弦プレーン、4〜6 弦巻弦）。 |

---

## 3. チューニング・弦モード仕様

### 3.1 チューニングプリセット (`tuning_preset`, ID 4)

開放弦の基準 MIDI ノート番号（1 弦高音 → 6 弦低音）。`capo`（ID 5, `0..12`）設定時は全弦に `+capo` 半音が加算される。

| Index | 識別子 (`TuningPreset`) | 1 弦 | 2 弦 | 3 弦 | 4 弦 | 5 弦 | 6 弦 |
| :---: | --- | :---: | :---: | :---: | :---: | :---: | :---: |
| `0` | `standard` | E4 (64) | B3 (59) | G3 (55) | D3 (50) | A2 (45) | E2 (40) |
| `1` | `drop_d` | E4 (64) | B3 (59) | G3 (55) | D3 (50) | A2 (45) | D2 (38) |
| `2` | `dadgad` | D4 (62) | A3 (57) | G3 (55) | D3 (50) | A2 (45) | D2 (38) |
| `3` | `open_g` | D4 (62) | B3 (59) | G3 (55) | D3 (50) | G2 (43) | D2 (38) |
| `4` | `open_d` | D4 (62) | A3 (57) | F#3 (54) | D3 (50) | A2 (45) | D2 (38) |

### 3.2 弦割り当てモード (`string_mode`, ID 3)

ノートイベントで `Guitar String`（`1..6`）が明示された場合はその物理弦を使用する。省略時は以下に従う。

- **`strict_6string` (`0`, デフォルト)**: 押弦可能な弦（$0 \le \text{fret} \le \max(24 - \text{capo},\, 1)$）からタプル `(busy, |fret - last_fret[s]|, fret, string_index)` の辞書順最小（非発音中優先 → 移動距離最小 → 低フレット優先 → 低番号弦優先）で決定論的に選択する。
- **`poly_fallback` (`1`)**: まず `strict_6string` と同様に空き弦を探し、押弦可能な弦がすべて発音中の場合は、現在非発音中の弦から開放音高が最も近い弦へ退避割り当てを行い、鍵盤／汎用 MIDI 和音入力時の不自然なボイススティールを抑制する。

---

## 4. Enum 定義 ＆ パラメータ仕様（全 37 パラメータ）

### 4.1 Enum 型定義一覧

各 Enum が取り得る識別子とインデックスは以下の通り。

| Enum 型名 | パラメータ (ID) | 許容値（インデックス: 識別子） |
| --- | --- | --- |
| `GuitarModel` | `guitar_model` (ID 2) | `0`: `steel_dreadnought` / `1`: `steel_fingerstyle` / `2`: `steel_bright_pick` / `3`: `nylon_classical` |
| `StringMode` | `string_mode` (ID 3) | `0`: `strict_6string` / `1`: `poly_fallback` |
| `TuningPreset` | `tuning_preset` (ID 4) | `0`: `standard` / `1`: `drop_d` / `2`: `dadgad` / `3`: `open_g` / `4`: `open_d` |
| `BodyWood` | `body_wood` (ID 36) | `0`: `rosewood` / `1`: `mahogany` |
| `StringMaterial` | `string_material` (ID 37) | `0`: `phosphor_bronze` / `1`: `bronze_80_20` |

### 4.2 全パラメータ一覧（全 37 パラメータ）

コントロールモジュレーション最大クォンタムは `64` サンプル。`automation: sample_accurate` かつ `interpolation: linear` の項目はブロック内サンプル精度の線形ランプ補間に対応する。デフォルト値は [descriptor.json](../../metadata/descriptor.json)（正本）に基づく。

| ID | Path | 型 / 単位 | 範囲 / 許容値（識別子） | デフォルト | 補間 / オートメーション | 機能概要 |
| :---: | --- | --- | --- | :---: | --- | --- |
| 1 | `master_gain` | float (norm) | `0.0..1.0` | `0.72` | linear / sample_accurate | マスター出力ゲイン（80 Hz 平滑化あり） |
| 2 | `guitar_model` | enum (`GuitarModel`) | `0`: `steel_dreadnought`, `1`: `steel_fingerstyle`, `2`: `steel_bright_pick`, `3`: `nylon_classical` | `steel_dreadnought` | step / none | 物理モデル＆専用 Body IR 切替 |
| 3 | `string_mode` | enum (`StringMode`) | `0`: `strict_6string`, `1`: `poly_fallback` | `strict_6string` | step / none | 弦割り当てモード |
| 4 | `tuning_preset` | enum (`TuningPreset`) | `0`: `standard`, `1`: `drop_d`, `2`: `dadgad`, `3`: `open_g`, `4`: `open_d` | `standard` | step / none | 6 弦チューニングプリセット |
| 5 | `capo` | int | `0..12` | `0` | step / none | カポタスト位置（半音） |
| 6 | `pick_position` | float (norm) | `0.05..0.50` | `0.20` | linear / sample_accurate | 弦長比でのピッキング位置（0.05=ブリッジ寄り、0.50=12F 中央） |
| 7 | `pick_hardness` | float (norm) | `0.0..1.0` | `0.58` | linear / sample_accurate | ピック硬さ（パルス幅・励振 LPF・コムノッチ深さに連動） |
| 8 | `pick_noise` | float (norm) | `0.0..1.0` | `0.36` | linear / sample_accurate | ピック／爪の弦擦過トランジェント量 |
| 9 | `finger_mix` | float (norm) | `0.0..1.0` | `0.0` | linear / sample_accurate | 指弾きブレンド（2 段階「指腹→爪」離弦・コム幅に連動） |
| 10 | `fret_buzz` | float (norm) | `0.0..1.0` | `0.22` | linear / sample_accurate | 強弾き大振幅時のフレット接触ビビり量 |
| 11 | `squeak_level` | float (norm) | `0.0..1.0` | `0.32` | linear / sample_accurate | 巻弦スライド・コードチェンジ離弦時の 2 フォルマント指擦れ音 |
| 12 | `string_damping` | float (norm) | `0.0..1.0` | `0.30` | linear / sample_accurate | 弦全体の減衰速度・高域損失 |
| 13 | `inharmonicity` | float (norm) | `0.0..1.0` | `0.42` | linear / sample_accurate | 弦剛性による倍音非調和性（ハイブリッド分散 APF 係数） |
| 14 | `palm_mute_depth` | float (norm) | `0.0..1.0` | `0.72` | linear / sample_accurate | パームミュート時の減衰・こもり深さ |
| 15 | `pitch_glide` | float (norm) | `0.0..1.0` | `0.38` | linear / sample_accurate | 強アタック直後の張力変動ピッチ沈み込み量 |
| 16 | `sympathetic_level` | float (norm) | `0.0..1.0` | `0.28` | linear / sample_accurate | ブリッジ経由の他弦共鳴レベル |
| 17 | `tuning_drift` | float (cent) | `0.0..15.0` | `1.8` | linear / sample_accurate | 発音ごとの微小音程ゆらぎ最大幅（cent） |
| 18 | `polarization_coupling` | float (norm) | `0.0..1.0` | `0.45` | linear / sample_accurate | 垂直 $y$ / 水平 $x$ 偏波間のエネルギー結合率 |
| 19 | `body_size` | float (norm) | `0.0..1.0` | `0.58` | step / none | ボディサイズ（IR 時間軸ワープ＋A0 / T(1,1) / B1 周波数移動） |
| 20 | `body_mix` | float (norm) | `0.0..1.0` | `0.78` | linear / sample_accurate | ダイレクトサドル音とボディ共鳴 IR のブレンド |
| 21 | `body_air_resonance` | float (norm) | `0.0..1.0` | `0.64` | linear / sample_accurate | Helmholtz A0 空気共鳴ピーキング（$\pm 4.2\,\text{dB}$）＆双方向帰還量 |
| 22 | `body_brightness` | float (norm) | `0.0..1.0` | `0.52` | linear / sample_accurate | $2.1\,\text{kHz}$ ハイシェルフによるボディ明度調整 |
| 23 | `stereo_width` | float (norm) | `0.0..1.0` | `0.56` | linear / sample_accurate | M/S ステレオ幅＋弦別空間パン幅＋ITD スパン＋ルーム広がり |
| 24 | `mic_blend` | float (norm) | `0.0..1.0` | `0.48` | linear / sample_accurate | デュアルマイク配分（0=サウンドホール近接、1=12F 側） |
| 25 | `vibrato_rate` | float (Hz) | `1.0..10.0` | `5.4` | linear / sample_accurate | ビブラート周期（Hz） |
| 26 | `vibrato_depth` | float (cent) | `0.0..80.0` | `22.0` | linear / sample_accurate | ビブラート最大深さ（cent） |
| 27 | `strum_speed` | float (norm) | `0.0..1.0` | `0.50` | linear / sample_accurate | ストローク掃引速度（0=58 ms、0.5=30 ms、1=13 ms @100 BPM） |
| 28 | `strum_tempo_sync` | float (norm) | `0.0..1.0` | `0.70` | linear / sample_accurate | テンポ（BPM）へのストローク速度追従度 |
| 29 | `strum_vel_speed` | float (norm) | `0.0..1.0` | `0.60` | linear / sample_accurate | ベロシティによる掃引速度＆ピッキング位置連動度 |
| 30 | `strum_curve` | float (norm) | `-1.0..1.0` | `0.25` | linear / sample_accurate | 手首の非線形加速カーブ（正=加速、負=減速） |
| 31 | `strum_up_strings` | int | `2..6` | `4` | step / none | アップストロークで主に弾く高音側弦本数 |
| 32 | `strum_humanize` | float (norm) | `0.0..1.0` | `0.35` | linear / sample_accurate | タイミング・ベロシティ・ピッキング位置の揺らぎ |
| 33 | `chord_change_gap` | float (norm) | `0.0..1.0` | `0.40` | linear / sample_accurate | コードチェンジ直前の左手離弦ミュートギャップ |
| 34 | `room_mix` | float (norm) | `0.0..1.0` | `0.35` | linear / sample_accurate | 拡散 ER ＋ 8ch Hadamard FDN ルーム残響ミックス（0=完全ドライ） |
| 35 | `room_size` | float (norm) | `0.0..1.0` | `0.45` | step / none | ルームサイズ（遅延長・RT60 0.19–0.95 s・高域吸音） |
| 36 | `body_wood` | enum (`BodyWood`) | `0`: `rosewood`, `1`: `mahogany` | `rosewood` | step / none | サイド＆バック材切替（専用 128 ms Body IR＋連成調整） |
| 37 | `string_material` | enum (`StringMaterial`) | `0`: `phosphor_bronze`, `1`: `bronze_80_20` | `phosphor_bronze` | step / none | 巻弦素材切替 |

---

## 5. イベント・アーティキュレーション・エクスプレッション仕様

### 5.1 アーティキュレーション（全 15 種）

| ID | Semantic ID | 名称 | 動作仕様 |
| :---: | --- | --- | --- |
| `1` | `normal` | Normal | 標準ピッキング／指弾き |
| `2` | `hammer` | Hammer-On | 発音中弦のレガート上行（旧波形の均一減衰 `0.22x`＋$C^1$ クロスフェードで基音相殺を防止、フレット打撃タップ付加） |
| `3` | `pull` | Pull-Off | 発音中弦のレガート下行（左手弾き出し励振） |
| `4` | `slide` | Slide | $52\,\text{ms}$ 連続スライド（$C^\infty$ フレット通過ディテント $\alpha=0.54$、フレット通過タップ・$1.4\,\text{ms}$ 微小減衰・巻弦摩擦音あり） |
| `5` | `gliss` | Glissando | $85\,\text{ms}$ 広域グリッサンド（軽めのフレットディテント $\alpha=0.36$ ＋摩擦音） |
| `6` | `bend` | Bend | `Pitch Bend` エクスプレッション連動のチョーキング（張力増に伴う明度上昇あり） |
| `7` | `vibrato` | Vibrato | 初期ビブラート深さ `0.75` 付き発音 |
| `8` | `mute` | Mute | $5\,\text{ms}$ の $C^1$ Raised Cosine 高速ハードミュート＋ボディタッチ音 |
| `9` | `palm_mute` | Palm Mute | 強いブリッジ側ダンピング（$T_{60} \times (1 + 14\, p_{\text{pm}})^{-1}$）＋低域パンチ維持＋ボディタップ |
| `10` | `harmonic` | Harmonic | ナチュラル／人工ハーモニクス（対応ノード: `12F`=2 倍音, `7F/19F`=3 倍音, `5F`=4 倍音, `4F/9F`=5 倍音, `3F`=6 倍音、自動 Let Ring） |
| `11` | `dead_note` | Dead Note | 短減衰（$T_{60,y}=36\,\text{ms}, T_{60,x}=44\,\text{ms}$）のパーカッシブなミュート音 |
| `12` | `brush` | Brush | コードブラッシング音（短減衰＋帯域制限された擦過音＋ボディタップ） |
| `13` | `let_ring` | Let Ring | `NoteOff` 後も自然減衰を維持 |
| `14` | `staccato` | Staccato | $65\,\text{ms}$ 経過後に自動ダンピング（$T_{60,y} \le 55\,\text{ms}$）へ移行 |
| `15` | `accent` | Accent | ベロシティ `1.22x` ブースト（上限 `1.15`） |

### 5.2 ノートエクスプレッション ＆ コントローラ

| 種別 | ID | 名称 | 範囲 / 許容値 | 仕様 |
| --- | :---: | --- | --- | --- |
| Numeric Expr | `1` | Pitch Bend | `-24.0..+24.0` semitone | 発音中ノートの連続ベンド（約 $1.4\,\text{ms}$ 平滑化） |
| Numeric Expr | `2` | Pressure | `0.0..1.0` | 発音中ノートの追加ダンピング／ミュート圧力 |
| Numeric Expr | `3` | Timbre (Pick Pos) | `0.0..1.0` | 後続アタックのピッキング位置上書き（`0.05..0.50`） |
| Numeric Expr | `6` | Brightness | `0.0..1.0` | 発音中ノートの高域減衰バランス調整 |
| Numeric Expr | `7` | Vibrato Depth | `0.0..1.0` | 発音中ノートのビブラート深さ（約 $25\,\text{ms}$ 平滑化） |
| One-shot Int | `0x10001` | Guitar String | `0` (=自動), `1..6` | 発音する物理弦の明示指定 |
| One-shot Int | `0x10002` | Guitar Fret | `-1` (=自動), `0..24` | 押弦フレットの明示指定 |
| One-shot Int | `0x10003` | Pick Direction | `0`: `Auto`, `1`: `Down`, `2`: `Up`, `3`: `Finger`, `4`: `Thumb` | ピッキング方向・奏法指定 |
| One-shot Int | `0x10004` | Harmonic Node | `0..19` | ハーモニクス節フレット指定 |
| Controller | `1` | `guitar.palm_mute` | `0.0..1.0` | リアルタイム・パームミュート深さ |
| Controller | `2` | `guitar.let_ring` | `0.0..1.0` (`>=0.5` ON) | サステイン維持（ペダル相当） |
| Controller | `3` | `guitar.damper` | `0.0..1.0` (立上り `>=0.5`) | 全弦一括ハードミュート（$12\,\text{ms}$） |
| Controller | `4` | `guitar.pick_position` | `0.0..1.0` | ピッキング位置オーバーライド（`0.05..0.50`） |

---

## 6. 音響品質・自動検証基準

すべての変更は以下の 2 つの自動検証ゲートを通過することを仕様上の受入条件とする。

1. **物理・音響回帰検証**:
   - ビット決定性・ブロックサイズ不変性（`1` vs `37` vs `128` サンプル完全一致）
   - 全弦・高フレット（0〜15F）音程精度（誤差 `< 2.5 cents`、全音域サブセント追従）
   - 2 乗張力ピッチグライドの $t=0$ 即時ピークからの単調緩和、およびコードチェンジ離弦パフの開放弦ピッチ一致
   - ベロシティと RMS・高域比率の単調増加性
   - 6 弦強奏・再ピッキング・NoteOff・ビブラート切替・ナイロンダンパーでのクリック／チャタリング禁止
   - プルオフ基音維持（$H_1 > 1.2 H_2$）＆休符 300 ms 後の残留ノイズ `< 1.5e-4`
   - 高フレット保持音の偏波うねり爆発禁止（25 ms RMS 窓の最小値からの再上昇 `< +1.5 dB`）
   - Jot 8ch FDN ルームテイルの高域バズ禁止およびステレオ空間無相関性
   - 全アーティキュレーション・全 4 モデル・Rosewood/Mahogany 専用 128 ms IR・Phosphor/80-20 Bronze 弦素材・マルチサンプルレート（`44.1 / 48 / 96 kHz`、96 kHz 低域テイル維持）の正常動作

2. **9 カテゴリ WAV 自動ノイズ監査**（`cargo run --release -p noise-audit`）:

   | # | 監査項目 | 合格基準 |
   | :-: | --- | --- |
   | 1 | ハードクリップ（$|x| \ge 0.995$） | `0` サンプル |
   | 2 | ソフトシーリング飽和（$|x| > 0.85$） | `0` サンプル（`sat85 == 0`） |
   | 3 | DC オフセット（$|\bar{x}|$） | `<= 0.001` |
   | 4 | サブソニックランブル（$< 35\,\text{Hz}$ / RMS） | `<= -20.0 dB` |
   | 5 | 超高域／エイリアシング（$> 10\,\text{kHz}$ / RMS） | `<= -26.0 dB` |
   | 6 | アタック＆Side 鋭利クリック（`d3`） | L/R `<= 0.085`、Side `<= 0.075` |
   | 7 | サステイン中クリック（`sus_d3` / クレスト比） | `sus_d3 <= 0.045`、`crest <= 11.5` |
   | 8 | 局所高域バズ／ビビりバースト（$> 3\,\text{kHz}$ HP） | ピーク `<= 0.24`、サステイン比 `<= 0.42` |
   | 9 | 定常サステイン高域バズ（`d2/RMS`）・位相相関・テイル底 | 中央値 `<= 0.055`、p95 `<= 0.085`、L/R 相関 `>= 0.20`、末尾 0.4 s `<= -42.0 dB` |
