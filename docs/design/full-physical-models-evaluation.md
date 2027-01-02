# 本格物理モデルの評価

プラグインに組み込んだ45音色の、評価の項目、結果、不合格の内容を残す。評価したのは`tests/plugin/sounds.json`に記録した音と同じ計算の音で、日付は2027-01-02である。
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
| 数値の破綻、全音の発音 | PASS（45音色） |
| 44.1、48、96 kHzでの音程 | PASS（1音ずつ鳴らす音色） |
| 2回の演奏のビット一致 | PASS（45音色） |
| wasmとネイティブのビット一致、SIMD | PASS（15種の音と、製品の45音色） |
| 強く吹くほど明るい（トランペット、トロンボーン、ホルン、チューバ） | PASS |
| 音色、本物らしさ、弾き心地 | PASS（所有者が2027-01-02に全41音色を「問題なし」と判定。音源は`f71540f`）。後から足した`sax_warm`、`flute_air`、`ep_bell`、`choir_ooh`も同日に「問題なし」と判定。その後に設定を直した18の鍵（クラリネット81、82、87、88、テナーサックス74、75、オーボエ61、62、83〜88、ファゴット40、41、69、71）も、同日に「問題なし」と判定（音源は`2a3c43b`）。その後に設定を直した7つの鍵（クラリネット87、89、テナーサックス44、75、オーボエ82、88、ファゴット44）も、同日に「問題なし」と判定（音源は`07df9ab`）。その後に設定を直した6つの鍵（オーボエ58、60、ファゴット40、44、56、68。48 kHzで変わったのはファゴット56だけ）、リードの曲げ、推奨音域の外のリードの音（オーボエのG3とクラリネットのB2）も、同日に「問題なし」と判定（音源は`7b693b4`）。その後に設定を直した8つの鍵（テナーサックス44、45、46、アルトサックス49、オーボエ60、88、ファゴット55、68）と、テナーサックスとファゴットの曲げた状態で始まる音も、同日に「問題なし」と判定（音源は`b69967a`）。その後に設定を直した8つの鍵（テナーサックス46、53、61、62、アルトサックス54、62、ファゴット48、51）と、テナーサックス、クラリネット、トランペット、トロンボーンのしゃくり上げも、2027-01-03に「問題なし」と判定（音源は`14bbe25`）。その後に設定を直した2つの鍵（テナーサックス46、63）も、同日に「問題なし」と判定（音源は`8f4ee26`）。ファゴットの推奨音域より下の音と、強さ0.1より弱い木管の音は、試聴していない |
| 音量（-24 LUFS ±0.5、ピーク-6 dBFS以下） | PASS（製品の全103プリセット。音源モデルの既定値でもPASS） |

### 1.1 演奏への耐性

製品の音源を、あらゆる弾き方と設定で鳴らして調べる軸である。独立レビューで測ったもののうち、今後も壊れうるものは、ここに加えて試験として残す。
試験は`crates/instruments/src/tests.rs`にあり、`cargo test -p soraoto-synth-instruments`で動く。1つでも外れれば試験が不合格になる。

| 項目 | 何を見るか | 合格の条件 | 対象 | 試験 |
| --- | --- | --- | --- | --- |
| 音の発散 | 単音、和音、スラー、短い音、音程の曲げ、圧力、音量、ペダル、設定を、16〜192 kHzの10種のサンプルレートで無作為に混ぜる | 振幅が40を超えない | 全音色、4通りずつ | `nothing_played_runs_away_or_stays` |
| 音の残り | 上の演奏の後で、全部の鍵を離す | 30秒以内に止まる。ダンパーのない音板は、振幅0.01より小さくなればよい | 同上 | 同上 |
| 弦の波の増幅 | 弓の弦の波を、1〜5サンプルの長さの道に通す。高い音や低い計算レートで短くなる | どの高さの音も、入れたときより大きくならない | 弓の弦 | `no_way_makes_a_wave_louder` |
| リードの止まり | 44.1〜192 kHzの6通りで、13の鍵を離す | 2秒後に計算も止まる | アコーディオン、ハーモニカ | `reeds_come_to_rest_at_every_rate` |
| 極端な曲げ | 全部の鍵を、上下に大きく曲げる | 発散しない | 全音色 | `no_bend_makes_the_sound_run_away` |
| 処理の区切り | 無作為の演奏を、7、33、100、512サンプルに区切って計算する。設定をちょうど0にすることも混ぜる | 128サンプルの区切りとビットまで同じ | 全音色、それぞれ10種のうち4つのサンプルレート | `nothing_played_runs_away_or_stays`、`plays_the_same_after_a_reset_and_in_any_blocks` |
| サンプルレートごとの音程 | 32〜192 kHzの10通りで、代表の1音を鳴らす | 単音の音程と同じ基準 | 単独の音程がある音色。ピチカートと合奏は一括検査で見る | `every_instrument_is_in_tune_at_every_rate`、`keeps_its_pitch_at_odd_rates` |
| 息の音の量 | 推奨音域の両端の音を、息の音を8倍にして弱く吹く | 単音の音程と同じ基準。音程の差が5セント以内 | 木管の10種、5音ずつ | `more_breath_does_not_bend_a_note` |
| 息の強さごとの鳴り出し | 推奨音域の全部の鍵を、44.1と48 kHzで、強さ0.03、0.1、0.2、0.3、1.0で吹く。0.1と0.2では、息を変えて4回ずつ吹く | 単音の音程と同じ基準。強さ0.3以下では、音量がその楽器の中央値より10 dBを超えて小さくならない | 木管の10種、金管の4種 | `every_strength_of_breath_speaks` |
| 伸ばした音の音程 | 推奨音域の全部の鍵を、44.1と48 kHzで、強さ0.1、0.3、0.5、0.7、1.0で3秒伸ばす | 0.5秒後から終わりまで、0.5秒ごとの5か所の全部で、単音の音程と同じ基準 | 木管の10種、金管の4種 | `a_held_note_keeps_its_pitch` |
| 曲げの着地と戻り | 推奨音域の全部の鍵を、44.1と48 kHzで、強さ0.1、0.3、0.6で上下に全音、0.3で上下に半音、曲げて戻す | 曲げた先と戻った後が、単音の音程と同じ基準。曲げた先が推奨音域の外なら、戻りだけを見る | 木管の10種、金管の4種 | `a_bend_arrives_and_comes_back` |
| 推奨音域の外の曲げ | 音域の12半音下から5半音上までの外側の鍵を、48 kHzで、強さ0.3、0.6、1.0で、上下に全音曲げる | 曲げる前の音が消えない（-40 dB以上）。曲げない音からの動きの誤差が10セント以内。周期性と正しい高さの割合は、単音の音程と同じ基準。10 dBを超えて小さくならない | 木管の10種、金管の4種 | `a_bend_moves_notes_beyond_the_range` |
| 曲げた状態で始まる音 | 推奨音域の両端の3鍵ずつを、44.1と48 kHzで、強さ0.3と1.0で、上下に全音、5半音下、1オクターブ下に曲げた状態で吹き始め、約1秒後に戻す。0.2秒空けて、息を変えて3回吹く。リードの5種は、強さ0.4と7半音下も加え、全部の鍵を、強さ0.3と0.4で2回ずつ、7半音下からは強さ0.5でも吹く（両端の外の1オクターブ下は48 kHzの強さ0.3だけ） | 曲げた高さでも戻った後でも、単音の音程と同じ基準。音が消えない（-40 dB以上）。既知の不合格は試験の中の一覧（`FAR`）に13件あり、それより大きく外れても、外れなくなっても、試験は不合格になる | 木管の10種、金管の4種 | `a_note_that_begins_bent_speaks` |
| しゃくり上げ | 推奨音域の全部の鍵を、44.1と48 kHzで、強さ0.4、0.7、0.9で、全音下と5半音下から吹き始め、すぐに0.05、0.1、0.3秒で元の高さへ上げる。始まりの高さが推奨音域に入るものだけ | 上がりきって0.4秒後に、単音の音程と同じ基準 | 木管の10種、金管の4種 | `a_scoop_arrives` |
| 硬さの端での音量の粒 | `chromatic_percussion_hardness`を最小、1、最大にして、推奨音域の全部の鍵を2つの強さで打つ | 隣の鍵との差が6 dB以内。中央値より10 dBを超えて小さい鍵がない | 音板の8種 | `hardness_keeps_the_keys_even` |
| 曲げのクリック | 音程を5 msごとに±1半音の範囲で動かし続ける | 最大の4階差分が、曲げないときの5倍より小さい | 音板以外 | `a_bend_does_not_click` |
| 設定の切り替えのクリック | 音を伸ばしたまま、ストップ、母音、ビブラートを端から端まで一度に切り替える。0と、44.1、48、96 kHzを含む | 最大の4階差分が、切り替えの前後の大きい方の5倍以内。音の-40 dBより小さい段差は数えない | はじく弦以外（はじく弦には切り替える設定がない） | `a_setting_does_not_click` |
| 長く伸ばした音 | 1つの音を60秒伸ばし、2秒後、30秒後、60秒後を比べる | 音量の差が1.5 dB、音程の差が5セント、ビブラートの速さの差が毎秒0.35回より小さい。揺れの深さは0.67〜1.5倍。3セントと0.1 dBより小さい揺れはビブラートとみなさないが、後からその1.5倍を超えて揺れ始めれば不合格。奏者が複数の音色は音量だけを見る | 弓の弦、管、オルガン、リード、声 | `a_long_note_stays_as_it_is`。見つけられることは`a_change_of_a_long_note_is_noticed`が確かめる |
| 曲げの持ち越し | 曲げた後の、同じ鍵の次の音とスラーの後の音 | 前の曲げが残らない | 全音色 | `a_bend_stays_with_its_note` |
| 多くの鍵のスラーの戻り | 4つの鍵を重ね、途中の鍵も離しながら戻る | 単音の音程と同じ基準。最後に止まる | 独奏の弦、管、独唱 | `slurs_go_back_through_many_keys` |
| スラーの戻りの表情 | 戻った音の音量と曲げ | 元の値に戻る | 同上 | `a_slur_back_finds_the_volume_and_the_bend_again` |
| 新しい音での音量の跳び | 鳴っている音に、音量の違う音を重ねる | 鳴っている音が急に変わらない | 全音色 | `a_new_note_does_not_make_the_volume_jump` |
| 同時発音数 | 仕様の数だけ音を重ねる。超えた音は消えていく | 仕様の数まで全部残る。消えるときに段差がない | はじく弦 | `plucked_strings_hold_as_many_notes_as_they_should`、`a_string_whose_place_is_needed_fades` |
| 席を奪った音 | 消えかけの音に代わって鳴る音 | 音量が欠けない | 全音色 | `a_note_is_whole_after_a_stolen_seat` |
| 管4本の同時計算 | 発音、スラー、離鍵、曲げを、最も高い鍵も含めて無作為に混ぜる | 1本ずつの計算とビットまで同じ | 管楽器、オルガン | `four_winds_are_as_one` |
| ありえない入力 | 有限でない値、範囲外の鍵と強さ | 止まらず、有限の音を出す | 全音色 | `survives_impossible_notes` |
| スタック | 1回の処理で使う量 | 64 KBに収まる | 全音色 | `needs_little_stack` |

## 2. 結果

一括検査は45音色のうち25が合格した。負荷は一括検査に含まない。`sax_warm`、`flute_air`、`ep_bell`、`choir_ooh`の負荷は測っておらず、同じ計算をする元の音色の値を載せた。
数は不合格の件数、「—」は対象外、「例外」は理由を書いて認めた超過があることを表す。負荷は6音の和音の重さの、`acoustic_guitar`に対する比で、太字は不合格である。

| 音色 | 一括検査 | ノイズ | 単音の音程 | 曲中の音程 | スラーの音程 | 落ち込み | 跳ね上がり | クリック | 弾き直し | 離鍵のクリック | 音量の粒 | 強弱 | 離鍵後 | 負荷 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| バイオリン（`violin`） | FAIL | PASS | PASS | PASS | FAIL 14 | FAIL 1 | FAIL 1 | PASS | PASS | PASS | PASS | PASS | PASS | 0.26 |
| ビオラ（`viola`） | FAIL | PASS | PASS | PASS | FAIL 1 | PASS | FAIL 13 | PASS | PASS | PASS | PASS | PASS | PASS | 0.25 |
| チェロ（`cello`） | FAIL | PASS（例外） | PASS | PASS | FAIL 32 | PASS | FAIL 23 | PASS | PASS | PASS | PASS | PASS | PASS | 0.25 |
| コントラバス（`contrabass`） | FAIL | PASS（例外） | FAIL 2 | FAIL 1 | FAIL 153 | PASS | FAIL 32 | PASS | PASS | PASS | PASS | PASS | PASS | 0.25 |
| 合奏（`strings_wide`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.85 |
| トレモロ（`tremolo_strings`） | FAIL | PASS | FAIL 75 | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.87 |
| クラリネット（`clarinet`） | FAIL | PASS（例外） | PASS | PASS | PASS | FAIL 3 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.48 |
| オーボエ（`oboe`） | FAIL | FAIL | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.54 |
| ファゴット（`bassoon`） | FAIL | PASS（例外） | PASS | PASS | FAIL 1 | FAIL 2 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.58 |
| アルトサックス（`alto_sax`） | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.56 |
| テナーサックス（`tenor_sax`） | FAIL | PASS（例外） | PASS | PASS | FAIL 4 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.55 |
| 温かいサックス（`sax_warm`） | FAIL | PASS | PASS | PASS | FAIL 4 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.55 |
| フルート（`concert_flute`） | FAIL | PASS | PASS | PASS | PASS | FAIL 11 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.32 |
| 息っぽいフルート（`flute_air`） | FAIL | PASS | PASS | PASS | PASS | FAIL 11 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.32 |
| ピッコロ（`piccolo`） | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.32 |
| リコーダー（`recorder`） | FAIL | PASS | PASS | PASS | FAIL 1 | FAIL 70 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.32 |
| 尺八（`shakuhachi`） | FAIL | PASS | PASS | PASS | PASS | FAIL 24 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.32 |
| パンフルート（`pan_flute`） | FAIL | PASS | PASS | PASS | PASS | PASS | PASS | FAIL 5 | PASS | PASS | PASS | PASS | PASS | 0.32 |
| トランペット（`trumpet`） | FAIL | PASS | PASS | PASS | PASS | FAIL 1 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.31 |
| トロンボーン（`trombone`） | FAIL | PASS | PASS | PASS | PASS | PASS | FAIL 2 | PASS | PASS | PASS | PASS | PASS | PASS | 0.31 |
| ホルン（`french_horn`） | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.29 |
| チューバ（`tuba`） | FAIL | PASS（例外） | PASS | FAIL 1 | PASS | FAIL 5 | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.30 |
| ブラス合奏（`brass_pop`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.88 |
| オルガン（`church_organ`） | FAIL | FAIL | PASS | — | — | — | — | — | — | PASS | PASS | — | PASS | 0.89 |
| アコーディオン（`accordion`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.57 |
| ハーモニカ（`harmonica`） | PASS | PASS | PASS | PASS | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.58 |
| ハープ（`harp_glass`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.21 |
| チェンバロ（`harpsichord`） | PASS | PASS | PASS | PASS | — | — | — | — | — | PASS | PASS | — | PASS | 0.35 |
| 琴（`koto`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.21 |
| 三味線（`shamisen`） | PASS | PASS（例外） | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.21 |
| シタール（`sitar`） | FAIL | FAIL | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.22 |
| クラビネット（`clavinet`） | PASS | PASS | PASS | PASS | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.29 |
| ピチカート（`pizzicato_strings`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.53 |
| エレピ（`ep_keys`） | PASS | PASS | PASS | PASS | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.20 |
| 鐘の響きのエレピ（`ep_bell`） | PASS | PASS | PASS | PASS | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.20 |
| チェレスタ（`celesta`） | PASS | PASS（例外） | PASS | PASS | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.24 |
| カリンバ（`kalimba`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.24 |
| オルゴール（`music_box`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.24 |
| マリンバ（`marimba`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.24 |
| シロフォン（`xylophone`） | PASS | PASS（例外） | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.17 |
| ビブラフォン（`vibraphone`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.27 |
| グロッケンシュピール（`glockenspiel`） | PASS | PASS（例外） | PASS | — | — | — | — | — | — | PASS | PASS | PASS | — | 0.24 |
| 独唱（`vocal_ah`） | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | PASS | 0.36 |
| 合唱（`choir_aah`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.53 |
| 合唱のウー（`choir_ooh`） | PASS | PASS | PASS | — | — | — | — | — | — | PASS | PASS | PASS | PASS | 0.53 |

- スラーは、音域内の全部の組み合わせを、3つの強さと2つの始め方で弾いた。1本のスラーが2つの項目で不合格になることがある。
- トレモロの単音の音程は、奏者4人を1人ずつ、3半音おきに3つの強さで弾いた228音のうちの75音である。
- 負荷は製品の音源と同じ計算を、試作用のモジュールで測った。比べた相手は、製品の`acoustic_guitar`である。音程、圧力、音量を動かし続けたときは、同じように動かした`acoustic_guitar`に対して最大0.73（`church_organ`）で、測った41音色とも合格した。測り方は[音の検査の設計](sound-checks-design.md)にある。
- 負荷の値は、計算が同じでも測るたびに1割以上動く。値の小さな差は比べない。
- ピチカートは3人の合奏なので、音程は奏者を1人ずつ判定した。

## 3. 不合格の内容

件数は不合格になったスラーの本数である。

リードのスラーには、息の揺れしだいで、まれに違う倍音に落ちるものが残る。検査は1通りを1回ずつ弾くので、どれが不合格になるかは、関係のない変更でも入れ替わる。48 kHzで前後12半音の全部のスラーを、3つの強さで4回ずつ（40,752回）弾くと、外れたのはテナーサックスの14通りで、どれも4回のうち1〜2回だった（`examples/reed_slurs.rs`）。クラリネット、アルトサックス、オーボエ、ファゴットは0だった。

曲げた状態で吹き始める音には、次の既知の不合格が残る。全音までの曲げは、試験した条件の全部で基準に入る。

| 楽器 | 鍵 | 曲げ | ずれ |
| --- | --- | --- | --- |
| リコーダー | B♭6、B6、C7 | 1オクターブ下 | -11〜-22セント |
| リコーダー | C7 | 5半音下 | 約-11セント |
| ピッコロ | F7、F♯7、G7 | 1オクターブ下 | 最大-14セント |
| フルート | A6 | 1オクターブ下 | 約-10セント |
| トランペット | G♯5、A5、B♭5 | 1オクターブ下 | +11〜+16セント |
| トランペット | B♭5（44.1 kHz、強さ1.0） | 1オクターブ下から戻した後 | 129セント高い、別の倍音に移る |
| ファゴット | A3（48 kHz、強さ0.3） | 1オクターブ下 | 高さは合うが、途中で正しい高さを離れる |

リードでは、息の揺れしだいで、まれに外れるものも残る。強さ0.1、0.3、0.6で全部の鍵を12回ずつ、設定が変わった鍵と近くの鍵は48回ずつ吹くと、全音の曲げで外れたのは、テナーサックスのA2とB♭2で、どちらも48回で1回だった。どちらも44.1 kHz、強さ0.3である。5半音下からは、テナーサックスのC3が12回で1回、ファゴットのE♭3が60回で1回外れた。1オクターブ下からは、ファゴットのC2、B2、E♭3、A3が、強さによって正しい高さで鳴らない（12回ずつ吹いて3〜12回）。

| 音色 | スラーの不合格 | ほかの不合格 |
| --- | --- | --- |
| `violin` | 16。C7から下へ移ると+11〜14セントなど | なし |
| `viola` | 14。C♯3へ下りると+6〜7 dB跳ね上がる | なし |
| `cello` | 55。跳ね上がり23、音程32 | なし |
| `contrabass` | 182。跳ね上がり32、音程153（3件は両方） | F1とF♯1を強く弾くと約-14セント。速いスラーのC♯2の周期性が0.83（基準0.95） |
| `tremolo_strings` | — | 奏者1人ずつの音程検査。低い音は、弓を返す間隔に周期が数回しか入らず、濁る |
| `clarinet` | 3。弱いスラーで-10〜-11 dB | なし |
| `oboe` | なし | 音の変わり目に波高率20.5の1か所 |
| `bassoon` | 3。弱くF♯2、G2へ下りると-10〜-11 dB。G♯2へ1オクターブほど下りるスラーもくぼむ。12通りの息で吹き、10 msごとの音量を静かな方の音と比べると、最も深い所は強さ0.1で-14 dB、0.3で-12 dB、0.7で-10 dBである。B♭4→B♭3で、まれに違う倍音に落ちる | なし |
| `tenor_sax` | 4。C♯4→C♯3が+12セント、E♭4→E3がまれに1オクターブ上など | なし |
| `sax_warm` | 4。`tenor_sax`と同じ所 | なし |
| `flute_air` | 11。`concert_flute`と同じ所 | なし |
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
python3 tools/evidence.py
```

単体試験、プラグイン、負荷、一括検査をまとめてかけ、結果の表と、出力全文の置き場所を示す。同じソースで済んだ検査は、残してある結果を使う。
