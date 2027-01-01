# 本格物理モデルの評価

プラグインに組み込んだ41音色の、評価の項目、結果、不合格の内容を残す。評価したのは`tests/plugin/sounds.json`に記録した音と同じ計算の音で、日付は2027-01-02である。
基準の正式な定義は[音の検査の設計](sound-checks-design.md)、残る不合格の仕組みの説明は[設計と検討の記録](full-physical-models-design.md)にある。
音や検査を変えたら、検査をかけ直し、この文書の3つの表と結果の詳細を書き換える。

## 1. 評価の項目

| 項目 | 何を見るか | 合格の条件 | 対象 |
| --- | --- | --- | --- |
| ノイズ | 音割れ、直流、35 Hz以下の揺れ、高域のざらつき、クリック、粗さ | `noise-audit`の各基準。楽器の性質による超過は、理由と上限を`exceptions.json`に書いて認める | 全音色の試聴フレーズ |
| 単音の音程 | 1音ずつのずれ、オクターブ違い、周期性 | ±10セント以内。持続音は周期性0.95以上で、音の80%以上が音程を保つ | 全音色の音域。合奏、合唱、オルガンなどは奏者や管を1つずつ |
| 曲中の音程 | 試聴フレーズの中で、単独で鳴る音の音程 | 同上 | 単独で鳴る音がある音色 |
| スラーの音程 | 1オクターブ以内の全スラーの、移った後の音程 | 同上 | 独奏の弦と管、独唱 |
| スラーの落ち込み | つなぎ目の音量の谷 | -10 dB以内 | 同上 |
| スラーの跳ね上がり | つなぎ目の音量の山 | +6 dB以内 | 同上 |
| スラーのクリック | つなぎ目の段差 | 持続部の5倍以内 | 同上 |
| 弾き直し | 音の直後の弾き直し、触れただけの鍵、スラー直後の離鍵 | クリックは持続部の5倍以内。離した音が残らない | 同上 |
| 離鍵のクリック | 鍵を離した瞬間の段差 | 検査の基準以内 | 全音色 |
| 音量の粒 | 隣の音との音量差 | ±6 dB以内 | 全音色 |
| 強弱 | 強く弾くほど大きい | 4段階で単調に増える | 強さで音量が変わる音色 |
| 離鍵後 | 離した後に静かになる | -50 dB以下 | 離鍵で止まる音色 |
| 負荷 | wasmで6音の和音を鳴らす重さ | 同じ方法で測った`acoustic_guitar`以下 | 全音色 |
| 音色、本物らしさ、弾き心地 | 所有者の試聴 | 所有者の承認 | 全音色 |

全音色に共通する結果:

| 項目 | 結果 |
| --- | --- |
| 数値の破綻、全音の発音 | PASS（41音色） |
| 44.1、48、96 kHzでの音程 | PASS（1音ずつ鳴らす音色） |
| 2回の演奏のビット一致 | PASS（41音色） |
| wasmとネイティブのビット一致、SIMD | PASS（15種の音と、製品の41音色） |
| 強く吹くほど明るい（トランペット、トロンボーン、ホルン、チューバ） | PASS |
| 音色、本物らしさ、弾き心地 | NOT RUN（所有者の試聴待ち） |
| 音量（-24 LUFS ±0.5、ピーク-6 dBFS以下） | PASS（製品の41プリセット。音源モデルの既定値でもPASS） |

## 2. 結果

一括検査は41音色のうち23が合格した。負荷は一括検査に含まない。
数は不合格の件数、「—」は対象外、「例外」は理由を書いて認めた超過があることを表す。負荷は6音の和音の重さの、`acoustic_guitar`に対する比で、太字は不合格である。

| 音色 | 一括検査 | ノイズ | 単音の音程 | 曲中の音程 | スラーの音程 | 落ち込み | 跳ね上がり | クリック | 弾き直し | 離鍵のクリック | 音量の粒 | 強弱 | 離鍵後 | 負荷 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| バイオリン（`violin`） | FAIL | PASS | PASS | PASS | FAIL 14 | FAIL 1 | FAIL 1 | PASS | PASS | PASS | PASS | PASS | PASS | 0.24 |
| ビオラ（`viola`） | FAIL | PASS | PASS | PASS | FAIL 1 | PASS | FAIL 13 | PASS | PASS | PASS | PASS | PASS | PASS | 0.23 |
| チェロ（`cello`） | FAIL | PASS（例外） | PASS | PASS | FAIL 32 | PASS | FAIL 23 | PASS | PASS | PASS | PASS | PASS | PASS | 0.22 |
| コントラバス（`contrabass`） | FAIL | PASS（例外） | FAIL 2 | FAIL 1 | FAIL 153 | PASS | FAIL 32 | PASS | PASS | PASS | PASS | PASS | PASS | 0.22 |
| 合奏（`strings_wide`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.73 |
| トレモロ（`tremolo_strings`） | FAIL | PASS | FAIL 75 | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.75 |
| クラリネット（`clarinet`） | FAIL | PASS（例外） | PASS | PASS | PASS | FAIL 3 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.43 |
| オーボエ（`oboe`） | FAIL | FAIL | FAIL 1 | PASS | FAIL 57 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.49 |
| ファゴット（`bassoon`） | FAIL | PASS（例外） | FAIL 2 | PASS | FAIL 1 | FAIL 2 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.51 |
| アルトサックス（`alto_sax`） | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.50 |
| テナーサックス（`tenor_sax`） | FAIL | PASS（例外） | PASS | PASS | FAIL 3 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.49 |
| フルート（`concert_flute`） | FAIL | PASS | PASS | PASS | PASS | FAIL 11 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.28 |
| ピッコロ（`piccolo`） | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.27 |
| リコーダー（`recorder`） | FAIL | PASS | PASS | PASS | FAIL 1 | FAIL 70 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.27 |
| 尺八（`shakuhachi`） | FAIL | PASS | PASS | PASS | PASS | FAIL 24 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.27 |
| パンフルート（`pan_flute`） | FAIL | PASS | PASS | PASS | PASS | PASS | PASS | FAIL 5 | PASS | PASS | PASS | PASS | PASS | 0.27 |
| トランペット（`trumpet`） | FAIL | PASS | PASS | PASS | PASS | FAIL 1 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.28 |
| トロンボーン（`trombone`） | FAIL | PASS | PASS | PASS | PASS | PASS | FAIL 2 | PASS | PASS | PASS | PASS | PASS | PASS | 0.27 |
| ホルン（`french_horn`） | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.26 |
| チューバ（`tuba`） | FAIL | PASS（例外） | PASS | FAIL 1 | PASS | FAIL 5 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.26 |
| ブラス合奏（`brass_pop`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.78 |
| オルガン（`church_organ`） | FAIL | FAIL | PASS | — | — | — | — | — | — | PASS | PASS | — | PASS | 0.76 |
| アコーディオン（`accordion`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.38 |
| ハーモニカ（`harmonica`） | PASS | PASS | PASS | PASS | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.51 |
| ハープ（`harp_glass`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.20 |
| チェンバロ（`harpsichord`） | PASS | PASS | PASS | PASS | — | — | — | — | — | PASS | PASS | — | PASS | 0.33 |
| 琴（`koto`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.20 |
| 三味線（`shamisen`） | PASS | PASS（例外） | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.20 |
| シタール（`sitar`） | FAIL | FAIL | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.21 |
| クラビネット（`clavinet`） | PASS | PASS | PASS | PASS | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.27 |
| ピチカート（`pizzicato_strings`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.49 |
| エレピ（`ep_keys`） | PASS | PASS | PASS | PASS | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.18 |
| チェレスタ（`celesta`） | PASS | PASS（例外） | PASS | PASS | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.22 |
| カリンバ（`kalimba`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.22 |
| オルゴール（`music_box`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.22 |
| マリンバ（`marimba`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.22 |
| シロフォン（`xylophone`） | PASS | PASS（例外） | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.18 |
| ビブラフォン（`vibraphone`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.25 |
| グロッケンシュピール（`glockenspiel`） | PASS | PASS（例外） | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.22 |
| 独唱（`vocal_ah`） | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.31 |
| 合唱（`choir_aah`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.46 |

- スラーは、音域内の全部の組み合わせを、3つの強さと2つの始め方で弾いた。1本のスラーが2つの項目で不合格になることがある。
- トレモロの単音の音程は、奏者4人を1人ずつ、3半音おきに3つの強さで弾いた228音のうちの75音である。
- 負荷は製品の音源と同じ計算を、試作用のモジュールで測った。比べた相手は、製品の`acoustic_guitar`である。音程、圧力、音量、設定を動かし続けたときは、同じように動かした`acoustic_guitar`に対して最大0.70（`brass_pop`）で、41音色とも合格した。測り方は[音の検査の設計](sound-checks-design.md)にある。
- ピチカートは3人の合奏なので、音程は奏者を1人ずつ判定した。

## 3. 不合格の内容

件数は不合格になったスラーの本数である。

| 音色 | スラーの不合格 | ほかの不合格 |
| --- | --- | --- |
| `violin` | 16。C7から下へ移ると+11〜14セントなど | なし |
| `viola` | 14。C♯3へ下りると+6〜7 dB跳ね上がる | なし |
| `cello` | 55。跳ね上がり23、音程32 | なし |
| `contrabass` | 182。跳ね上がり32、音程153（3件は両方） | F1とF♯1を強く弾くと約-14セント。速いスラーのC♯2の周期性が0.83（基準0.95） |
| `tremolo_strings` | — | 奏者1人ずつの音程検査。低い音は、弓を返す間隔に周期が数回しか入らず、濁る |
| `clarinet` | 3。弱いスラーで-10〜-11 dB | なし |
| `oboe` | 57。弱いD♯6とE6で倍音が定まらない | E6を強く吹くと-15セント。音の変わり目に波高率20.5の1か所 |
| `bassoon` | 3。弱くF♯2、G2へ下りると-10〜-11 dB、G♯2→E2が+12セント | G♯2のタンギングで、1オクターブ上が出ることがある |
| `tenor_sax` | 3。C♯4→C♯3が+12〜16セントなど | なし |
| `concert_flute` | 11。1オクターブ下りると-10〜-11 dB | なし |
| `recorder` | 71。1オクターブ前後の跳躍で、多くは-10〜-14 dB | なし |
| `shakuhachi` | 24。1オクターブ下りると-10〜-14 dB | なし |
| `pan_flute` | 5。クリック | なし |
| `trumpet` | 1。F4→E5を0.7で吹くと-12 dB | なし |
| `trombone` | 2。強くB3へ下りると+6 dB | なし |
| `tuba` | 5。多くはC2やE2からE1へ下りるときの-10〜-12 dB | 速いスラーのD♯2の周期性が0.94（基準0.95） |
| `church_organ` | — | 粗さのp95が0.095（基準0.085） |
| `sitar` | — | サワリに強い瞬間が1か所 |

1件ずつの音、強さ、値と、全音色のノイズ検査の実測値は、[結果の詳細](full-physical-models-results.txt)にある。

## 4. 調べ直し方

```bash
python3 tools/check_sounds.py
```

負荷は`experiments/instrument-models`で`node load.mjs`を動かして測る。
