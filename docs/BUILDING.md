# 编译、运行和开发文档

给想自己编译 BAE、或者参与开发的人看。只想用 BAE 的话，回到[首页](../README.md)下载安装包就行。

## 开发文档

- [产品愿景与需求](VISION.md)
- [技术架构](ARCHITECTURE.md)
- [工作流拆分与分支](WORKSTREAMS.md)（每个分支的任务书在 [docs/workstreams/](workstreams/)）
- [给开发 Agent 的规则](../AGENTS.md)

## 准备

- 用 [rustup](https://rustup.rs) 安装 Rust。工具链版本固定在 `rust-toolchain.toml`（Rust 1.100，带 rustfmt、clippy 和 aarch64-apple-darwin / x86_64-pc-windows-msvc 两个目标），第一次运行 `cargo` 时会自动安装。
- macOS 12 及以上：安装 Xcode 命令行工具（`xcode-select --install`）。
- Windows 10 21H2 及以上 / Windows 11（x64）：安装 Visual Studio Build Tools 的「使用 C++ 的桌面开发」（MSVC 和 Windows SDK）。
- Android（arm64，构建主机为 Linux）：Android NDK（设置 `ANDROID_NDK_HOME`）、Android SDK Build-Tools、JDK 17，以及 `clang`、`libclang-dev`、`nasm`、`ninja-build`、`meson`。详见下文「Android 构建和打包」。

## 常用命令

```sh
cargo run -p bae                         # 打开界面（工作区默认成员就是 bae，所以 cargo run 也可以）
cargo run -p bae -- --headless           # 不开窗口运行（批处理 / CI）
cargo run -p bae -- gpu-info             # 显卡、后端、特性和限制
cargo run -p bae -- gpu-info --json      # 同上，输出 JSON
cargo run -p bae -- --smoke-test 60      # 渲染 60 帧后退出（冒烟测试）
cargo run -p bae -- --version

cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all

cargo xtask size                         # release 构建 + 体积报告，并对照 tools/size-budget/budget.toml 检查
cargo xtask dist                         # 打包：macOS 生成 ad-hoc 签名的 BAE.app 和 DMG，Windows 生成 zip
cargo xtask bench                        # 性能基准入口（criterion）
```

- `cargo xtask size`：M0 阶段应用本体（strip 后的 release 可执行文件）的预算是 15 MB（按 MiB 计，见 [技术架构](ARCHITECTURE.md) 第 11 节和 `tools/size-budget/budget.toml`），超出就失败。装了 cargo-bloat（`cargo install cargo-bloat`）时会附带按 crate 的体积分解。新增依赖的 PR 要写明这个命令给出的体积变化。
- `cargo xtask dist` 的产物在 `<target 目录>/dist/`。macOS 包组装好后用 ad-hoc 签名（`codesign --sign -`，必须在 macOS 上打包），并用 `codesign --verify --deep --strict` 校验；它没有经过公证，第一次打开要到“系统设置 ▸ 隐私与安全性”里点“仍要打开”。Windows 的 exe 没有签名。安装器、Developer ID 签名和公证以后再做。
- 试自动更新要用自己的假发布页和密钥：编译时设 `BAE_UPDATE_RELEASES`、`BAE_UPDATE_KEY`，打包加 `--for-trying-updates`。不加这个选项时，两个变量有一个设着，或者程序是带着它们编出来的，`dist` 就停下来：那样的包会从别的地方更新，不能给别人。
- 发布前签名：`cargo xtask sign <这次的包>… --from <放着前几版包的文件夹>`。每个包旁边生成 `.sig`；前几版里的每一版再生成一个差分包（`BAE-0.2.8-from-0.2.7-….zip`，约为整包的十分之一），当场拼一遍、和整包逐个文件比过才算数。上传前后各跑一次 `cargo xtask verify <包>…`：照 BAE 安装前的规矩、用程序里的公钥看每个 `.sig`，缺了或者验不过就停，并说明是哪个包；不需要私钥。`.sig` 和差分包都要一起传到发布页，再照原名搬到 rimlight.studio 的 `bae/releases/download/v<版本>/`，最后把那里的 `bae/releases/latest`（一个只写版本号的文本）改成新版本；没传差分包也能更新，只是下载整包。DMG 要在 macOS 上做，zip 在哪里都行。带前三版就够，更旧的会自己下整包。
- 运行 `cargo xtask help` 查看全部参数。

## Android 构建和打包

需要 Android NDK、Android SDK（Build-Tools 和 platform；脚本选最新的 Build-Tools，默认用 `android-35`）、JDK 17，以及上表列出的 Android 依赖。首次构建：

```sh
rustup target add aarch64-linux-android
source tools/android/env.sh aarch64
bash tools/media/build-ffmpeg-android.sh aarch64
cargo build --release --locked -p bae-android --target "$RUST_TARGET"
VERSION_CODE=1 bash tools/android/package.sh aarch64
```

- 触控测试分支输出 `target/dist/BAE-Touch-<版本>-android-arm64-v8a.apk`。`apps/bae-android` 是 NativeActivity 加载的 cdylib，链接同一份 `bae-shell`；`apps/bae/android` 是 Activity、清单和资源。
- 应用名为 BAE Touch。打包时仅把应用 ID 改为 `dev.bae.touch`，Java 类和 JNI 符号仍使用 `dev.bae.port`。可与原版并排安装，文件访问权限、最近工程和设置独立。两个应用仍可读写同一个共享工程，试用时请先另存副本。
- 自动模式按启动时窗口短边判断：小于 600 dp 使用触控界面，其他情况使用经典界面。用「菜单 → 界面」切换自动、触控、经典。触控界面竖屏上方看画布、下方编辑，横屏左右分区。手机默认横屏；「菜单 → 设置」首屏可选横屏、竖屏或跟随系统，选择会保存。
- 崩溃诊断：「设置」首屏的「分享诊断日志」会打包最近的日志、崩溃报告与设备/GPU 信息；Android 原生信号（SIGSEGV 等）崩溃时，下次启动会由纯 Java 恢复界面直接提供分享入口，无需先进入编辑器。分享包会脱敏常见绝对路径，不包含工程和素材内容。
- APK 里带 FFmpeg 解码组件（`tools/media/build-ffmpeg-android.sh`）：项目还没有 Android 的系统解码器。它用 LGPL 共享库，不静态链接。
- 第一次启动会申请「所有文件访问权限」，因为工程按文件路径引用素材，Android 的文档选择器返回的 content URI 不够用。
- 默认用生成的调试密钥签名，只用于开发和测试；正式发布前要配置自己的密钥（`ANDROID_KEYSTORE` / `ANDROID_KEYSTORE_PASSWORD`）。
- `apps/bae-android` 只在 Android 目标上编译出 `libbae_android.so`；桌面构建和测试不会链接它。

## 环境变量

| 变量 | 作用 |
|---|---|
| `BAE_LOG` | 日志过滤，例如 `info,bae_gpu=debug`。命令行 `--log` 优先于它；都没设置时再看 `RUST_LOG` |
| `BAE_LOG=info,bae::pace=debug` | 查“播放卡在第几帧”：每个迟到的帧一行（第几帧、时间码、隔了多少毫秒、画了多久、等素材多久、窗口最长多久没刷新），停止播放时一行列出全部间隔 |
| `BAE_HOME` | 把配置、数据、缓存、日志、插件目录都放到这一个目录下（便携模式、测试） |
| `BAE_FFMPEG_DIR` | Android：FFmpeg 解码组件目录；不设置时看应用数据目录下的 `Decoders/ffmpeg` |
| `BAE_GPU_BACKEND` | 指定图形后端：`metal`、`dx12` 或 `vulkan`（`vulkan` 需要用 `--features bae-gpu/vulkan` 构建） |
| `BAE_GPU_ADAPTER` | 只用名字里包含这段文字的显卡（不区分大小写）；`software` 表示软件光栅器（WARP 等） |
| `BAE_GPU_POWER` | 显卡偏好：`high`（独显，默认）或 `low`（集显） |
| `BAE_GPU_VALIDATION` | `1` 打开、`0` 关闭图形 API 校验层（Metal 校验层 / D3D12 调试层）；debug 构建默认打开 |
| `BAE_GPU_MEMORY` | 把显卡当成只有这么多显存（MiB），用来在大显卡上试小显卡，比如 `2007` 就像 MX150。只会当小，不会当大；不到 3.5 GB 时走小显卡的做法（`bae_gpu::small_card`） |
| `BAE_LOG=info,bae::gpu_memory=debug` | 每两秒列一次显存用在哪（按贴图和缓冲的名字归类，Windows），和 BAE 的上限、额度、借了多少电脑内存 |
| `BAE_FRAME_MEMORY` | 一帧的图层图最多占多少显存（MiB），超过就分批合成；`off`：从不分批。不设时：显存和系统共用的机器是显存限额的八分之一、最多 512 MiB，独立显卡是限额的八分之一。用来对比速度和排查问题 |
| `BAE_GPU_EDGES` | 图层边上的取样：`load` 逐格读，`filter` 用显卡自己的取样。不设时软件光栅器逐格读，真显卡用自己的取样；这个变量用来在同一台机器上比较两种 |
| `BAE_NATIVE_FLOATING` | `0`：浮动面板画在主窗口里（macOS 默认是独立的系统窗口，出问题时用它退回）；`1`：在 Windows 上试用独立的系统窗口（还没在实机上验证）。见 [崩溃修复与安全模式](user/crash-recovery.md#浮动面板窗口出问题时) |

## 日志和崩溃报告

每次运行在用户日志目录里写一个 `bae-<UTC 时间>-<进程号>.log`，崩溃报告在它下面的崩溃目录：

- macOS：`~/Library/Logs/BAE/`，崩溃报告在 `~/Library/Logs/BAE/Crashes/`
- Windows：`%LOCALAPPDATA%\BAE\Logs\`，崩溃报告在 `%LOCALAPPDATA%\BAE\Logs\Crashes\`
- Android 触控测试版：`Android/data/dev.bae.touch/files/logs/`（`BAE_HOME` 是上一级 `files/`），崩溃报告在 `logs/crashes/`
- 设置了 `BAE_HOME` 时：`<BAE_HOME>/logs/` 和 `<BAE_HOME>/logs/crashes/`

完整的目录表（配置、缓存、插件目录等）见 `crates/bae-platform/src/dirs.rs`。

## 构建配置

- debug 构建里所有第三方依赖按 `opt-level = 2` 优化（根 `Cargo.toml` 的 `[profile.dev.package."*"]`），工作区自己的 crate 不优化、带行号信息。第一次构建慢一些，但 wgpu / egui / vello 在 debug 下也够流畅，日常开发用 debug 构建即可。
- release 构建用 fat LTO、`codegen-units = 1` 并去掉符号，构建时间较长，主要给 `cargo xtask size` / `dist` 和性能测试用。
- GitHub Actions 的 Android 构建用 thin LTO 和 16 个 codegen units（`CARGO_PROFILE_RELEASE_*` 环境变量），因为 16 GB 的托管 runner 跑不动默认的 fat LTO。本地发布构建仍用根 `Cargo.toml` 的配置。

## 相关文档

- [依赖版本规范](spec/dependencies.md)：每个依赖为什么是这个版本、开了哪些 feature、怎么升级，以及「只有一个 wgpu」的约束。
- [应用外壳](spec/app-shell.md)：`apps/bae` 的启动流程、窗口和事件循环、模块注册。
