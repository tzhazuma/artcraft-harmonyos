# artcraft-harmonyos

把 **ArtCraft 第一批应用**（GridCraft / CADCraft / SoundCraft）的真实上游 **Rust 核心逻辑**交叉编译到 `aarch64-unknown-linux-ohos`，封装成 OpenHarmony / HarmonyOS 原生 `.hap`（ArkUI 页面 + OHOS NDK NAPI 原生库，arm64-v8a），并由 **GitHub Actions** 完成交叉编译、`hvigorw assembleHap`、离线签名与发布。

## 范围说明（请先读）

- **包含什么**：每个应用的上游 Rust 核心 crate 源码（vendored，见下）+ 一个薄 C ABI bridge crate + 手写 ArkUI (ArkTS) 前端页面 + C++ NAPI 绑定（`lib<app>.so` 链接 Rust staticlib）。
- **不包含什么**：上游的 `egui`/`eframe` 桌面 UI、桌面窗口/文件对话框/打印等外壳**没有移植**。这些 `.hap` 是「ArkUI 前端驱动交叉编译后的上游 Rust 核心」，**不是**桌面应用 UI 的移植。
- **验证状态**：每个 bridge 在本机跑过 `cargo test`（真实调用上游核心 API）；三个 `.hap` 在本地 WSL 与 GitHub Actions 上均完成构建、签名（`verify-app` 通过）与 ELF/符号静态检查。**尚未在真机 / 模拟器上安装运行，ArkUI 页面未在设备上做视觉验证。**

## 已发布 Release（每个 app 独立 tag，避免并发覆盖 SHA256SUMS）

| App | 上游仓库 / tag | 上游 commit | 已编译的上游核心 crate | Release tag | Asset |
|---|---|---|---|---|---|
| GridCraft | `storytold/gridcraft` `v0.20.0` | `fc9fd456b70041e7beced6d295085b83349c3ea3` | `gridcraft-core`、`gridcraft-formula`、`gridcraft-functions`、`gridcraft-numfmt`、`gridcraft-model`、`gridcraft-math`（+ crates.io `ratex-* =0.1.14`）、`gridcraft-calc` | `gridcraft-v0.20.0-ohos` | `gridcraft-0.20.0-openharmony-arm64.hap` |
| CADCraft | `storytold/cadcraft` `v0.22.1` | `298515c692d8e90ad93683275c3fbb76b3a4a687` | `cadcraft-geom` | `cadcraft-v0.22.1-ohos` | `cadcraft-0.22.1-openharmony-arm64.hap` |
| SoundCraft | `storytold/soundcraft` `v0.21.0` | `8e700934fd37f74377b21d8625329ac517012e54` | `soundcraft-dsp` | `soundcraft-v0.21.0-ohos` | `soundcraft-0.21.0-openharmony-arm64.hap` |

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

上游 workspace 使用 `version.workspace = true`、`[lints] workspace = true`、intra-workspace `path` 依赖以及大量 `craft-libs` git 依赖（含 egui/桌面/自动化等）。本仓库**只挑选依赖为纯 crates.io 的核心 crate**，用 `scripts/vendor_crates.py --upstream <checkout> --crates ... --out rust/<app>/vendor` 复制：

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

## 构建流程与 CI

`.github/workflows/build-hap.yml`（`workflow_dispatch`，输入 `app_filter` = `all` 或逗号分隔的 `gridcraft,cadcraft,soundcraft`，`publish` 默认 true；`permissions: contents: write`）：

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
- 未做：真机/模拟器安装与运行、ArkUI 页面渲染截图、aarch64 运行时端到端执行（桥接逻辑由 host 单测覆盖）。
