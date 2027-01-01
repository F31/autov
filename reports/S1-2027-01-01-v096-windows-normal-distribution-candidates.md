# Windows 分发第三方组件候选集（工程准备）

> 由 `scripts/security/windows-distribution-candidates.mjs` 生成，目标 `x86_64-pc-windows-msvc`。这是工程候选集，不是所有者/法务确定的分发声明范围，也不修改 `deployment/THIRD_PARTY_NOTICES.md`。

## 口径

- 数据源：Windows normal 依赖树（根工作区与桌面壳）与 `reports/S1-2027-01-01-v096-security-12.4-third-party-license-inventory.json`；
- 只包含第三方组件（排除 7 个项目自有 crate：`autov-app`、`autov-contracts`、`autov-core`、`autov-desktop`、`autov-infra`、`autov-kernel`、`autov-providers`），按 `purl`/`name@version` 去重；
- 保守上界：包含 proc-macro/codegen 链上的 normal 依赖；排除 dev/test、其他平台目标、未启用可选特性与锁文件中未激活的组件；
- “不在候选集”不代表不需要声明；最终随包声明范围必须由所有者/法务确认。

## 汇总

| 项 | 数量 |
|---|---:|
| Windows normal 根工作区活跃第三方包 | 89 |
| Windows normal 桌面壳活跃第三方包 | 248 |
| 合并候选组件 | 248 |
| 候选组件已在 THIRD_PARTY_NOTICES.md 列出 | 5 |
| 候选组件缺完整第三方声明 | 243 |
| 完整 SBOM 第三方组件（参考） | 453 |
| SBOM 中不属于 Windows normal 候选的组件 | 205 |

已列声明的候选组件（5 项）：`cssparser@0.38.0`、`cssparser-macros@0.7.1`、`dtoa-short@0.3.5`、`option-ext@0.2.0`、`selectors@0.41.0`。

## 候选组件（按许可证表达式分组）

### 131 项：`MIT OR Apache-2.0`

`aes@0.9.4`、`anyhow@1.0.105`、`base64@0.23.1`、`bitflags@2.13.2`、`block-buffer@0.12.3`、`block-padding@0.4.2`、`camino@1.2.6`、`cargo-platform@0.3.3`、`cbc@0.2.1`、`cfg-if@1.0.5`、`cipher@0.5.3`、`cookie@0.18.4`、`core_detect@1.0.0`、`cpubits@0.1.1`、`cpufeatures@0.3.2`、`crc32fast@1.5.6`、`crossbeam-channel@0.5.17`、`crossbeam-utils@0.8.23`、`crypto-common@0.2.2`、`deranged@0.5.9`、`digest@0.11.3`、`dirs@7.0.0`、`dirs-sys@0.5.0`、`displaydoc@0.2.7`、`dtoa@1.0.11`、`dyn-clone@1.0.20`、`ecb@0.2.1`、`erased-serde@0.4.12`、`fallible-iterator@0.3.0`、`fallible-streaming-iterator@0.1.9`、`fdeflate@0.3.7`、`flate2@1.1.11`、`form_urlencoded@1.2.3`、`getrandom@0.2.17`、`getrandom@0.3.4`、`getrandom@0.4.4`、`glob@0.3.4`、`hashbrown@0.17.2`、`hashlink@0.12.3`、`heck@0.5.0`、`html5ever@0.40.1`、`http@1.6.0`、`hybrid-array@0.4.16`、`ident_case@1.0.1`、`idna@1.1.0`、`inout@0.2.6`、`itoa@1.0.19`、`json-patch@5.0.0`、`jsonptr@0.8.2`、`keyboard-types@0.8.3`、`libc@0.2.191`、`lock_api@0.4.14`、`log@0.4.35`、`markup5ever@0.40.0`、`md-5@0.11.0`、`mime@0.3.18`、`num-conv@0.2.2`、`once_cell@1.21.4`、`parking_lot@0.12.5`、`parking_lot_core@0.9.12`、`percent-encoding@2.3.2`、`png@0.18.1`、`powerfmt@0.2.1`、`proc-macro2@1.0.107`、`quote@1.0.47`、`rangemap@1.10.0`、`ref-cast@1.0.27`、`ref-cast-impl@1.0.27`、`regex@1.13.2`、`regex-automata@0.4.19`、`regex-syntax@0.8.12`、`rustls-pki-types@1.16.0`、`scopeguard@1.2.0`、`semver@1.0.28`、`serde@1.0.230`、`serde-untagged@0.1.9`、`serde_core@1.0.230`、`serde_derive@1.0.230`、`serde_derive_internals@0.29.1`、`serde_derive_internals@0.30.0`、`serde_json@1.0.157`、`serde_repr@0.1.21`、`serde_spanned@1.1.3`、`serde_with@3.25.0`、`serde_with_macros@3.25.0`、`serialize-to-javascript@0.1.2`、`serialize-to-javascript-impl@0.1.2`、`servo_arc@0.5.0`、`sha2@0.11.3`、`simdutf8@0.1.5`、`siphasher@1.0.5`、`smallvec@1.16.6`、`stable_deref_trait@1.2.1`、`string_cache@0.11.0`、`stringprep@0.1.5`、`syn@2.0.119`、`syn@3.0.10`、`tendril@0.5.1`、`thiserror@2.0.21`、`thiserror-impl@2.0.21`、`time@0.3.55`、`time-core@0.1.9`、`time-macros@0.2.32`、`toml@1.2.3+spec-1.1.0`、`toml_datetime@1.1.3+spec-1.1.0`、`toml_parser@1.1.7+spec-1.1.0`、`toml_writer@1.2.0+spec-1.1.0`、`typed-path@0.12.4`、`typeid@1.0.3`、`typenum@1.20.1`、`unicode-bidi@0.3.18`、`unicode-segmentation@1.14.0`、`url@2.5.9`、`web-time@1.1.0`、`web_atoms@0.3.0`、`weezl@0.2.1`、`windows@0.62.2`、`windows-collections@0.3.2`、`windows-core@0.62.2`、`windows-future@0.3.2`、`windows-implement@0.60.2`、`windows-interface@0.59.3`、`windows-link@0.101.0`、`windows-link@0.2.1`、`windows-numerics@0.3.1`、`windows-result@0.4.1`、`windows-strings@0.5.1`、`windows-sys@0.101.0`、`windows-sys@0.61.2`、`windows-threading@0.2.1`、`windows-version@0.1.7`

### 41 项：`MIT`

`bytes@1.12.2`、`cargo_metadata@0.23.1`、`cfb@0.14.0`、`darling@0.24.1`、`darling_core@0.24.1`、`darling_macro@0.24.1`、`derive_more@2.1.1`、`derive_more-impl@2.1.1`、`dom_query@0.30.0`、`ico@0.6.0`、`infer@0.22.0`、`libsqlite3-sys@0.41.0`、`lopdf@0.48.0`、`new_debug_unreachable@1.0.6`、`nom@8.0.0`、`phf@0.14.0`、`phf_generator@0.14.0`、`phf_macros@0.14.0`、`phf_shared@0.14.0`、`plist@1.10.5`、`precomputed-hash@0.1.1`、`quick-xml@0.42.0`、`rusqlite@0.44.0`、`schannel@0.1.31`、`schemars@0.8.22`、`schemars@1.2.3`、`schemars_derive@0.8.22`、`schemars_derive@1.2.3`、`simd-adler32@0.3.10`、`skia-bindings@0.159.0`、`skia-safe@0.159.0`、`strsim@0.11.1`、`synstructure@0.14.0`、`tokio@1.54.2`、`urlpattern@0.6.0`、`webview2-com@0.39.1`、`webview2-com-macros@0.8.1`、`webview2-com-sys@0.39.1`、`winnow@1.0.5`、`zip@9.0.5`、`zmij@1.0.23`

### 25 项：`Apache-2.0 OR MIT`

`bit-set@0.11.1`、`bit-vec@0.10.2`、`const-oid@0.10.3`、`ctor@1.0.15`、`equivalent@1.0.3`、`fastrand@2.5.0`、`fnv@1.0.7`、`idna_adapter@1.2.2`、`indexmap@2.15.0`、`muda@0.22.3`、`multiversion_no_op@1.0.0`、`pin-project-lite@0.2.19`、`rustc-hash@2.1.5`、`tauri@2.13.1`、`tauri-codegen@2.8.1`、`tauri-macros@2.8.1`、`tauri-runtime@2.13.1`、`tauri-runtime-wry@2.14.0`、`tauri-utils@2.11.1`、`utf8_iter@1.1.0`、`utf_types@1.0.0`、`uuid@1.29.3`、`window-vibrancy@0.8.1`、`wry@0.58.2`、`zeroize@1.9.2`

### 18 项：`Unicode-3.0`

`icu_collections@2.4.0`、`icu_locale_core@2.4.0`、`icu_normalizer@2.4.0`、`icu_normalizer_data@2.4.0`、`icu_properties@2.4.0`、`icu_properties_data@2.4.0`、`icu_provider@2.4.0`、`litemap@0.8.3`、`potential_utf@0.1.6`、`tinystr@0.8.5`、`writeable@0.6.4`、`yoke@0.8.4`、`yoke-derive@0.8.4`、`zerofrom@0.1.8`、`zerofrom-derive@0.1.8`、`zerotrie@0.2.5`、`zerovec@0.11.9`、`zerovec-derive@0.11.7`

### 6 项：`Unlicense OR MIT`

`aho-corasick@1.1.5`、`byteorder@1.5.1`、`memchr@2.8.4`、`same-file@1.0.6`、`walkdir@2.5.1`、`winapi-util@0.1.11`

### 5 项：`MPL-2.0`

`cssparser@0.38.0`（已列声明）、`cssparser-macros@0.7.1`（已列声明）、`dtoa-short@0.3.5`（已列声明）、`option-ext@0.2.0`（已列声明）、`selectors@0.41.0`（已列声明）

### 3 项：`(MIT OR Apache-2.0) AND Unicode-3.0`

`unicode-ident@1.0.27`、`unicode-normalization@0.1.26`、`unicode-properties@0.1.5`

### 3 项：`BSD-3-Clause`

`alloc-no-stdlib@2.0.4`、`alloc-stdlib@0.2.4`、`subtle@2.6.1`

### 2 项：`Apache-2.0 OR ISC OR MIT`

`rustls@0.23.46`、`rustls-native-certs@0.8.5`

### 2 项：`ISC`

`rustls-webpki@0.103.17`、`untrusted@0.9.0`

### 2 项：`MIT OR Zlib OR Apache-2.0`

`miniz_oxide@0.8.9`、`miniz_oxide@0.9.1`

### 1 项：`(Apache-2.0 OR MIT) AND BSD-3-Clause`

`encoding_rs@0.8.44`

### 1 项：`0BSD OR MIT OR Apache-2.0`

`adler2@2.0.1`

### 1 项：`Apache-2.0`

`tao@0.38.0`

### 1 项：`Apache-2.0 AND ISC`

`ring@0.17.14`

### 1 项：`Apache-2.0 AND MIT`

`dpi@0.1.2`

### 1 项：`BSD-3-Clause OR MIT`

`brotli-decompressor@5.0.3`

### 1 项：`CC0-1.0 OR MIT-0 OR Apache-2.0`

`dunce@1.0.5`

### 1 项：`MIT OR Apache-2.0 OR Zlib`

`raw-window-handle@0.6.2`

### 1 项：`Zlib`

`foldhash@0.2.0`

### 1 项：`Zlib OR Apache-2.0 OR MIT`

`tinyvec@1.13.3`

## 复现

```powershell
node scripts/security/component-inventory.mjs --check
node scripts/security/windows-distribution-candidates.mjs --check
```

候选集由依赖预算的 Windows normal 范围与组件清单交叉校验生成；完整逐组件数据见 JSON。
