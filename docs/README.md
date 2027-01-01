# Soraoto Synth ドキュメント目次

## 仕様書

| 文書 | 内容 |
| --- | --- |
| [製品仕様](specs/soraoto-synth-spec.md) | 識別、公開データ、専用画面、合格条件 |
| [音源モデル仕様](specs/engine-models-spec.md) | 27種類の音源モデルの一覧と役割 |
| [物理モデル音源 数理仕様書](specs/physical-model-spec.md) | `pluck`から`vocal`までの構造と数式 |
| [グランドピアノ仕様](specs/grand-piano-spec.md) | `concert_grand`の力学と動作 |
| [アコースティックギター仕様](specs/acoustic-guitar-spec.md) | `acoustic_guitar`のSoraoto Synthの中での動作とストローク |
| [ギターとベースの仲間の仕様](specs/fretted-instruments-spec.md) | `electric_guitar`から`banjo`までの8種類の、Soraoto Synthの中での動作 |
| [弦、管、声、鍵盤打楽器の仕様](specs/orchestral-instruments-spec.md) | `solo_strings`から`singer`までの9種類の動作 |

### 楽器そのものの仕様

| 文書 | 内容 |
| --- | --- |
| [アコースティックギターの音源](specs/acoustic-guitar-engine-spec.md) | 機種、調弦、パラメータ、奏法、検証基準 |
| [アコースティックギターの物理モデル](specs/acoustic-guitar-model-spec.md) | 弦、駒、胴、部屋の数式 |
| [アコースティックギターの作り込みの範囲](specs/acoustic-guitar-scope-spec.md) | 作るものと作らないもの、試聴の曲 |
| [エレキギター](specs/electric-guitar-spec.md) | 弦からジャックまで |
| [エレキベース](specs/electric-bass-spec.md) | 弦からジャックまで |
| [アコースティックベース](specs/acoustic-bass-spec.md) | フレット付き、弦と箱の胴 |
| [ウッドベース](specs/upright-bass-spec.md) | ピチカート、傾く駒と胴 |
| [ウクレレ](specs/ukulele-spec.md) | ソプラノ、コンサート、テナー |
| [マンドリン](specs/mandolin-spec.md) | 複弦4組、トレモロ |
| [12弦ギター](specs/twelve-string-spec.md) | オクターブと同音の複弦 |
| [バンジョー](specs/banjo-spec.md) | 張った膜の胴 |

## 設計書

| 文書 | 内容 |
| --- | --- |
| [設計](design/soraoto-synth-design.md) | データの担当、配布物、ピアノの調整、検証 |
| [音の検査の設計](design/sound-checks-design.md) | どの検査を、全部の音と特定のモデルのどちらにかけるか |
| [音源モデルの設計](design/engine-models-design.md) | 呼び分けと状態の担当 |
| [物理モデルの設計](design/physical-model-design.md) | 離散化、近似、SIMD |
| [本格物理モデルの設計と検討の記録](design/full-physical-models-design.md) | 弦、管、声、鍵盤打楽器の計算方法と処理の構成、試して採用しなかったことと理由、残る限界 |
| [本格物理モデルの評価](design/full-physical-models-evaluation.md) | 41音色の評価の項目、結果、不合格の内容 |
| [グランドピアノの設計](design/grand-piano-design.md) | 計算方法、検証の記録 |
| [アコースティックギターの設計](design/acoustic-guitar-design.md) | 弦と胴の取り込み、負荷 |
| [ギターとベースの仲間の設計](design/fretted-instruments-design.md) | 音源の置き場所、弦の割り当て、負荷 |
| [撥弦楽器の設計](design/plucked-string-design.md) | 楽器のcrateの分担、固定メモリ、SIMD、生成ツール |
| [弦の計算方式](design/string-method.md) | 弦の2つのモデルと、選んだ理由 |

## 正となるデータ

| データ | パス |
| --- | --- |
| パラメータ、列挙値、奏法、識別 | [metadata/descriptor.json](../metadata/descriptor.json) |
| プリセット | [metadata/presets.json](../metadata/presets.json) |
| 専用画面 | [metadata/archive/ui/main.soraotoui](../metadata/archive/ui/main.soraotoui) |
| プラグインに入れるガイド（英語） | [metadata/archive/docs/guide.md](../metadata/archive/docs/guide.md) |
| グランドピアノの物理データ | [crates/grand-piano/grand-piano.json](../crates/grand-piano/grand-piano.json) |
| アコースティックギター4機種の物理データ | [crates/acoustic-guitar-core/profiles.json](../crates/acoustic-guitar-core/profiles.json) |
| 全プリセットの音の記録 | [tests/plugin/sounds.json](../tests/plugin/sounds.json) |

言語とPlugin ABIは[soraoto_dsl](https://github.com/puchinya/soraoto_dsl/tree/main/docs/specs/soraotoDSL)が定める。
