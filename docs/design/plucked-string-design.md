# 撥弦楽器の設計

`plucked-string-core`と、それを使う9つの楽器のcrateについて、分担、固定メモリ、SIMD、キャッシュ、生成ツールの設計を記述する。

> 楽器ごとの仕様は[ドキュメント目次](../README.md)から、弦の計算方式を選んだ理由は[弦の計算方式](string-method.md)から探せる。§2から後の数値は、アコースティックギターのものである。

このコードと文書は、soraoto_dsp_guitar_physのcommit `5709599cc0cab670b44294ee670acdab89d50e45`から移した。以後の開発はこのリポジトリで行う。

---

## 1. crateの構成と責務分離

```mermaid
flowchart TD
    DATA["acoustic-guitar-core/profiles.json"] --> GEN["tools/generate_acoustic_guitar.py"]
    GEN --> AG["acoustic-guitar-core"]
    PARTS["plucked-string-core\n(弦、胴、ピックアップ、奏法の部品)"] --> AG
    PARTS --> REST["electric-guitar-core / electric-bass-core / acoustic-bass-core / upright-bass-core\nukulele-core / mandolin-core / twelve-string-core / banjo-core"]
    AG --> SAG["soraoto-synth-acoustic-guitar"]
    REST --> SF["soraoto-synth-fretted"]
    SAG --> PLUGIN["soraoto-synth"]
    SF --> PLUGIN
    AG --> DEMO["tools/instrument-demos\n(試聴用のWAV)"]
    REST --> DEMO
```

| クレート / ディレクトリ | 環境 | 責務 |
| --- | --- | --- |
| `crates/plucked-string-core` | `#![no_std]` | 撥弦楽器に共通の部品（`FrettedString`, `PhysicalString`, `BodyConvolver`, `BridgeCoupling`, `OutputLeveler`, `Shelf`, `StringAllocator`, `strum`, `StringPlayer`, `Course`, `PickupSet`, `PickupCircuit`, `BodyModes`, `SoundBox`, `SoundBoard`, `DrumHead`, `PlayEvent`, `math`, `simd`）と、弦・励振・ブリッジのプロファイルの型。楽器固有の値や IR は持たない |
| `crates/acoustic-guitar-core` | `#![no_std]` | ABI 非依存の 6 弦アコースティックギター（`GuitarEngine`）。機種のプロファイルと Body IR を持ち、共通の部品を組み合わせる |
| `crates/electric-guitar-core` | `#![no_std]` | ABI 非依存のエレキギター（`ElectricGuitarEngine`）。弦からジャックまでを計算する。仕様は [エレキギター仕様書](../specs/electric-guitar-spec.md) |
| `crates/electric-bass-core` | `#![no_std]` | ABI 非依存のエレキベース（`ElectricBassEngine`）。弦からジャックまでを計算する。仕様は [エレキベース仕様書](../specs/electric-bass-spec.md) |
| `crates/acoustic-bass-core` | `#![no_std]` | ABI 非依存のフレット付きアコースティックベース（`AcousticBassEngine`）。弦と胴を同時に解き、左右の音を出す。仕様は [アコースティックベース仕様書](../specs/acoustic-bass-spec.md) |
| `crates/upright-bass-core` | `#![no_std]` | ABI 非依存のピチカートのウッドベース（`UprightBassEngine`）。弦、傾く駒、胴を同時に解き、左右の音を出す。仕様は [ウッドベース仕様書](../specs/upright-bass-spec.md) |
| `crates/ukulele-core` | `#![no_std]` | ABI 非依存のウクレレ（`UkuleleEngine`）。弦の値を太さと材料から求め、弦と胴を同時に解き、左右の音を出す。仕様は [ウクレレ仕様書](../specs/ukulele-spec.md) |
| `crates/mandolin-core` | `#![no_std]` | ABI 非依存のマンドリン（`MandolinEngine`）。複弦 4 組と胴を同時に解き、左右の音を出す。仕様は [マンドリン仕様書](../specs/mandolin-spec.md) |
| `crates/twelve-string-core` | `#![no_std]` | ABI 非依存の 12 弦ギター（`TwelveStringEngine`）。オクターブと同音の複弦 6 組と胴を同時に解き、左右の音を出す。仕様は [12弦ギター仕様書](../specs/twelve-string-spec.md) |
| `crates/banjo-core` | `#![no_std]` | ABI 非依存のバンジョー（`BanjoEngine`）。弦、駒、張った膜を同時に解き、左右の音を出す。仕様は [バンジョー仕様書](../specs/banjo-spec.md) |
| `tools/instrument-demos` | `std` | 楽器を直接鳴らし、48 kHz 16-bit（TPDF ディザ付き）ステレオ WAV を書き出す。`.guitardsl` の曲も鳴らせる |
| `tools/generate_acoustic_guitar.py` | Python 3 | プロファイルと 8 本の 6144-tap Body IR を Rust のソースにする。`tools/analyze_samples.py` は WAV を 9 項目で監査する |

- **`acoustic-guitar-core` の完全 ABI 非依存性**: 入力イベントは純粋な Rust Enum（`PlayEvent`）で抽象化されており、プラグインとデモのどちらも同一のビット決定論的 DSP を駆動できる。
- **共通の部品は 1 つのクレートにまとめる**: 部品どうしの結合が強く、別々に公開する相手もいないため、部品ごとにはクレートを分けず、モジュールで分ける。クレートを分けるのは楽器ごとである。
- **弦のモデルは 2 つある**: アコースティックギターは `PhysicalString`、ほかの8つの楽器は `FrettedString` を使う。選んだ理由は [弦の計算方式](string-method.md) を参照。
- **胴のモデルは 2 つある**: アコースティックギターは IR を畳み込む `BodyConvolver`、`FrettedString` を使うアコースティック楽器は振動モードの `SoundBoard` を使う。後者は箱の寸法から値を作り、弦と同じサンプルの中で解く。`SoundBoard`のモードは、木の箱なら`SoundBox`、張った膜なら`DrumHead`が作る。
- **奏法は力と接触で作る**: `FrettedString` を使う楽器は `StringPlayer` で弾く。奏法ごとの音の加工は持たず、弦を引く力、触れる指、長さと張力の変化に置き換える。
- **複弦は弦を1本ずつ解く**: 一緒に押さえて弾く弦は`Course`にまとめ、同じ駒につなぐ。うなりと2段階の減衰は、弦と胴の結合から生まれる。
- **イベントは全楽器で同じ**: `PlayEvent` を使う。
- **弦の数と調弦は楽器が決める**: `StringAllocator`・`strum`・`BridgeCoupling` は弦の数を型引数に取る。調弦は高さの順に並んでいなくてもよい。
- **SIMD は `F32x4` で書く**: サンプルごと、ブロックごとの計算は、可能な限り 4 要素の `F32x4` で書く。WASM では `simd128`、それ以外では同じ結果になる配列演算になる。
- **完全 `#![no_std]`・ヒープ確保ゼロ**: 遅延線・FFT バッファ・周波数遅延線・FDN・パラメータ配列はすべて固定長配列として静的確保され、オーディオコールバック上の動的メモリ確保（`alloc`）は一切存在しない。

---

### 1.1 プラグインからの利用

エレキギターからバンジョーまでの8つの音源は、共通の trait `plucked_string_core::instrument::Instrument` を実装する。番号によるパラメータの設定、イベント、処理、指板の形 (`Fretboard`) を、楽器の種類によらず同じ形で扱える。

- 音源の状態は 73〜411 KB ある。スタックの小さいホストでは、`new` でなく `init` を使い、呼び出し側のメモリに直接作る。どちらも同じ音になる。
- `reset` は、乱数、待機中の弦の音程、調律の途中の値も最初に戻す。同じ曲は、`reset` の後も同じビット列になる。
- まだ弾いていない弦も、駒を通して共鳴する。その音程は、カポと複弦のオクターブを反映した開放弦の音程である。

## 2. 固定メモリとブロックサイズ

### 2.1 メモリの内訳

- **`GuitarEngine` 内の主要固定バッファ**:

| モジュール | バッファ | 要素数 / 型 | 用途・設計根拠 |
| --- | --- | --- | --- |
| `PhysicalString` × 6 | `ring_y`, `ring_x` | `4096 + 4` × `f32` | 96 kHz で低音 D2 (73.4 Hz ≈ 1308 samples) を余裕収容。末尾 `+4` ミラーにより `v128_load` 1 回で 4 点ラグランジュ補間をラップ分岐なし実行 |
| `PhysicalString` × 6 | `comb_buf` | `1024` × `f32` | ピッキング位置コムおよびハーモニクス強化コム用遅延線 |
| `BodyConvolver` | `h0_rev_l/r`, `hist` | `128` / `256` × `f32` | Partition 0 直接 FIR 用。2 倍長リング `hist[256]` によりラップ分岐ゼロの連続 SIMD ドット積を実現 |
| `BodyConvolver` | `ir_re/im_l/r`, `fdl_re/im` | `47 × 129` × `f32` | 6144-tap IR の Partition 1..47（256 点 FFT のエルミート対称 129 ビン）周波数遅延線 |
| `BodyConvolver` | `diff1..3_l/r` | `384 / 640 / 896` × `f32` | 3 段 Schroeder ディフューザ（48 / 96 kHz 両対応） |
| `BodyConvolver` | `er_buf_l/r` | `2048` × `f32` | 拡散後 4 タップブース ER 遅延線（最大 42.6 ms @ 48 kHz） |
| `BodyConvolver` | `fdn_buf` | `8 × 2560` × `f32` | 変調 8ch Hadamard FDN 遅延線（最大 53 ms @ 48 kHz / 26.6 ms @ 96 kHz） |
| `BodyConvolver` | `itd_buf_l/r` | `64` × `f32` | $>260\,\text{Hz}$ デュアルマイク ITD（最大 1.33 ms @ 48 kHz） |
| 静的 ROM (`generated_body_irs.rs`) | `BODY_IR_*` × 8 | `8 × 2 × 6144` × `i16` | 全 4 モデル × Rosewood / Mahogany 専用 IR（計 約 192 KiB）。切替時の実行時 RAM 増加ゼロ |

### 2.2 ブロックサイズ不変性

`BodyConvolver` の 128 サンプル分割畳み込みは内部カウンタ `block_pos` で独立管理されるため、ホストのブロックサイズ（`1` / `37` / `128` / `512` 等）にかかわらず **ビット完全一致（Block-Size Invariance）** を保証する。

---

## 3. WASM `simd128` 最適化とリアルタイム性能設計

### 3.1 分岐なし SIMD 数学近似 (`crates/plucked-string-core/src/math.rs`)

外部クレート・ホストインポートゼロのまま `core::arch::wasm32` で 4 レーン並列の高速数学関数を実装している。

| 関数 | アルゴリズム | 精度・特徴 |
| --- | --- | --- |
| `sin_f32x4` / `cos_f32x4` | `f32x4_nearest` レンジリダクション + ビットマスク象限折り返し + 7 次ミニマックス多項式 | スカラー `sin_f32` との誤差 $\sim 10^{-6}$、完全分岐なし |
| `exp2_f32x4` / `exp_f32x4` | `f32x4_floor` 整数・小数分離 + 6 次ミニマックス多項式 + IEEE-754 指数部シフト | オーディオ帯域で誤差 $< 2 \times 10^{-7}$、完全分岐なし |
| `sanitize_f32x4` | 指数部 `0x7f80_0000` マスク比較 + `v128_andnot` | 3 命令で 4 レーン同時に NaN / Inf を 0 化 |
| `clamp_f32x4` | `f32x4_pmin(hi, f32x4_pmax(lo, x))` | 2 命令、`NaN` は `lo` へ安全マップ |
| スカラー `ln_f32` / `atan_f32` | 仮数正規化 / 9 次ミニマックス多項式 | `log` スケール展開・分散 APF 位相遅延計算用（誤差 $< 10^{-5}$） |

### 3.2 モジュール別 `simd128` ベクトル化設計

| 処理箇所 | SIMD 実装方式 | 効果 |
| --- | --- | --- |
| **6 弦ビブラート LFO** (`lib.rs`) | `GuitarEngine::process_block` で 6 弦分の位相を収集し `sin_f32x4` を 1〜2 回で一括計算 | 全弦ビブラート時の LFO 追加コストを実質ゼロ化 |
| **ラグランジュ 3 次分数遅延** (`string_wg.rs`) | `read_lagrange3_dual` で $y/x$ の `f32x4_floor` を並列実行し、ミラー領域付きリングから連続 4 点を単一 `v128_load` で取得・内積 | 毎サンプルのラップ分岐と個別ロードを排除 |
| **弦ループフィルタ群** (`string_wg.rs`) | 2 段 LPF・対称 3 タップ摩擦 FIR・1 次 APF×2・2 次 APF を $y/x$ 2 レーン並列実行 | 偏波 2 系統の命令数を半減 |
| **Partition 0 FIR** (`body_convolver.rs`) | `dot128_stereo`: 2× アンロール `v128_load`（8 サンプル／反復）で L/R 同時積和 + 2 段シャッフル水平加算 | ゼロレイテンシ直達部（128 タップ × 2ch）を 32 FMA/ch で完了 |
| **256 点 Radix-2 FFT** (`body_convolver.rs`) | 事前配置のステージ別連続ツイストルテーブル（`tw_stage_cos/sin`）を用い、`len = 8..=256` の全 6 ステージを 4 バタフライ同時 `f32x4` 化 | 128 サンプル毎の FFT / IFFT コストを大幅削減 |
| **FDL 複素積和** (`body_convolver.rs`) | 47 パーティション × 129 ビン × L/R を 4 ビン同時 `f32x4` 複素積和し、IFFT 結果を `sanitize_f32x4` で書き出し | 128 ms 長尺 IR の周波数領域演算を高速化 |
| **8ch 変調 Hadamard FDN** (`body_convolver.rs`) | 8ch を 2 グループ×4 レーンの `f32x4` で位相更新・`sin_f32x4` LFO・線形補間・吸音 LPF・`hadamard4_unnorm` × 2 + 最終バタフライ | 8×8 直交行列混合を乗算ゼロの SIMD バタフライで完結 |
| **ボディ後段フィルタ群** (`body_convolver.rs`) | Air Biquad・High-Shelf・FDN HPF/LPF・3 段ディフューザ・DC ブロッカを L/R ペア SIMD 化 | ステレオ後処理のスカラ冗長演算を削減 |

---

## 4. インクリメンタルキャッシュ・パラメータ分離・決定性設計

### 4.1 ホットパス定数キャッシュ（ブロック長不変の維持）

`process_sample_inner` 内の毎サンプル超越関数（`exp2`, `exp`, `atan`, `cos`, `sin`）と除算を削減するため、**ブロック長に一切依存しない値一致ベース**のキャッシュを採用している。

- **`prepare()` 事前計算**: サンプルレート依存の全 1 次 LPF・エンベロープ時定数・フレットビビり 2 極共振器・2 次分散 APF 極余弦・ファントム倍音 BPF を初期化時に確定。
- **ピッチ／連成キャッシュ (`cached_pitch`, `cached_body_modes`)**: 合計ピッチとボディ 3 モード周波数が一致する定常区間では `f0_y`, `period_y`, `pitch_hf_scale`, `body_couple` を再利用。
- **減衰・位相遅延キャッシュ (`cached_tf_y/x`, `cached_hf_stage_y/x`, `cached_disp_c/f0`)**: 定常サステイン中の $g_{y/x}$・$\tau_{\text{lp}}$・$\tau_{\text{disp}}$ 再計算をスキップ（`disp_f0` は $\pm 0.25\,\text{Hz}$ 以内で再利用）。
- **squeak 共振器 2 次テイラー近似**: 基準 2 フォルマントの $\cos w, \sin w$ をキャッシュし、スライド中の周波数スイープは乗算のみの 2 次テイラー近似で更新（毎サンプル三角関数ゼロ）。

### 4.2 重処理パラメータと軽量オートメーションパラメータの分離

| フラグ | 対象パラメータ | 再計算範囲 | スムージング |
| --- | --- | --- | --- |
| `body_dirty` | `guitar_model`, `body_wood`, `body_size`, `room_size` | 6144-tap IR ロード／sinc リサンプリング／FFT 再パーティション、FDN 遅延長、双方向 A0/T(1,1) 共振器 | 切替時即反映（`automation: none`） |
| `body_air_dirty` | `body_air_resonance` | A0 ピーキング・バイカッド係数および双方向 A0/T(1,1) 帰還ゲインのみ更新（IR / FDN 非再構築） | 係数即時更新 |
| `body_fast_dirty` | `body_mix`, `body_brightness`, `stereo_width`, `mic_blend`, `room_mix` | `BodyConvolver::set_fast_params()` のみ（FFT / Biquad / FDN 再構築ゼロ） | 45 Hz（約 $3.5\,\text{ms}$）1 次 LPF で毎サンプル補間しジッパーノイズを完全排除 |

### 4.3 ゼロチャタリング自動スリープと決定性

- **ウェイク／スリープヒステリシス**: `PhysicalString` はノート発音または共鳴入力で `has_energy = true` になった後、励振・弦振幅・エンベロープ・$C^1$ クロスフェードテール・squeak・離弦パフのすべてが `-110 dB` 未満で `120 ms` 連続静寂になるまで処理を維持し、その後ウェーブガイドを一括ゼロクリアしてスリープする。これによりゼロクロス付近でのゲートチャタリングとミュート後の残留ゴーストを防止する。 指擦れ音は、聴こえない大きさまで減衰したとき、または `squeak_level` で切られているときに `squeak_env` を 0 にするため、弦の休止を妨げない。
- **別のプラグインへの組み込み**: `PhysicalString::init` と `BodyConvolver::init` は、`new` と同じ状態を静的メモリの上に直接作る。スタックの小さい Wasm でも、大きな構造体をスタックへ複製せずに使える。`Articulation::Normal` を 0 にしてあり、ゼロで埋めたメモリはそのまま有効な値である。
- **完全決定性 PRNG**: すべてのノイズ・ヒューマナイズ・微細ピッチ揺らぎは固定シード初期化の Xorshift64* (`math::Rng`) を使用し、`reset` で完全に再現可能である。

---

## 5. 生成ツール

`python3 tools/generate_acoustic_guitar.py`は、`crates/acoustic-guitar-core/`の`src/generated_profiles.rs`と`src/generated_body_irs.rs`を書く。何度実行しても、同じバイト列になる。

- **プロファイル**: 4機種の弦、励振、駒、胴の値は`crates/acoustic-guitar-core/profiles.json`が正である。生成したファイルは直接直さない。
- **Body IR**: 8 本(6144 samples × L/R × `i16`)を、固定シードで計算して作る。録音は使わない。

ほかの8つの楽器は、寸法や材料の値をそれぞれの`src/profile.rs`に直接書く。
