# artcraft-harmonyos

把 **ArtCraft 第一批**（GridCraft / CADCraft / SoundCraft）与 **第二批**（WordCraft / PhotoCraft / VectorCraft / LightCraft）应用的真实上游 **Rust 核心逻辑**交叉编译到 `aarch64-unknown-linux-ohos`，封装成 OpenHarmony / HarmonyOS 原生 `.hap`（ArkUI 页面 + OHOS NDK NAPI 原生库，arm64-v8a），并由 **GitHub Actions** 完成交叉编译、`hvigorw assembleHap`、离线签名与发布。第一批的 ArkUI 页面以文本输入输出为主；第二批重写为**由真实 Rust 核心驱动的交互式 ArkUI 工作台**（Canvas 预览、Sliders、列表/大纲、点击命中测试等，见下文各 App 详情）。

## 范围说明（请先读）

- **包含什么**：每个应用的上游 Rust 核心 crate 源码（vendored，见下）+ 一个薄 C ABI bridge crate + 手写 ArkUI (ArkTS) 前端页面 + C++ NAPI 绑定（`lib<app>.so` 链接 Rust staticlib）。
- **不包含什么**：上游的 `egui`/`eframe` 桌面 UI、桌面窗口/文件对话框/打印等外壳**没有移植**。这些 `.hap` 是「ArkUI 前端驱动交叉编译后的上游 Rust 核心」，**不是**桌面应用 UI 的移植。
- **验证状态**：每个 bridge 在本机跑过 `cargo test`（真实调用上游核心 API）；七个 `.hap` 在本地 WSL 或 GitHub Actions 上均完成构建、签名（`verify-app` 通过）与 ELF/符号静态检查。**尚未在真机 / 模拟器上安装运行，ArkUI 页面未在设备上做视觉验证。**

## 已发布 Release（每个 app 独立 tag，避免并发覆盖 SHA256SUMS）

| App | 上游仓库 / tag | 上游 commit | 已编译的上游核心 crate | Release tag | Asset |
|---|---|---|---|---|---|
| GridCraft | `storytold/gridcraft` `v0.20.0` | `fc9fd456b70041e7beced6d295085b83349c3ea3` | `gridcraft-core`、`gridcraft-formula`、`gridcraft-functions`、`gridcraft-numfmt`、`gridcraft-model`、`gridcraft-math`（+ crates.io `ratex-* =0.1.14`）、`gridcraft-calc` | `gridcraft-v0.20.0-ohos` | `gridcraft-0.20.0-openharmony-arm64.hap` |
| CADCraft | `storytold/cadcraft` `v0.22.1` | `298515c692d8e90ad93683275c3fbb76b3a4a687` | `cadcraft-geom` | `cadcraft-v0.22.1-ohos` | `cadcraft-0.22.1-openharmony-arm64.hap` |
| SoundCraft | `storytold/soundcraft` `v0.21.0` | `8e700934fd37f74377b21d8625329ac517012e54` | `soundcraft-dsp` | `soundcraft-v0.21.0-ohos` | `soundcraft-0.21.0-openharmony-arm64.hap` |
| WordCraft | `storytold/wordcraft` `v0.22.0` | `e059dd7ec2d5477a367195d7789ad085a39a8368` | `wordcraft-doc`、`wordcraft-geom`（feature `image` 关闭）、craft-libs `craft-codepage`、`craft-zip` | `wordcraft-v0.22.0-ohos` | `wordcraft-0.22.0-openharmony-arm64.hap` |
| PhotoCraft | `storytold/photocraft` `v0.24.6` | `3d66f4ef4448acd3ff969884df052d4b8cacf2f7` | `photocraft-compose`、`photocraft-doc`、`photocraft-color`、`photocraft-raster`、`photocraft-vector`、`photocraft-geom` + craft-libs `craft-cms`、`craft-tracked`、`craft-ui-macros` | `photocraft-v0.24.6-ohos` | `photocraft-0.24.6-openharmony-arm64.hap` |
| VectorCraft | `storytold/vectorcraft` `v0.27.0` | `afcec8a0331eda50a9f2fd5063b6bf8b846bb099` | VectorCraft 路径内核（craft-libs@`98f178f2`）：`craft-geom`、`craft-pathops` | `vectorcraft-v0.27.0-ohos` | `vectorcraft-0.27.0-openharmony-arm64.hap` |
| LightCraft | `storytold/lightcraft` `v0.23.0` | `4ddea79fae78d10b3d2b86ac108a26fa9ed01581` | `lightcraft-film`（仅依赖 `libm`） | `lightcraft-v0.23.0-ohos` | `lightcraft-0.23.0-openharmony-arm64.hap` |

> 第二批的 `craft-*` crate 来自 `storytold/craft-libs` 各应用 workspace 锁定的 git rev（WordCraft `c09cc994`、PhotoCraft `56454726`、VectorCraft `98f178f2`）；上游 `vendor_crates.py` 通过 `--extra-workspace URL@REV=CHECKOUT` 支持这类 git 依赖，复制到 `rust/<app>/vendor/craft-*` 并把依赖改写为相对 `path`。VectorCraft 的 `vectorcraft-doc` 会拉入 `craft-color-ui`/`craft-i18n`（egui/字体目录等桌面依赖），因此本移植编译 VectorCraft 工具直接调用的路径内核 crate（`craft-geom` + `craft-pathops`），并在 App 中如实标注。

每个 Release 附带 `SHA256SUMS.txt`（只含该 Release 的 `.hap`；由于 tag 按 app 隔离，多个 workflow 并发运行不会互相覆盖）。安装包与 SHA256 也可在该仓库 **Releases** 页面获取。

## 仓库结构

```
apps/<app>/                    每个 app 一个独立 hvigor 工程（AppScope、entry、hvigor、build-profile.json5、oh-package.json5）
  entry/src/main/cpp/          CMakeLists.txt + napi_init.cpp（C++ NAPI 绑定，链接 prebuilt/lib<app>_bridge.a）
  entry/src/main/ets/pages/Index.ets   ArkUI 页面：调用 NAPI -> C ABI -> 上游 Rust 核心，展示真实结果
rust/<app>/                    C ABI bridge crate（独立 Cargo workspace） + vendor/ 上游 crate 源码 + Cargo.lock
scripts/vendor_crates.py       从上游 checkout 复制 crate 并改写 Cargo.toml（记录并复现 vendoring 过程）
scripts/setup_ohos_toolchain.py 并行分片下载并校验 OpenHarmony SDK (API 12) + command-line-tools
scripts/ohos_sign.py           用 hap-sign-tool.jar 离线签名并执行 verify-profile / verify-app
signing/                       公开 OpenHarmony 测试/debug 签名材料
.github/workflows/build-hap.yml  CI：缓存工具链 -> 交叉编译 Rust staticlib -> hvigor 打包 -> 签名校验 -> 发布
```

### Vendoring 方式

上游 workspace 使用 `version.workspace = true`、`[lints] workspace = true`、intra-workspace `path` 依赖以及大量 `craft-libs` git 依赖（含 egui/桌面/自动化等）。第一批只挑选依赖为纯 crates.io 的核心 crate；第二批扩展 `scripts/vendor_crates.py` 支持 `--extra-workspace URL@REV=CHECKOUT`：把来自 `storytold/craft-libs` 锁定 rev 的 git 依赖 crate 也递归 vendored 到 `rust/<app>/vendor/craft-*`（可选 git 依赖因其 feature 未启用则丢弃，同时清理对应 `dep:` feature 项）。用法 `scripts/vendor_crates.py --upstream <checkout> --crates ... --out rust/<app>/vendor [--extra-workspace ...]`，它复制：

- `[package]` 的 `*.workspace = true` 替换为上游根 `[workspace.package]` 的具体值；
- workspace 继承的依赖：内部 `path` 依赖改写为相对路径 `../<crate>`；crates.io 依赖写入上游 `[workspace.dependencies]` 的 version/features（如 `ratex-* = "=0.1.14"`、`serde`、`rustfft`）；遇到 git 依赖直接报错拒绝；
- 删除 `[lints]`、`[dev-dependencies]`、target dev-dependencies；
- 复制上游 `LICENSE-*` / `NOTICE` / `ATTRIBUTION.md` 到 `vendor/`。

因此三个 bridge 都是**独立可离线复现**的 Cargo workspace，不需要拉取 `craft-libs` git 仓库。上游 egui/桌面 crate 与 `Cargo.lock` 均未纳入。

## 各 App 详情

### GridCraft（`gridcraft-0.20.0-openharmony-arm64.hap`，bundle `org.tzhazuma.artcraft.gridcraft`）

- 编译的上游 crates：`gridcraft-core` `gridcraft-formula` `gridcraft-functions` `gridcraft-numfmt` `gridcraft-model` `gridcraft-math` `gridcraft-calc`（全部 v0.20.0）。
- 真实使用的上游 API：`gridcraft_formula::parse` / `print`、`gridcraft_model::Workbook::new` / `Sheet::set_value`、`gridcraft_core::parse::parse_input`、`gridcraft_calc::evaluate_expr`（计算引擎，含函数/数组/动态数组/错误值）、`gridcraft_numfmt::NumberFormat::parse` / `format_value`、`gridcraft_functions::all()`。
- 导出的 C ABI（Rust staticlib，均以 `gc_free_string` 释放返回字符串）：

| 函数 | 说明 |
|---|---|
| `gc_version()` | bridge / 上游版本与 crate 列表（JSON） |
| `gc_eval(cells, formula)` | 把 `cells`（每行 `A1=10`，经 `parse_input` 类型解析）写入 `Workbook`，用 `gridcraft_calc` 求值 `formula`；返回 JSON：`kind`（number/text/bool/error/array/empty）、`display`、`number`/`text`/`grid`、`normalized`、`cells` |
| `gc_parse(formula)` | `gridcraft_formula::parse` + `print` 规范化、AST 节点数、调用的函数名、引用单元格 |
| `gc_format(code, value)` | `gridcraft_numfmt` 按 Excel 格式代码格式化数字（如 `#,##0.00`） |
| `gc_functions(query)` | 在 `gridcraft_functions::all()` 目录中搜索函数（名字/签名/描述/分类） |

- ArkUI 页面：工作簿单元格多行输入 + 公式输入 → “Evaluate (Rust calc)” / “Parse only” 显示真实求值结果与规范化公式；数字格式器；函数目录搜索。默认示例 `=SUM(A1:B1)*2 & " " & UPPER(A2)`（A1=10, B1=2.5, A2=hello → `25 hello`）。

### CADCraft（`cadcraft-0.22.1-openharmony-arm64.hap`，bundle `org.tzhazuma.artcraft.cadcraft`）

- 编译的上游 crate：`cadcraft-geom` v0.22.1（唯一依赖 `serde`）。
- 真实使用的上游 API：`line_line` / `line_line_infinite`、`line_circle`、`circle_circle`、`Circle::from_3_points` / `tangent_points` / `bounds`、`Arc::from_3_points`（`sweep` / `len` / `start_point` / `mid_point` / `end_point` / `bounds`）、`Line::offset` / `len` / `mid`、`Polyline::from_points`（`segments` / `len` / `area` / `bounds` / `centroid` / `tessellate` / `contains`）、`shoelace`、`Spline::from_fit_points`（`domain` / `eval` / `bounds` / `tessellate`）。
- 导出的 C ABI（以 `cad_free_string` 释放）：

| 函数 | 说明 |
|---|---|
| `cad_version()` | 版本信息（JSON） |
| `cad_line_line(l1, l2)` | 两线段（`x1,y1;x2,y2`）交点、无限直线交点及参数 t/u、是否平行 |
| `cad_line_circle(line, circle)` | 直线与圆（`cx,cy,r`）交点列表及直线参数 |
| `cad_circle_circle(c1, c2)` | 两圆交点与圆心距 |
| `cad_circle_3pt(points)` | 三点外接圆（圆心/半径/共线判定） |
| `cad_arc_3pt(points)` | 三点圆弧：圆心、半径、起止/中点、扫掠角、弧长、包围盒 |
| `cad_offset_line(line, dist)` | 直线左偏置（新端点、长度、中点位移） |
| `cad_polyline(points, closed)` | 折线度量：顶点/段数、长度、有符号面积、包围盒、质心、细分点数、shoelace、质心是否在内 |
| `cad_spline(points, t)` | `Spline::from_fit_points` 拟合 + 在 t 处求值：点、次数、控制点数、定义域、包围盒、细分数 |
| `cad_tangent_points(circle, point)` | 圆外点切线切点（含点是否在圆内） |

- ArkUI 页面：几何工作台 — 直线∩圆 + 外点切点、三点圆弧、直线∩直线 + 偏移、圆∩圆、折线闭合/开口度量、样条拟合与 S(t) 求值。

### SoundCraft（`soundcraft-0.21.0-openharmony-arm64.hap`，bundle `org.tzhazuma.artcraft.soundcraft`）

- 编译的上游 crate：`soundcraft-dsp` v0.21.0（依赖 `serde`、`log`、`rustfft` 6）。
- 真实使用的上游 API：`offline::signal_generator`（PolyBLEP 振荡器 `Waveform::{Sine,Square,Saw,Triangle,WhiteNoise,PinkNoise}`）、`meter::{PeakMeter, RmsMeter, LoudnessMeter}`（ITU-R BS.1770 响度 + true peak）、`spectrum::magnitude_db` / `bin_hz`（Hann 窗 FFT）、`biquad::{Biquad, Coeffs, FilterType}`（RBJ cookbook，10 种滤波类型）、`plugins()` / `create(id)` / `Plugin::{set_param, param, prepare, latency, tail_samples, gain_reduction_db}`、`offline::{apply_plugin, pitch_shift, normalize, peak_db, channel_peak}`。
- 导出的 C ABI（以 `snd_free_string` 释放）：

| 函数 | 说明 |
|---|---|
| `snd_version()` | 版本、插件数、波形/滤波器枚举列表（JSON） |
| `snd_plugins()` | 内置插件注册表：id、名称、分类、is_instrument、audiosuite 及全部参数范围/默认值/单位/枚举选项 |
| `snd_generate(waveform, freq, level_db, sr, frames)` | 生成双声道信号并返回 peak/RMS/crest/zero crossings/DC offset |
| `snd_analyze(waveform, freq, level_db, sr, frames)` | 上述电平统计 + LUFS（integrated/momentary/short-term/true peak）+ FFT 主峰频率/峰值 dB/谱质心 |
| `snd_filter(wave, freq, level_db, sr, frames, kind, cutoff, q, gain_db)` | 设计 biquad，报告在截止频率与信号频率处的幅频响应、系数 b0..a2，并处理信号输出前后 RMS/峰值 |
| `snd_plugin(wave, freq, level_db, sr, frames, plugin_id, params)` | 从注册表实例化插件，按 `threshold=-24,ratio=8` 设置参数，`apply_plugin` 离线处理，返回已应用/被拒参数、latency/tail、增益衰减、前后电平 |
| `snd_pitch(wave, freq, level_db, sr, frames, semitones)` | `offline::pitch_shift`（WSOLA）移调，返回输出帧数与频谱主峰 |
| `snd_normalize(wave, freq, level_db, sr, frames, target_db)` | `offline::normalize` 峰值归一化到目标 dBFS，返回前后峰值/RMS |

- ArkUI 页面：信号发生器（6 种波形切换、频率/电平/帧数）+ “Generate + analyze” 显示 LUFS/FFT 等真实统计；Normalize；10 种 biquad 滤波器的响应/系数/处理结果；插件运行器（id + `param=value` 列表）与插件列表；Pitch shift。

## 第二批应用（Batch 2）详情

第二批四个 App 的 ArkUI 页面都是**交互式**的：每帧/每次交互都经 NAPI → C ABI 调用交叉编译后的上游 Rust 核心，返回真实结果（预览像素、几何、统计、文档大纲等），**没有任何硬编码的假结果**。

### WordCraft（`wordcraft-0.22.0-openharmony-arm64.hap`，bundle `org.tzhazuma.artcraft.wordcraft`）

- 编译的上游 crate：`wordcraft-doc` v0.22.0（文档模型：stories/blocks/paragraphs/runs/tables/styles/numbering/fields/notes/comments/revisions + 编辑原语，约 2.9 万行）、`wordcraft-geom` v0.22.0（其可选 `image` feature 未启用，因此不拉取图片编解码依赖）、craft-libs@`c09cc994` 的 `craft-codepage`、`craft-zip`（zip 9 / flate2 纯 Rust）。
- 真实使用的上游 API：`Document::{new, from_text, plain_text, word_count, paragraph_count, normalize_runs, ensure_nonempty}`、`Document::{insert_block, remove_block, format_range, format_paragraphs}`、`Paragraph::{with_text, plain_text, len}` + `Run`/`CharProps`/`ParaProps`/`Align`/`Underline`、`StyleSheet::{builtin, get}`（样式 id 校验）、`Block`/`Table`/`Row`/`Cell`、`count_words` / `count_chars` / `count_chars_no_spaces`、`Path`/`Pos`/`StoryRef`；整份 `Document` 通过 serde JSON 序列化在 ArkUI 与 Rust 之间往返。
- 导出的 C ABI（以 `wc_free_string` 释放）：

| 函数 | 说明 |
|---|---|
| `wc_version()` | bridge / 上游 tag、commit、crate 列表、样式与对齐枚举 |
| `wc_new_doc()` | 构造示例文档（Title/Subtitle/Quote/Heading1/Heading2、正文段落、3×2 表格），返回 `{doc, outline}` |
| `wc_outline(doc_json)` | 解析并归一化文档，返回每个 block 的大纲条目（style / 样式名 / align / runs / bold / italic / underline / heading / level / words / chars / 表格行列）+ 统计（`word_count`、`count_chars`、`count_chars_no_spaces`、段落数、样式直方图、样式库 gallery） |
| `wc_set_style(doc_json, index, style_id)` | 用 `StyleSheet::get` 校验样式 id 后设置段落样式（`ParaProps::style`） |
| `wc_format(doc_json, index, bold, italic, underline)` | 通过 `Document::format_range` 对整段应用字符格式（-1 不改 / 0 关 / 1 开），上游会重拆 run；随后 `normalize_runs` |
| `wc_align(doc_json, index, align)` | 通过 `Document::format_paragraphs` 设置 left/center/right/justify/distribute |
| `wc_insert(doc_json, at, kind, text)` | `Document::insert_block`：para / heading1-3 / title / subtitle / quote / intensequote / table（`a|b;c|d`） |
| `wc_delete(doc_json, index)` | `Document::remove_block`（模型保证 story 至少保留一个段落） |
| `wc_search(doc_json, query)` | 大小写不敏感检索正文段落，返回 block、UTF-8 字节偏移 `start`/`end`、命中文本与词序号（供高亮） |
| `wc_save(doc_json, path)` / `wc_load(path)` | 通过 `std::fs` 把归一化后的 Document JSON 写入/读出 ArkUI 传入的 `filesDir` 路径 |

- ArkUI 页面（`apps/wordcraft/entry/src/main/ets/pages/Index.ets`）：标题+统计条；文档大纲列表（每个 block 一张卡片：样式名、H1/H2 徽标、词数/字符数、加粗/斜体/下划线/对齐真实渲染）；点选卡片 → 样式按钮（来自文档样式库）→ `wc_set_style`；Bold/Italic/Underline 切换 → `wc_format`；Left/Center/Right/Justify → `wc_align`；插入区（kind chips + 文本框）→ `wc_insert`；Delete → `wc_delete`；搜索框 → `wc_search`，命中片段列表可点击定位，命中的 block 卡片以橙色边框/底色高亮并显示命中计数；Save/Load → `filesDir/wordcraft-document.json`。
- 限制：只操作 body story 的顶层 blocks（不涉及 header/footer/文本框嵌套编辑、审阅修订接受/拒绝、DOCX 读写——`wordcraft-docx` 未编译）；页面不是上游 WordCraft egui 界面的移植；**未在真机验证**。

### PhotoCraft（`photocraft-0.24.6-openharmony-arm64.hap`，bundle `org.tzhazuma.artcraft.photocraft`）

- 编译的上游 crate：`photocraft-compose`（CPU 参考合成器与调整层求值）、`photocraft-doc`（`Adjustment` 等文档模型）、`photocraft-color`、`photocraft-raster`、`photocraft-vector`、`photocraft-geom`，以及 craft-libs@`56454726` 的 `craft-cms`（纯 Rust ICC 色彩管理）、`craft-tracked`、`craft-ui-macros`（`PlainData` derive）。上游 crate 内嵌的 `vibrance_modern.bin` / `temperature_tint.bin` 实测查找表随源码一起 vendored。
- 真实使用的上游 API：`photocraft_compose::adjust::apply_in(&Adjustment, &mut Buffer, Transfer::Srgb, None, ColorMode::Rgb)`、`photocraft_compose::adjust::adjust_color(&Adjustment, [f32; 4])`、`photocraft_compose::Buffer::{transparent, px}`、`photocraft_doc::adjust::{Adjustment, LevelsChannel, CurvePoint, HueRange, ToneSpace}`、`Adjustment::label()`。支持的 `Adjustment` 变体：`BrightnessContrast`（legacy/现代两种 maths）、`Exposure`、`Levels`、`Curves`、`Vibrance`（含 `use_legacy=false` 的 modern 实测表 + Temperature/Tint）、`HueSaturation`、`ColorBalance`、`BlackWhite`、`PhotoFilter`、`ChannelMixer`、`GradientMap`、`Invert`、`Posterize`、`Threshold`。
- 导出的 C ABI（以 `pc_free_string` 释放）：

| 函数 | 说明 |
|---|---|
| `pc_version()` | bridge / 上游 tag、commit、crate 列表、实际调用点 |
| `pc_catalog()` | 调整算子目录（每个 op 的参数名/范围/步长/默认值/可选 preset） |
| `pc_render(stack_json)` | 在程序生成的测试照片（64×40 sRGB：天空渐变+太阳、肤色/红黄绿青蓝色块、灰阶）上，按顺序经 `apply_in` 应用最多 24 个 `Adjustment`；返回 `before`/`after` 预览网格（32×20 十六进制色块）、前后统计（通道均值、亮度均值/标准差、黑白裁剪比例、饱和度、16 bin 直方图）、7 个颜色探针经整条栈的 `adjust_color` 结果；错误输入返回 `{ok:false,error}` |

- ArkUI 页面（`apps/photocraft/entry/src/main/ets/pages/Index.ets`）：**Canvas 实时预览**（每个格子由 Rust 返回的像素色值 `fillRect` 绘制）+ Before(scan)/After(engine) 切换；**亮度直方图 Canvas**（来自 Rust 统计）；**调整栈编辑器**：点 `+ 算子` chips 追加算子，每个算子卡片带 Slider（如 Exposure 的 exposure/offset/gamma、Levels 的 5 个参数、Vibrance 的 4 个滑杆、Curves 的 3 点曲线等）、preset 循环按钮（Photo Filter 5 种 / B&W 7 种 / Gradient Map 4 种）、布尔开关（legacy / use_legacy / pencil / colorize / tint / reverse 等），任何改动立即重新调用 `pc_render` 并重绘；统计条显示前后均值/对比度/裁剪/饱和度与整条 pipeline 标签；**颜色探针**色块显示 7 个颜色从 before 到 after 的真实变化。默认栈：Exposure → Brightness/Contrast → Vibrance → Photo Filter。
- 限制：没有图片文件 I/O（BMP/PSD/RAW 等编解码与 `photocraft-io` 未编译）；预览是程序生成的测试照片，非用户相册图片；GPU 后端、图层/文档合成、egui UI 未包含；**未在真机验证**。

### VectorCraft（`vectorcraft-0.27.0-openharmony-arm64.hap`，bundle `org.tzhazuma.artcraft.vectorcraft`）

- 编译的上游 crate：VectorCraft v0.27.0 的 workspace 锁定的 craft-libs@`98f178f2` 中的路径内核 `craft-geom`（基于 anchor 的可编辑路径模型 `PathData`/`SubPath`/`Anchor`、形状生成器、命中测试、live corners、识别、kurbo 0.13 集成）与 `craft-pathops`（曲线保持的布尔运算、offset、outline stroke、simplify、shape builder/live paint 等）。`vectorcraft-doc` 依赖桌面色彩/主题/国际化 crate（`craft-color-ui`、`craft-theme`、`craft-i18n` 等含嵌入目录与 egui 相关项），不适合在 `.hap` 中编译，因此**没有编译 `vectorcraft-*` 自身 crate**；App 与 Release notes 均如实标注为 VectorCraft 路径内核。
- 真实使用的上游 API：`craft_geom::{shapes::{rectangle, rounded_rectangle, ellipse, polygon, star, spiral, line}, PathData::{transform, to_bezpath, bounds, nearest, is_closed, is_empty, length, subpaths}, Affine::translate/rotate/scale_non_uniform, flatten, PathEl, Rect, Point}`、`craft_geom::hit::{fill_contains, distance_to_outline}`、`craft_pathops::{boolean, BoolOp, FillRule, offset_path, outline_stroke, simplify, Cap, Join, try_area}`、`kurbo::BezPath::to_svg`。
- 导出的 C ABI（以 `vc_free_string` 释放）：

| 函数 | 说明 |
|---|---|
| `vc_version()` | bridge / 上游 tag、commit、craft-libs rev、crate 列表与说明 |
| `vc_catalog()` | 形状种类、变换、布尔 op、join/cap 列表 |
| `vc_build(spec_json)` | 由 spec（kind + 生成器参数 + tx/ty/rot/sx/sy）生成 `PathData` 并 `transform( Affine )`，返回 `svg`（`BezPath::to_svg`）、扁平化折线 `subpaths`（`craft_geom::flatten`）、`bounds`、`area`（`try_area`）、`length`、anchors、subpath 数、是否闭合 |
| `vc_boolean(a_json, b_json, op)` | `craft_pathops::boolean`（union/intersect/difference/xor，NonZero 填充规则）；开放路径（line/spiral）返回错误 |
| `vc_offset(spec_json, delta, join)` | `craft_pathops::offset_path`（round/miter/bevel join） |
| `vc_outline(spec_json, width, cap, join)` | `craft_pathops::outline_stroke` |
| `vc_simplify(spec_json, tolerance)` | `craft_pathops::simplify` |
| `vc_hit(spec_json, x, y)` | `PathData::nearest`（最近段、参数 t、最近点、距离）+ `fill_contains`（inside/outside，开放路径为 null）+ `distance_to_outline` |

- ArkUI 页面（`apps/vectorcraft/entry/src/main/ets/pages/Index.ets`）：**交互式 Canvas 矢量编辑器** — 深色网格画布，用 Rust 返回的扁平化折线路径绘制（填充+描边；布尔模式同时用虚线画出 A/B 输入轮廓）；**形状列表** chips（Rectangle/Rounded/Ellipse/Polygon/Star/Spiral/Line，7 种）；**属性编辑器 Sliders**：形状生成参数（x/y/w/h/radius/sides/points/r1/r2/decay/segments/rotation 等按形状切换）+ 变换 Sliders（tx/ty/rot/sx/sy → `PathData::transform`）；**布尔模式**：A 与椭圆 B（bx/by 滑杆）按 union/intersect/difference/xor 循环；**效果模式**：offset（delta+join） / outline（width+cap+join） / simplify（tolerance）；**点击画布命中测试**：`onTouch` 取坐标调用 `vc_hit`，显示 nearest 段/t/距离、inside/outside、到轮廓距离，并画黄色命中点；信息行显示 anchors/subpaths/area/length/bounds/flattened 点数；底部显示 Rust 返回的 SVG path `d` 字符串。
- 限制：单形状 + 单布尔伙伴的编辑模型（不是完整文档/多图层/多 artboard 编辑器）；`vectorcraft-doc`/`vectorcraft-engine`/`vectorcraft-svg` 等未编译；SVG 导出仅路径 `d` 字符串（无文件写入/完整 SVG 文档）；**未在真机验证**。

### LightCraft（`lightcraft-0.23.0-openharmony-arm64.hap`，bundle `org.tzhazuma.artcraft.lightcraft`）

- 编译的上游 crate：`lightcraft-film` v0.23.0（胶片负片转正片核心：胶片基色与密度空间色阶、扫描测量、12 种胶片预设、5 种色彩模型 Look、13 种 Tone 曲线、白平衡、高光/阴影调色），唯一依赖为纯 Rust `libm`。
- 真实使用的上游 API：`lightcraft_film::measure::measure(&[[f32;3]], w, h, &MeasureOptions)` → `Measurement::{analysis}`（`Analysis::from_scan_values`）+ `Analysis::from_base` / `from_scan_values`、`Preset::{parse, default_preset, params, base_linear, scan_gamma}` / `PRESETS`、`Sliders`、`Params`、`Look::{parse, ALL}`、`Tone::{parse, ALL}`、`WbPreset::{parse, ALL}`、`Converter::new(&Analysis, &Params, Encoding::Srgb, None)` 与 `Converter::convert([f32;3])`、`color::{srgb_encode, Encoding}`、`film::transmittance_at`（用于合成测试负片）、`NEGATIVE_GAMMA`/`RANGE_STOPS`/`DISPLAY_STOPS`。
- 导出的 C ABI（以 `lc_free_string` 释放）：

| 函数 | 说明 |
|---|---|
| `lc_version()` | bridge / 上游 tag、commit、crate 列表与常量（NEGATIVE_GAMMA 0.6、RANGE_STOPS 6、DISPLAY_STOPS 3） |
| `lc_catalog()` | 12 个 `PRESETS` 配方（name/tone/look/presat/contrast/temp/tint/saturation/monochrome/gamma/base）、13 个 tone profile、5 个 look、4 个白平衡 preset、滑杆范围（与 Convert Negative 面板一致：exposure stops、±50 双极、0..100 量） |
| `lc_render(args_json)` | 合成 72×48 彩色负片（10% 未曝光胶片基色边框 + 6 档曝光渐变 + 3 排彩色色块 + 灰阶，按 `Standard` 预设的 base 与 `scan_gamma` 经 `film::transmittance_at` 生成 sRGB 编码扫描值），用 `measure` 测出 base/black/white/balance（`neutral` 可选）或 `source:"base"` 用 `Analysis::from_base`，按 `preset + Sliders + tone/look/wb/monochrome/fade/glow/whites/blacks/range/presat/balance` 构建 `Params`（预设自身的 `contrast/temp/tint/saturation` 偏移保留），逐像素 `Converter::convert`；返回 `before`/`after` 预览（36×24 十六进制）、直方图、统计（after 均值/亮度均值/标准差/黑白裁剪比例/tone 直方图）与**相对真实场景的误差** `error_vs_scene_255` 及偏差 `bias_255`、测量结果与最终参数摘要 |

- ArkUI 页面（`apps/lightcraft/entry/src/main/ets/pages/Index.ets`）：**Canvas 实时预览**（Negative scan ↔ Positive 切换）+ **亮度直方图 Canvas**；**12 个胶片预设** chips（Standard、Portra 160/400、Ektar 100、Gold 200、ColorPlus 200、UltraMax 400、Superia 400、C200、Pro 400H、CineStill 800、Monochrome）；覆盖项循环按钮：tone profile、look、white-balance preset、monochrome（preset/强制开/强制关）、analysis source（measured/base only）、neutral balance 开关；**12 个 Sliders**：exposure、brightness、contrast、temp、tint、saturation、fade、glow、whites、blacks、range stops、presat（拖动即重新调用 `lc_render` 并重绘）；信息区显示 after 统计、相对场景误差、参数摘要、测量到的 base/white/balance 与预设配方。
- 限制：只编译了 `lightcraft-film`（RAW/HEIC/TIFF 解码、`lightcraft-develop`/`pipeline`/字体/egui GUI 等未编译）；输入是程序生成的合成负片而非用户 RAW/扫描文件；“error vs scene” 是相对合成场景的度量，不代表真实胶片扫描精度；**未在真机验证**。

## 构建流程与 CI

`.github/workflows/build-hap.yml`（`workflow_dispatch`，输入 `app_filter` = `all`（默认构建全部 7 个 app：`gridcraft cadcraft soundcraft wordcraft photocraft vectorcraft lightcraft`）或逗号分隔的子集，`publish` 默认 true；`permissions: contents: write`）。每个 app 独立 tag `<app>-v<version>-ohos` 与各自 `SHA256SUMS.txt`；Release notes 包含上游 tag/commit、crate 列表与该 App 的 ArkUI 交互说明：

1. `actions/setup-node@v4` (22)、`actions/setup-java@v4` (temurin 21)、`dtolnay/rust-toolchain@stable` + `targets: aarch64-unknown-linux-ohos`。
2. `actions/cache` 恢复/保存 `.ohos-toolchain`（key `ohos-sdk-5.0.0.71-clt-5.0.11.100-v1`）；未命中时 `scripts/setup_ohos_toolchain.py` 下载并 sha256 校验 OpenHarmony 5.0.0 Release（API 12）SDK 的 5 个 Linux 组件（`native`、`ets`、`js`、`toolchains`、`previewer`——缺 `previewer` 会触发远端 license 错误）与 `command-line-tools`（hvigor 5.0.11.100）。
3. 对每个选中的 app：
   - `cargo build --release --target aarch64-unknown-linux-ohos`（linker/AR/CC/CXX 指向 `$SDK_DIR/12/native/llvm/bin/aarch64-unknown-linux-ohos-clang++`、`llvm-ar`、`clang`）；产物 `lib<app>_ohos_bridge.a` 复制为 `apps/<app>/entry/src/main/cpp/prebuilt/lib<app>_bridge.a`；
   - 运行时写入 `apps/<app>/local.properties`（`sdk.dir=$SDK_DIR`，不入库），`OHOS_BASE_SDK_HOME` / `DEVECO_SDK_HOME` / `DEVECO_NODE_HOME` / `NODE_HOME` 指向工具链与 node，执行 `hvigorw assembleHap --mode module -p product=default --no-daemon`；
   - `scripts/ohos_sign.py` 离线签名（`--bundle`、`--version-name`、`--version-code`、`--min-api 12`、`--materials signing/`、`--jar $SDK_DIR/12/toolchains/lib/hap-sign-tool.jar`）；
   - 解包验证 `libs/arm64-v8a/lib<app>.so` 为 `ELF64` + `AArch64`，用 `llvm-nm -D` 检查导出的 `gc_` / `cad_` / `snd_` C ABI 符号；
   - 生成 `SHA256SUMS.txt`，用 `gh release` 发布到独立 tag `<app>-v<version>-ohos`（已存在则 `--clobber` 更新 asset）。

### 已解决的构建要点

- `hvigor/hvigor-config.json5` 的 `modelVersion` 必须与根 `oh-package.json5` 的 `modelVersion` 一致（`"5.0.0"`）。
- 必须存在 `AppScope/app.json5` 及其资源（`string.json` 的 `app_name`、`media/app_icon.png`）。
- OpenHarmony 使用 `runtimeOS: "OpenHarmony"`、数值 `compileSdkVersion: 12` / `compatibleSdkVersion: 12`。
- 多个 app 各自是独立的 hvigor 子工程，共享同一份下载工具链，互不干扰。
- NAPI 命名：CMake `add_library(gridcraft SHARED ...)` → `libgridcraft.so` → `import gc from 'libgridcraft.so'`，`napi_module.nm_modname = "gridcraft"`。
- GridCraft 的 `chrono` 在 OHOS 上引用 `OH_TimeService_GetTimeZone`，因此 `libgridcraft.so` 额外链接 `libtime_service_ndk.so`。
- C++ 编译使用 C++14（`std::string::data()` 为 const），NAPI 取参用 `&s[0]`。

## 签名说明

- CI 与本地均使用 **公开的 OpenHarmony 测试/debug 签名材料**（`signing/OpenHarmony.p12`、`rootCA.cer`、`subCA.cer`、`OpenHarmonyProfileRelease.pem`、`UnsgnedReleasedProfileTemplate.json`），通过 SDK 自带 `hap-sign-tool.jar` 离线生成 keypair → 应用证书 → 自签 profile（`profile.json` 写入实际 bundleName 与版本）→ 签名 `.hap`，随后执行 `verify-profile` 与 `verify-app`（均成功）。
- 该签名适用于支持 OpenHarmony 测试证书的 OpenHarmony 开发板 / 模拟器 / 开发者模式设备。**华为商用 HarmonyOS NEXT 正式版真机安装**需要华为开发者账号签发的发布/调试证书与 `.p7b` profile；届时只需替换 `signing/` 材料重签，无需重跑原生编译。

## 本地验证记录（2026-12-24）

- `cargo test`（host x86_64 Linux）：
  - `rust/gridcraft`：5 passed（算术/函数求值、单元格引用与文本函数、错误值、数字格式、函数目录）
  - `rust/cadcraft`：4 passed（直线∩圆、直线∩直线 + 偏移、三点圆弧、折线度量 + 样条）
  - `rust/soundcraft`：5 passed（插件注册表、正弦分析 LUFS/FFT、低通衰减、压缩器离线处理、归一化）
- 本地 WSL（同一份 OpenHarmony SDK + hvigor + Java 21）：
  - 三个 `.hap` 均 `assembleHap` 成功，经 `ohos_sign.py` 签名并 `verify-app success`；
  - 解包后 `libgridcraft.so` / `libcadcraft.so` / `libsoundcraft.so` 均为 `ELF64 AArch64`，`llvm-nm -D` 可见全部 `gc_*` / `cad_*` / `snd_*` 导出符号。
- GitHub Actions：见本仓库 Actions 运行记录（`Build ArtCraft OpenHarmony .hap`）。
- 第二批（2026-12-24）：
  - `cargo test`（host x86_64 Linux）：`rust/wordcraft` 5 passed（示例文档词数/大纲、插入+样式+删除往返、format/align 编辑原语、搜索全部命中、表格插入与错误输入）；`rust/photocraft` 4 passed（恒等/反相、9 算子栈含 Curves/GradientMap/Posterize 直方图与探针、modern Vibrance + Channel Mixer 单色、错误输入拒绝）；`rust/vectorcraft` 4 passed（7 种形状与变换/SVG/区域、布尔 union/difference 面积关系与开放路径拒绝、offset/outline/simplify、hit 测试 inside/outside/nearest/distance）；`rust/lightcraft` 3 passed（Standard 转换恢复场景、exposure/brightness/contrast 滑杆效果、单色预设与 tone/look/fade/glow 覆盖、未知预设报错）。
  - 本地 WSL 用 OpenHarmony SDK (`toolchain-ci/ohos-sdk` API 12) + CLT 5.0.11.100 `hvigorw assembleHap` 构建 4 个新 app 成功（ArkTS 编译通过）；`cargo build --release --target aarch64-unknown-linux-ohos` 产出各 staticlib；`ohos_sign.py` + Java 21 + `hap-sign-tool.jar` 离线签名并 `verify-app success`（wordcraft 本地实测，其余由 CI 发布后下载复核，见下）；解包复核 `ELF64 AArch64` 且 `NEEDED` 仅 `libace_napi.z.so` / `libhilog_ndk.z.so` / `libc++_shared.so` / `libc.so`，`llvm-nm -D` 可见 `wc_*` / `pc_*` / `vc_*` / `lc_*` 全部导出符号。
  - GitHub Actions：`workflow_dispatch` + `app_filter=wordcraft,photocraft,vectorcraft,lightcraft` 构建、签名、校验并发布 4 个独立 Release（tag `<app>-v<version>-ohos`）。
  - 未做：真机/模拟器安装与运行、ArkUI 页面渲染截图、aarch64 运行时端到端执行（桥接逻辑由 host 单测覆盖；ArkTS 仅通过编译器检查，未做视觉验证）。

## 第三批 3a（2026-12-25）：SolidCraft / FilmCraft / EffectCraft / DesignCraft

把 **SolidCraft**（`tangency-labs/solidcraft`）、**FilmCraft**（`storytold/filmcraft`）、**EffectCraft**（`storytold/effectcraft`）、**DesignCraft**（`storytold/designcraft`）四个应用的上游纯 Rust 核心 crate 交叉编译到 `aarch64-unknown-linux-ohos`，由 ArkUI 交互式工作台通过 C ABI → NAPI 驱动。**本轮上游源码不在本地下载**：`.github/workflows/build-hap.yml` 在 GitHub Actions runner 上调用 `scripts/ci_vendor.py`，用 `codeload.github.com` 下载各上游 tag 的 tarball（以及 `craft-libs` 指定 rev 的 tarball），再调用 `scripts/vendor_crates.py` 把选中的 crate + 路径依赖闭包 vendoring 到 `rust/<app>/vendor/`，然后交叉编译、`hvigorw assembleHap`、`ohos_sign.py` 签名校验并发布。

### 已发布 Release（每个 app 独立 tag，各带 `SHA256SUMS.txt`）

| App | 上游仓库 / tag | 已编译的上游核心 crate | Release tag | Asset | 大小 (bytes) | SHA256 |
|---|---|---|---|---|---|---|
| SolidCraft | `tangency-labs/solidcraft` `v0.71.0` | `solidcraft-color`、`solidcraft-display-units` | `solidcraft-v0.71.0-ohos` | `solidcraft-0.71.0-openharmony-arm64.hap` | 2 988 209 | `26a5b9a66570371f93fdba181e2b0047aae8bee5c20de21757bcef212d132894` |
| FilmCraft | `storytold/filmcraft` `v0.21.1` | `filmcraft-color`、`filmcraft-geom` | `filmcraft-v0.21.1-ohos` | `filmcraft-0.21.1-openharmony-arm64.hap` | 2 996 434 | `9d3b1d920bc789748161c43c80b60640363d9e2b15c5ca928cc5bb343b358241` |
| EffectCraft | `storytold/effectcraft` `v0.27.0` | `effectcraft-color`、`effectcraft-geom`（+ 传递的 craft-libs@`a754ce61`：`craft-color-transform`、`craft-color`、`craft-cms`） | `effectcraft-v0.27.0-ohos` | `effectcraft-0.27.0-openharmony-arm64.hap` | 7 468 684 | `28c6abe4d32d70393021812cde24cfdbb7d0cb00066c001396cfd2f6fb52237a` |
| DesignCraft | `storytold/designcraft` `v0.23.0` | `designcraft-color`、`designcraft-geom`（+ 传递的 craft-libs@`4b2db883`：`craft-cms`） | `designcraft-v0.23.0-ohos` | `designcraft-0.23.0-openharmony-arm64.hap` | 10 750 821 | `bbd63748160d72b7c0a409c06ef2d68f1ee1f3eacb2d3804aff1bbcd189bb783` |

Release 链接：<https://github.com/tzhazuma/artcraft-harmonyos/releases/tag/solidcraft-v0.71.0-ohos>、<https://github.com/tzhazuma/artcraft-harmonyos/releases/tag/filmcraft-v0.21.1-ohos>、<https://github.com/tzhazuma/artcraft-harmonyos/releases/tag/effectcraft-v0.27.0-ohos>、<https://github.com/tzhazuma/artcraft-harmonyos/releases/tag/designcraft-v0.23.0-ohos>。

Bundle name 统一为 `org.tzhazuma.artcraft.<app>`；`versionName` 取上游版本号数值（`0.71.0` / `0.21.1` / `0.27.0` / `0.23.0`），`versionCode` 分别为 `7100` / `2101` / `2700` / `2300`，`--min-api 12`。

### 各 App 的 ArkUI 工作台

- **SolidCraft Core**（`apps/solidcraft/.../Index.ets`）：参数化实体（box / triangular prism / cylinder，毫米单位）的正交投影 Canvas，边/顶点由 Rust bridge 计算；`yaw`/`pitch`、宽高深、分段数、小数位 Slider；形状 / 单位（`solidcraft_display_units::unit_scale` + `format_length`：mm、cm、m、in）/ 表面颜色（`solidcraft_color::hex::parse` / `format` / `srgb::decode8` / `encode8`）切换；读出体积/表面积（按显示单位缩放）、顶点与边数、sRGB↔线性色值。
- **FilmCraft Core**（`apps/filmcraft/.../Index.ets`）：时间线 Canvas（clip 矩形来自 `filmcraft_geom::Rect` + `Affine::scale` 布局，选中/播放头高亮、transition 标记）+ 时间码；clip 列表选择、播放头 Slider、`trim` / `split` / `transition +/-` / `ripple delete` / `append` 操作；调色预览 Canvas（48×27 程序生成场景，`filmcraft_color::srgb_to_linear` → 曝光/通道增益 → `linear_to_srgb` → `rgb_to_ycbcr`(Rec.709) → 饱和度 → `ycbcr_to_rgb`），exposure / contrast / saturation / temperature / tint / lift Slider 与平均色/亮度/裁切统计。
- **EffectCraft Core**（`apps/effectcraft/.../Index.ets`）：1–3 层图层栈合成到 36×24 预览 Canvas：每层可切颜色、混合模式（循环 `effectcraft_color::blend::BlendMode::ALL`，经 `blend_pixel` 合成，含 noise 参数）、位置 x/y、大小、旋转（`effectcraft_geom::Vec2::rotate_deg`）、feather（`Rect::inflate` + 距离衰减）、opacity；全局 grade（vivid / desaturate / warm / cool / invert，经 `rgb_to_hsl`/`hsl_to_rgb`/`rgb_to_hsv`/`hsv_to_rgb`）；`ec_adjust` 面板显示 `Rgba::from_hex` 归一化、HSL/HSV、luminance、预乘 alpha；3 个内置预设（neon / poster / glass）。
- **DesignCraft Core**（`apps/designcraft/.../Index.ets`）：画板 Canvas（square / classic / wide）绘制网格卡片，轮廓由 `designcraft_geom::{Rect, Affine::translate/rotate/scale, BezPath}`（kurbo）生成，颜色由 `designcraft_color::Color::lerp` 在起止色之间插值；columns / rows / span（跨列）/ margin / gutter / rotation / scale Slider，shape（rounded / rect / pill / ellipse）与起止色切换，参考线（margin / center-x / center-y）；和谐色板由 `dc_palette`（`Color::complement` / `invert` / `from_hsb`）给出。

### 已知限制

- **未在真机 / 模拟器上安装运行**，ArkUI 页面只通过 ArkTS 编译器检查，未做视觉验证；`.hap` 仅为静态与签名校验（`verify-app` + `unzip` + `readelf` + `llvm-nm`）。
- 使用**公开 OpenHarmony debug 签名材料**（`signing/`），与第一/二批相同；华为商用 HarmonyOS NEXT 正式版需替换为自有证书重签。
- 上游 **egui/eframe 桌面 UI 未包含**；只移植上表列出的核心 crate，其余 crate 未编译：
  - SolidCraft：`solidcraft-geom` / `solidcraft-math` / `solidcraft-kernel*` / `solidcraft-doc` 等依赖 `solidcore/`（SolidCore B-rep 内核）——该目录在 `v0.71.0` 的 GitHub tarball 中**不存在**（非 workspace 成员且未随包分发），因此改用上游零依赖的 `solidcraft-color` + `solidcraft-display-units`；实体网格与投影在 bridge 内生成，不是 B-rep/布尔运算。
  - FilmCraft：未编译 `filmcraft-time` / `filmcraft-project` / `filmcraft-edit` / `filmcraft-render` / 编解码与 `filmcraft-scopes`；时间线模型与时间码在 bridge 内实现，调色仅覆盖 `filmcraft-color` 的传输函数与 Rec.709 YCbCr 矩阵。
  - EffectCraft：未编译 `effectcraft-effects` / `render` / `keyframe` / `media` / `export` / `text` 等；合成是 `effectcraft_color::blend_pixel` 对 36×24 程序网格的逐像素混合。
  - DesignCraft：未编译 `designcraft-doc` / `compose` / `render` / `fonts` / `format`；布局是 bridge 内基于 `designcraft-geom` 的网格，不含文档模型与排版。
- 桥接 crate 源码内带有 `#[cfg(test)]` 单元测试（`rust/<app>/src/lib.rs`），但本轮 **未执行 host `cargo test`**（CI 只做 `aarch64-unknown-linux-ohos` 交叉编译）；交叉编译与运行期 ABI 由 `.hap` 内导出符号与签名校验间接验证。
- 第三批通过 CI-time vendoring 构建，`rust/<app>/vendor/` 不提交到仓库；`ci_vendor.py` 与 workflow 中固定的上游 tag / craft-libs rev 决定可复现性，`Cargo.lock` 未回写。
- workflow 的 `app_filter`：`all` 仍只构建第一批 + 第二批 7 个 app；`all3a` 构建本批 4 个；也可用逗号分隔列出任意子集（如 `solidcraft,filmcraft,effectcraft,designcraft`）。

### 第三批构建设施变更

- 新增 `scripts/ci_vendor.py`：在 runner 上 `urllib` 下载 `https://codeload.github.com/<owner>/<repo>/tar.gz/refs/tags/<tag>`（4 次重试），解包到 `$RUNNER_TEMP/ac3a-upstream/<app>`，再以固定参数调用 `scripts/vendor_crates.py`（EffectCraft/DesignCraft 额外带 `--extra-workspace https://github.com/storytold/craft-libs@<rev>=<checkout>`），并在 `rust/<app>/vendor-source.txt` 写入来源戳。
- `.github/workflows/build-hap.yml`：为 4 个新 app 增加 `BUNDLE` / `VERSION` / `VCODE` / `UPSTREAM_TAG` / `TITLE` / `CRATES` / `SYM_PREFIX`（`sc_` `fc_` `ec_` `dc_`）条目与 `UPSTREAM_REPO`；循环内对 `UPSTREAM_REPO` 有值的 app 先用 `gh api repos/<repo>/commits/<tag>` 解析 commit SHA（写入 Release notes），再运行 `ci_vendor.py`（每次 `rm -rf rust/<app>/vendor` 保证干净），随后与旧批次相同的交叉编译 → hvigor → 签名 → ELF/符号检查 → `gh release` 流程。未使用 `--locked`，`Cargo.lock` 由 runner 上的 cargo 解析生成。
- 依赖备注：EffectCraft `effectcraft-color` 依赖 craft-libs 的 `craft-color-transform`（并传递 `craft-cms`、`craft-color`）；DesignCraft `designcraft-color` 传递依赖 `craft-cms`。均为纯 Rust，无 `ring`/`openssl-sys`/`cmake` 构建。

### 本地验证记录（2026-12-25）

- 用 `curl` 经本地代理从 4 个 Release 下载 `.hap` 与 `SHA256SUMS.txt` 到 `/home/azuma/harmonyos/work/verify-b3a/<app>/`，逐一核对：本地 `sha256sum` == `SHA256SUMS.txt` == GitHub API asset `digest` == asset `size`（见上表）。
- 用 `/home/azuma/harmonyos/sdk5.0/unpacked/toolchains/toolchains/lib/hap-sign-tool.jar verify-app`（Java 21）复核：4 个 `.hap` 均返回 `verify-app success`（仅 WARN 缺少可选 `outproof` 参数）。
- `unzip -l`：4 个包均含 `ets/modules.abc` 与 `libs/arm64-v8a/lib<app>.so`；`readelf -h` 均为 `ELF64` + `AArch64`。
- `llvm-nm -D` 导出符号：`sc_catalog sc_free_string sc_solid sc_version`；`fc_catalog fc_free_string fc_grade fc_timeline fc_version`；`ec_adjust ec_catalog ec_free_string ec_render ec_version`；`dc_catalog dc_free_string dc_layout dc_palette dc_version`。
- 未做：真机/模拟器安装运行、ArkUI 视觉验证、host `cargo test`（CI 只做交叉编译）、aarch64 运行时端到端执行。

## 第四批 Batch 4（2026-12-25）：AniCraft / TextureCraft / MaterialCraft

把 **AniCraft**（`storytold/anicraft`）、**TextureCraft**（`storytold/texturecraft`）、**MaterialCraft**（`storytold/materialcraft`）的上游纯 Rust 核心 crate 交叉编译到 `aarch64-unknown-linux-ohos`，由 ArkUI 交互式工作台通过 C ABI → NAPI 驱动。**上游 commit 与 Android 构建严格对齐**（同一 tag、同一 commit）：

| App | 上游 tag | 固定 commit SHA（与 Android 构建一致） |
|---|---|---|
| AniCraft | `v0.3.0` | `e2e8a68d6791d088553fb295d6820f2eb72015b7` |
| TextureCraft | `v0.7.4` | `a9bcffc905db6ae3d9c421474ac21b5c3d692227` |
| MaterialCraft | `v0.5.0` | `c913d46dd0d04061be13b885212dc366e6a89123` |

CI 在构建每个 app 前先用 `gh api repos/<repo>/commits/<tag>` 解析 tag 的 commit，并与 `PINNED_COMMIT` 中固定 SHA 比对（不一致直接失败）；`scripts/ci_vendor.py` 改为**按 commit SHA 下载 tarball**（`https://codeload.github.com/<owner>/<repo>/tar.gz/<commit>`），`rust/<app>/vendor-source.txt` 同时记录 `tag=` 与 `commit=`。上游源码仍只在 GitHub Actions runner 上由 `ci_vendor.py` + `vendor_crates.py` vendoring，不提交到仓库。

### 已发布 Release（每个 app 独立 tag，各带 `SHA256SUMS.txt`）

| App | 上游仓库 / tag | 已编译的上游核心 crate | Release tag | Asset | 大小 (bytes) | SHA256 |
|---|---|---|---|---|---|---|
| AniCraft | `storytold/anicraft` `v0.3.0` | `anicraft-doc`、`anicraft-geom`、`anicraft-actions`、`anicraft-audio`（+ craft-libs `craft-palette@de97c35f`、`craft-mime`/`craft-image-codecs@f0f4758c`、`craft-audio@e2bf53f2` 及其传递依赖 `craft-codepage`、`craft-jpeg`、`craft-metadata`、`craft-tiff`、`craft-media`、`craft-xml`、`craft-heif`；共 15 个 crate） | `anicraft-v0.3.0-ohos` | `anicraft-0.3.0-openharmony-arm64.hap` | 21 093 479 | `67aadd38aa967d0effa0f6e6f942c89e14139d2add360ceb26405072bf3c7762` |
| TextureCraft | `storytold/texturecraft` `v0.7.4` | `texturecraft-texel`、`texturecraft-core`（共 2 个 crate，零 craft-libs 依赖） | `texturecraft-v0.7.4-ohos` | `texturecraft-0.7.4-openharmony-arm64.hap` | 3 605 013 | `6c5a40194586419e1637bdc03639e454903b3776508ab6524a87fcaf25ac7ff4` |
| MaterialCraft | `storytold/materialcraft` `v0.5.0` | `materialcraft-nodes`、`materialcraft-core`、`craft-texture`（craft-libs@`b8c29958`，并传递 `craft-font-catalog`、`craft-image-codecs`、`craft-exr`、`craft-hdr`、`craft-dds`、`craft-jpeg`、`craft-metadata`、`craft-tiff`、`craft-cms`、`craft-heif`、`craft-jxl`、`craft-video`、`craft-media`、`craft-snappy`；共 17 个 crate） | `materialcraft-v0.5.0-ohos` | `materialcraft-0.5.0-openharmony-arm64.hap` | 11 291 586 | `defe82498ca4e446036eb96f1d1b55820dac0fc26998e2c13379403c6cd004eb` |

Release 链接：<https://github.com/tzhazuma/artcraft-harmonyos/releases/tag/anicraft-v0.3.0-ohos>、<https://github.com/tzhazuma/artcraft-harmonyos/releases/tag/texturecraft-v0.7.4-ohos>、<https://github.com/tzhazuma/artcraft-harmonyos/releases/tag/materialcraft-v0.5.0-ohos>。

Bundle name：`org.tzhazuma.artcraft.anicraft` / `org.tzhazuma.artcraft.texturecraft` / `org.tzhazuma.artcraft.materialcraft`；`versionName` 取上游版本（`0.3.0` / `0.7.4` / `0.5.0`），`versionCode` 分别为 `300` / `740` / `500`，`--min-api 12`，`runtimeOS: OpenHarmony`。

### Bridge C ABI 与上游调用（Rust 侧计算，非 ArkTS 假算）

- **AniCraft**（`rust/anicraft`，静态库 `libanicraft_bridge.a` → `libanicraft.so`；导出 `ac_version`、`ac_catalog`、`ac_scene`、`ac_easing`、`ac_free_string`）：
  - `ac_scene` 用 `anicraft_doc::evaluate` / `sample::demo` / `sample::arm` / `sample::interactive` 在指定帧求值出真实 `DisplayList`，再用 `anicraft_geom::Path::flatten(&item.transform, 0.5)` 得到 stage 空间折线；fill（Solid / Linear / Radial 渐变，含 stops 与 `ColorTransform::apply`）与 stroke（颜色、宽度、alpha）一并序列化为 JSON。`ac_scene` 的 `doc:"editable"` 模式用上游 `Document`/`Layer`/`Keyframe`/`Element`/`Shape`/`Tween` 构造可编辑文档，由上游 timeline 求值器做关键帧插值（含 `Easing` 曲线），不是 bridge 自算插值。
  - `ac_easing` 调用 `anicraft_doc::Easing::from_name` / `Easing::CubicBezier` 的 `Easing::apply(t)` 采样整条曲线。
- **TextureCraft**（`rust/texturecraft`；导出 `tc_version`、`tc_catalog`、`tc_render`、`tc_free_string`）：
  - `tc_render` 在 96×96 texel 上：`texturecraft_texel::noise::{perlin,value,worley,cellular,fbm}` 生成两层程序化高度；用 `texturecraft_core::gradient_input::shape_gray` 做 balance/contrast/invert；用 `texturecraft_core::blend::{blend3,mix3}` 按所选 `BlendMode`（来自上游菜单，含 Overlay/Multiply/Screen 等）混合细节层；用 `curve_preset::CurvePreset::at` 整形；`gradient_input::ramp` 映射到调色板（线性空间）；`height_to_normal::HeightToNormal::{normal_for_size}` 由高度斜率算切线空间法线；每 texel 用 `StylizedLighting::library().shading(SunAndSky{DirectionalLight{azimuth,elevation,intensity,color},sky_intensity,diffuse_ao})` 的 `StylizedShading::shade(albedo, normal, [ao, curvature], &channels)`（`channel::Channel::ALL` 默认通道表，覆盖 Roughness/Metallic）做 Cook-Torrance 着色；AO/曲率由 bridge 对高度做 5×5 环绕模糊近似；`texturecraft_texel::linear_to_srgb` 转显示色。结果盒式降采样为 42×42 hex 网格。
  - `tc_catalog` 列出上游 `BlendMode::all()`、`CurvePreset::ALL`、noise/pattern/palette/view 选项。
- **MaterialCraft**（`rust/materialcraft`；导出 `mc_version`、`mc_catalog`、`mc_render`、`mc_free_string`）：
  - `mc_render` 直接调用 `materialcraft_nodes::find(id)` 的 `NodeDefinition::cook`（真实上游节点 CPU 实现），构造 `CookContext { w,h,seed,format:F32,inputs,params,resource,vars }` 串成节点链：`levels`（in_low/mid/high → out_low/high）→ `curve`（`materialcraft_core::Curve`）→ `blur` → `normal`（高度→切线法线）→ `gradient_map`（`Gradient` 调色板）→ `hsl` → `emboss`（albedo + 高度浮雕）→ `blend`（`materialcraft_nodes::ops::BLEND_MODES` 模式 + opacity，foreground=浮雕图 over background=渐变底色）→ `sharpen`，每个节点可在 UI 开关旁路；`craft_texture::Image` 作为图像缓冲。
  - `mc_catalog` 返回 `materialcraft_nodes::catalog()` 的节点总数与链上节点的 label/description/inputs/params，以及上游 `BLEND_MODES` 菜单。
  - lit 视图由 bridge 的 GGX Cook-Torrance 着色循环对上游 `normal`/`gradient_map` 输出逐 texel 计算（bridge 侧光照，bridge 侧 AO 为高度 5×5 模糊差），通道视图直接输出上游节点结果（albedo/normal/height/roughness/metallic/ao）。

### 各 App 的 ArkUI 工作台

- **AniCraft**（`apps/anicraft/.../Index.ets`）：16:9 Canvas 绘制 Rust 求值出的 DisplayList（折线 + 纯色/线性/径向渐变填充 + 描边）；帧 Slider + Play/Pause（`setInterval` 定时推进帧并每帧重新调用 `ac_scene`）+ Frame 0/Last；场景切换（Bounce demo / Arm rig / Interactive movie / Keyframe lab）；**缓动曲线编辑器**：独立 Canvas 画 `Easing::apply` 采样曲线与当前帧进度点，31 个上游命名预设 chips（Linear、QuadIn/Out/InOut、Back、Elastic…）+ 自定义 Cubic-Bezier 四滑块；**Keyframe lab**：K0..Kn chips 选择关键帧、`Add key @ frame` / `Delete key` 按钮、关键帧 frame 与 x/y/rotation/scaleX/scaleY Slider（每次改动都重新构造上游 Document 并求值）、球半径 Slider；图层/关键帧范围/DisplayList 条数读出。
- **TextureCraft**（`apps/texturecraft/.../Index.ets`）：336×336 Canvas 显示 42×42 Rust 像素预览（`fillRect` 逐格）；查看通道 chips（lit / albedo / normal / height / roughness / metallic / ao）；pattern（clouds/marble/wood/rings/cells/terrain）× noise base（7 种）；18 个上游 BlendMode chips；5 个调色板 chips；12 个 `CurvePreset` chips；Sliders：scale/frequency、octaves、seed、blend amount、balance、contrast、invert、normal intensity、roughness、metallic、sun azimuth、sun elevation、sun intensity、sky；**在 Canvas 上触摸/拖动即移动太阳方向**（x→azimuth，y→elevation）并重新由 `StylizedShading::shade` 着色；读出 height min/max/mean、normal peak 与实际使用的 pattern/noise/blend/curve/palette/view。
- **MaterialCraft**（`apps/materialcraft/.../Index.ets`）：336×336 Canvas 显示 48×48 预览；节点链 chips（Levels、Curve、Blur、Normal、Gradient map、HSL、Emboss、Blend、Sharpen）点击开关对应上游节点 cook；通道视图 chips（lit/albedo/normal/height/roughness/metallic/ao）；6 种源高度 pattern、5 个 gradient-map 调色板、16 个 `BLEND_MODES` 模式 chips；Sliders：frequency、warp、seed、contrast、mid、blur、sharpen、normal intensity、hue、saturation、lightness、emboss、emboss angle、blend opacity、roughness、metallic、light azimuth/elevation、sun、sky；**在 Canvas 上触摸/拖动移动光源**重算 GGX 预览；读出节点 cook 链（实际执行的节点 label 顺序）、texel 尺寸、height 范围、roughness/metallic 与上游节点定义总数。

### 已知限制

- **未在真机 / 模拟器上安装运行**，ArkUI 页面只通过 hvigor 的 ArkTS 编译器检查，未做视觉验证；`.hap` 仅做签名与静态校验（`verify-app` + `unzip` + `readelf` + `nm` + `SHA256SUMS`/API digest 比对）。
- 使用**公开 OpenHarmony debug 签名材料**（`signing/`），与前三批相同；华为商用 HarmonyOS NEXT 正式版需替换为自有证书重签。
- 上游 **egui/eframe 桌面 UI 未移植**；下列 crate 未编译：
  - AniCraft：只编译 `anicraft-doc`/`geom`/`actions`/`audio` 及其依赖；未编译 `anicraft-engine`（命令/撤销/文件格式）、`render`、`xfl`/`fla`/`svg`/`xml` 导入器、`text`、`plugins`、`gpu`、`guide`、`flamedia`、`cli`。Canvas 由 ArkTS 按 DisplayList 折线重绘（渐变按上游 stop 近似），位图填充项被跳过；编辑仅限 bridge 用上游类型构建的 Keyframe lab，不含完整命令/撤销引擎。`anicraft-doc` 体积较大（约 21 MB `.hap`）是上游 image/audio codec 传递依赖所致。
  - TextureCraft：未编译 `texturecraft-paint`（笔刷引擎）、`bake`、`compose`、`render`（wgpu）、`engine`、`formats`、`geom`、`automation`、`ui-egui`。程序化高度源 field 在 bridge 内生成，其余高度整形/混合/渐变/曲线/法线/着色均调用上游 crate；AO/曲率是 bridge 近似；预览为 42×42 降采样（非全分辨率纹理导出），不含笔刷绘制/烘焙/导出。
  - MaterialCraft：未编译 `materialcraft-eval`（图求值/缓存）、`formats`、`engine`、`render`（wgpu）、`automation`、`geom`。未使用 `Graph`/`Package` 图模型，而是通过公开的 `CookContext` 直接调用上游 `NodeDefinition::cook`；源高度 pattern 在 bridge 内生成，lit 视图的 GGX 光照循环在 bridge 内（基于上游 normal/albedo map），无图编辑器/烘焙/导出格式。
- 本轮为 batch 4 在 workflow 中新增了 `HOST_TEST` 表并**实际在 CI runner（x86_64）上运行 `cargo test`**（AniCraft 6 项、TextureCraft 5 项、MaterialCraft 5 项全部通过），通过后才进入 `aarch64-unknown-linux-ohos` 交叉构建；前 1–3a 批未受影响、未被重新构建。
- `scripts/vendor_crates.py` 修复了 workspace 继承依赖的 features 合并 bug（例如 `serde = { workspace = true, features = ["rc"] }` 现在会生成 `features = ["derive", "rc"]`），这是 AniCraft 上游 `anicraft-doc`/`anicraft-actions` 能编译通过的必要修复；对已有 1–3a 批无行为变化（它们不走 batch 4 的 vendoring 路径时特性合并结果相同或原本不需要该 extra features）。
- `scripts/ci_vendor.py` 为 3 个新 app 增加 `commit` 字段（按 commit SHA 下载 tarball），并保留旧 tag 路径给 3a 批；workflow `app_filter` 新增 `all4`（= `anicraft texturecraft materialcraft`），`all` 与 `all3a` 语义保持不变，逗号列表可直接包含新 app id。
- 上游 AniCraft 声明 `edition = "2024"` / `rust-version = "1.95"`；CI runner 的 stable（日志显示 `release: 1.101.0`）可正常编译。未生成/回写 `Cargo.lock`。

### 本地验证记录（2026-12-25）

- **CI**：run `51765463402`（job `160030239481`，`app_filter=anicraft,texturecraft,materialcraft`，`publish=true`），日志确认：
  - `[anicraft] upstream v0.3.0 -> commit e2e8a68d6791d088553fb295d6820f2eb72015b7`、`[texturecraft] upstream v0.7.4 -> commit a9bcffc905db6ae3d9c421474ac21b5c3d692227`、`[materialcraft] upstream v0.5.0 -> commit c913d46dd0d04061be13b885212dc366e6a89123`（与 `PINNED_COMMIT` 一致才继续）；
  - vendoring 15 / 2 / 17 个 crate；host `cargo test`：`6 passed` / `5 passed` / `5 passed`；
  - 三次 `hvigor ... BUILD SUCCESSFUL`、`verify-app success` 并发布 3 个 Release（digest 见上表）。
- **发布后回下载复核**（`/home/azuma/harmonyos/work/verify-oh-c1/verify.py`，经代理 `curl -C -` 下载到 `/home/azuma/harmonyos/work/verify-oh-c1/<app>/`）：
  - 本地 `sha256` == `SHA256SUMS.txt` == GitHub API asset `digest` == asset `size`（3/3 一致，数值见上表）；
  - `hap-sign-tool.jar verify-app`（Java 21）3/3 返回 `verify-app success`（仅 WARN 缺少可选 `outproof` 参数）；
  - `.hap` 均含 `ets/modules.abc` 与 `libs/arm64-v8a/lib<app>.so`；`readelf -h` 均为 `ELF64` + `AArch64`；
  - `nm -D --defined-only` 导出符号：`ac_version ac_catalog ac_scene ac_easing ac_free_string`；`tc_version tc_catalog tc_render tc_free_string`；`mc_version mc_catalog mc_render mc_free_string`；
  - `readelf -d` NEEDED 仅 `libace_napi.z.so`、`libhilog_ndk.z.so`、`libc++_shared.so`、`libc.so`（这三个 app 不需要 `libtime_service_ndk.so`）。
- **未做**：真机/模拟器安装与运行、ArkUI 页面渲染截图/视觉验证、aarch64 设备上的运行时端到端调用（bridge 逻辑由 host 单测覆盖；`.hap` 为静态与签名校验）。

## AniCraft 升级发布（2026-12-26）：wgpu 30 GPU 舞台 + OHAudio 真实扬声器输出

在保留上述历史发布（`anicraft-v0.3.0-ohos` 及其 asset 未改动）的前提下，复用并扩展 `rust/anicraft` bridge 与 `apps/anicraft` ArkUI 工程，新增独立 workflow app id **`anicraft-gpu`**（workflow 通过 `PROJECT` / `ASSET` / `RELEASE_TAG` 表让它复用 `apps/anicraft` 工程，输出独立 tag 与 asset 名），发布升级版 `.hap`：

| 项目 | 值 |
|---|---|
| Release tag | `anicraft-v0.3.0-ohos-gpu` |
| Asset | `anicraft-0.3.0-gpu-openharmony-arm64.hap`（31 482 475 bytes）+ `SHA256SUMS.txt` |
| SHA256（本地 / `SHA256SUMS.txt` / GitHub API digest 一致） | `7467c22b1d5ee950c53aaa6efe467d836419d9827376adf282883c32e745226e` |
| Release 链接 | <https://github.com/tzhazuma/artcraft-harmonyos/releases/tag/anicraft-v0.3.0-ohos-gpu> |
| 上游 pin | `storytold/anicraft` `v0.3.0` commit `e2e8a68d6791d088553fb295d6820f2eb72015b7`（与 Android GPU 构建同一 commit） |
| Bundle / version | `org.tzhazuma.artcraft.anicraft` / `versionName 0.3.0`、`versionCode 301`、`--min-api 12` |

### 新增上游 crate 与 vendoring

- 升级版额外交叉编译 **`anicraft-gpu`**（wgpu 30 compute tile-binned analytic coverage 舞台渲染器）与 **`anicraft-render`**（oracle 场景准备/着色器类型），以及新需要的 craft-libs 依赖：`craft-lottie@83cb1133`、`craft-svg@d20a8248`、`craft-html@f0f4758c`（仍带原有 `craft-palette@de97c35f`、`craft-mime`/`craft-image-codecs@f0f4758c`、`craft-audio@e2bf53f2`），共 vendored 24 个唯一 crate 目录（日志打印选择数 27，重复项复用首次拷贝）。
- **wgpu 30 无需 cfg patch**：`rustc --print cfg --target aarch64-unknown-linux-ohos` 显示 `target_env="ohos"`、`target_os="linux"`、`target_family="unix"`；因此 wgpu/wgpu-core 的 `target_os = "linux"` 后端依赖 cfg 自动命中，且 wgpu-hal 30.0.2 已显式带有 `#[cfg(target_env = "ohos")] Entry::load_from("libvulkan.so")` 与 EGL `target_env = "ohos"` 分支。因此未写/不需要 `[patch.crates-io]` 或 `patch_wgpu_ohos.py`；`ci_vendor.py` 只需增加 `gpu`（及 `render` 依赖闭包）和两个 craft-libs rev 的 tarball。
- `scripts/vendor_crates.py` 现在对跨 craft-libs rev 的同名 crate（`craft-xml`、`craft-image-codecs`）复用已复制的 vendored 目录（首次拷贝优先，日志记录 `reusing vendored ...`），避免两个同版本 path package 进入同一张依赖图导致 Cargo lockfile 冲突；`ci_vendor.py` 把 `gpu` 放在 crate 列表前面、并把 `--extra-workspace` 列表扩展到 5 个 rev。

### 新增 Bridge C ABI 与运行路径

- **GPU（Rust `rust/anicraft/src/gpu.rs`）**：`ac_gpu_render(input, &pixels, &len, &w, &h)` 构造/求值同一套 `anicraft_doc` Document → `DisplayList`，用 `anicraft_render::View::stage(&doc, 0.5)` 设定离屏尺寸与舞台背景，调用 `anicraft_gpu::GpuRenderer::new()`（首次会尝试 Vulkan/GLES 硬件 adapter，失败再试用 `GpuRenderer::software()`，两者均失败则缓存错误字符串）的 `render(&dl, &view, Output::Premul8)`，返回 `GpuFrame.premul8`（预乘 RGBA8）与 `stats`/`timings`/`entries`/`pieces`/`gpu_binned`/`adapter` 元数据 JSON；像素以泄漏 `Box<[u8]>` 传给 C++ 后由 `ac_free_bytes` 释放。**无窗口 surface/swapchain**，纯离屏 compute 渲染 + readback。任何 `GpuError`（如 `Unavailable`/`NeedsFull`）都返回 `ok:false` JSON 原因，不 panic；ArkUI 收到后回退到 CPU 向量 DisplayList 路径并显示错误文本。
- **OHAudio（Rust `rust/anicraft/src/audio.rs` + C++ `apps/anicraft/entry/src/main/cpp/ohaudio_bridge.cpp`）**：
  - Rust 用上游 `anicraft_audio::{Pcm::new, Voice, VoiceKind, Envelope, EnvPoint, MixOptions, mix}` 按文档关键帧起点生成节拍：合成 24 kHz 单声道 thump、48 kHz 单声道 chime 与 110 Hz pad，再经上游 `mix` 混成 48 kHz 双声道（thump 走 Hermite 重采样，pad 带包络）并量化成 S16LE 循环 PCM；`ac_audio_play` / `ac_audio_pause` / `ac_audio_resume` / `ac_audio_stop` / `ac_audio_status` 返回 JSON（采样率/声道/帧数/秒数/voice 数/peak/rms/OHAudio state/code/错误及回调计数）。
  - C++ 侧用真实 NDK OHAudio 头文件：`OH_AudioStreamBuilder_Create(AUDIOSTREAM_TYPE_RENDERER)` → `SetSamplingRate(48000)` / `SetChannelCount(2)` / `SetSampleFormat(AUDIOSTREAM_SAMPLE_S16LE)` / `SetEncodingType(AUDIOSTREAM_ENCODING_TYPE_RAW)` / `SetLatencyMode(NORMAL)` / `SetRendererInfo(AUDIOSTREAM_USAGE_MUSIC)` / `SetRendererCallback(...OnWriteData)` → `GenerateRenderer` → `OH_AudioRenderer_Start`；`WriteData` 回调从循环 PCM 缓冲按 `length` 填满 int16 立体声（耗尽时循环回绕并统计 underflow），提供 `an_ohaudio_start/set_pcm/pause/resume/stop/state_code/frames_played/callbacks/underflows/error_copy` 给 Rust `extern "C"` 调用。CMake `target_link_libraries(anicraft PUBLIC ... ohaudio ...)` 链接 sysroot 中的 `libohaudio.so`。
  - NAPI (`napi_init.cpp`) 新增 `gpuRender(input) -> { meta, pixels: ArrayBuffer, width, height }` 与 `audioPlay/audioPause/audioResume/audioStop/audioStatus`；ArkTS `Index.ets` 新增 “GPU wgpu / CPU 对照” 切换与状态行（`image.createPixelMapSync(pixels, {RGBA_8888, PREMUL})` + `ctx.drawImage(PixelMap, ...)`）、音频“播放声音 (OHAudio) / 暂停 / 继续 / 停止 / 刷新音频状态”按钮与实时状态/已播放帧数/callbacks/underflows 显示；播放时 `tick()` 每帧刷新音频计数。
- **GPU/音频运行时能力来自真实上游库**：`.so` 中保留 wgpu 30 的 WGSL compute 着色器（strings 可见 `// AniCraft GPU stage: fine rasterization`、`@compute @workgroup_size(16, 16)`、`ANICRAFT_GPU_BINNING`、`anicraft-fine`）以及 `libvulkan.so` / `libEGL.so` 动态加载字符串；`readelf -d` 的 `DT_NEEDED` 含 `libohaudio.so`；`nm -D` 含 `OH_AudioStreamBuilder_Create` 等未定义引用与 `an_ohaudio_*` / `ac_gpu_render` / `ac_audio_*` 导出符号。

### 验证记录与诚实限制

- **CI**：run `51907217414`（job `160483988888`，`app_filter=anicraft-gpu`、`publish=true`），日志确认：`[anicraft-gpu] upstream v0.3.0 -> commit e2e8a68...`（与 `PINNED_COMMIT` 一致）；vendoring 成功（27 条选择 / 24 个唯一目录，含 `craft-lottie`、`craft-svg`、`craft-html`，同名复用 `craft-xml`/`craft-image-codecs`）；**host x86_64 `cargo test`：9 passed; 0 failed**（原有 6 项 + 新增音频 3 项：`upstream_mix_produces_real_non_silent_stereo_pcm`、`editable_scene_audio_is_deterministic_and_bounded`、`audio_status_reports_platform_and_counters`；主机上不初始化 wgpu adapter）；`aarch64-unknown-linux-ohos` 交叉编译 `Finished release profile`；`hvigorw assembleHap` 成功；`ohos_sign.py` `verify-app success`；ELF/符号检查通过：`ac_version` 等 `ac_*` 导出、`ac_gpu_render`/`ac_audio_play`/`an_ohaudio_start` 存在、`U OH_AudioStreamBuilder_Create`、`DT_NEEDED libohaudio.so`、`libvulkan.so` 字符串存在；随后创建新 Release `anicraft-v0.3.0-ohos-gpu`（并确认旧 `anicraft-v0.3.0-ohos` release 及其 asset digest `67aadd38...` 未变）。
- **本地回下载复核**（干净目录 `/home/azuma/harmonyos/work/upg-ani-oh/verify/`，先 `rm -rf` 再无续传下载）：本地 `sha256` = `7467c22b...` == `SHA256SUMS.txt` == GitHub API asset `digest`；`hap-sign-tool.jar verify-app`（Java 21）返回 `verify-app success`；`unzip` 提取 `libanicraft.so` 为 `ELF64 LSB shared object, ARM aarch64`，`DT_NEEDED` 含 `libohaudio.so`、`libace_napi.z.so`、`libhilog_ndk.z.so`、`libc++_shared.so`、`libc.so`；`llvm-nm -D` 可见 `ac_version`/`ac_gpu_render`/`ac_free_bytes`/`ac_audio_play/pause/resume/stop/status`/`an_ohaudio_start/set_pcm/stop` 与 `U OH_AudioRenderer_Start/Pause/Stop/Release`、`U OH_AudioStreamBuilder_Create`；`strings` 可见 `libvulkan.so`、`libEGL.so`（及 `.1` fallback）和 `anicraft-gpu` WGSL compute 着色器标记。
- **诚实限制**：
  - **GPU 运行时未在真机验证**：`GpuRenderer::new()`/`software()` 的 adapter 创建、Vulkan/GLES 驱动加载与 `render()` 在 HarmonyOS 真机/模拟器上尚未实际运行；CI 只验证交叉编译、链接（`libvulkan.so`/`libEGL.so` 由 wgpu-hal dlopen）与符号/字符串，适配失败时 UI 会显示 `request_adapter`/GPU 错误文本并回退 CPU 向量路径。
  - **OHAudio 运行时未在真机验证**：已链接真实 `libohaudio.so` 并实现 `OH_AudioStreamBuilder`/`OH_AudioRenderer`/`OnWriteData` 完整调用链，但未经真机扬声器播放验证；`cargo test` 只覆盖上游 `anicraft-audio` 混音/重采样输出为非静音 48 kHz 立体声 PCM 及状态 JSON，不覆盖实际 OHAudio 回调。
  - 未在设备上做 ArkUI 页面/`PixelMap`/`drawImage` 视觉验证；`libanicraft.so` 被 native 构建 strip 但仍导出所需动态符号。
  - 未编译/使用上游 egui 桌面 UI、`anicraft-engine`、导入导出器等；GPU 路径使用上游 `GpuRenderer` 的自带 headless device（不复用窗口 swapchain），音频源是通过上游 `anicraft-audio::mix` 混合的节拍/铺底音色，不是文档内嵌音频轨解码（`anicraft-audio::decode` 未涉及）。
