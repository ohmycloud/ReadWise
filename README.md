# ReadWise (NSH)

专注英文原版阅读的跨平台原生注音阅读器 · 使用纯 **Rust** + **[NSH](https://nsh.dev) (`0.9.0`)** 构建。

- 桌面端（macOS / Windows / Linux）采用暖纸编辑部风格（Warm Editorial）
- Android 手机端采用 **Material Design 3**（Warm Editorial M3 · 暖宣纸 × 赭石赤陶）与标准通栏底部导航栏
- 与 `readwise-makepad` **100% 共享 SQLite v6 数据库格式**，书库、阅读进度、笔记、高亮、生词本与设置完全离线且互通

---

## 核心特性

- **分层智能注音（Ruby Gloss）**：按英语水平（`A1`–`C2`）或自定义词表（`C3`，支持导入有道生词本）只标注超纲词；点击注音词即弹离线音标/词典词卡，支持发音、加入生词本或一键「标为已认识」。
- **纸本级阅读排版**：
  - 支持 **EPUB** 与 **PDF**（内置离线 Typst 数学公式与矢量插图投影）
  - 支持 6 套护眼主题、单/双栏切换、左右滑动 / 仿真翻页 / 上下滚动、专注模式（Focus Mode）、中英文排版优化、代码块语法高亮与超宽横滑
  - 支持脚注 / 图表 / 表格就地浮层预览，不打断当前阅读位置
- **右侧 / 中缝彩色短横线笔记**：
  - 单栏贴屏幕最右侧、双栏贴中缝两侧排列，零缝隙归一化总长（多笔记按字数比例分配，悬停手风琴放大并浮现两行摘要预览，同时高亮对应原文）
  - 笔记粗细可在阅读设置与全局设置中实时调节；支持章节笔记顺序巡检（`‹ 1/N ›` / 快捷键 / 卡片横滑）、5 色墨水筛选与一键 Markdown 导出
- **生词本、FSRS-5 复习与阅读统计**：保留原句上下文、FSRS-5 间隔重复复习、每日阅读时长直方图与词汇学习分布直方图。
- **选中文本伴读 & AI 对话**：选中任意词句即可浮层「问 AI / 解释 / 释义 / 高亮 / 记笔记 / 复制 / 朗读 / 更多」，兼容 OpenAI 协议远程模型与本地 `llama.cpp` 模型，并支持自定义 AI 技能。
- **局域网 Wi-Fi 传书**：同一局域网下手机与电脑通过浏览器批量传书，无需数据线。

---

## 快速开始（桌面端）

### 环境要求

- Rust 工具链（Edition 2024，推荐通过 `rustup` 安装）
- `nsh` CLI（`0.9.0`）

### 运行、检查与测试

```bash
# 运行桌面版
nsh run

# 静态与配置检查（0 warning）
nsh check -v

# 运行核心业务逻辑与界面回归测试（包含桌面端 + Android M3 无头测试）
cargo test -p readwise-core
cargo test -p readwise
```

> 说明：`readwise-math` 依赖本地 PDF 回归样本，日常测试直接运行 `cargo test -p readwise-core && cargo test -p readwise` 即可。

---

## Android 打包与真机安装

项目内置了一键打包与真机部署脚本 [`scripts/package_android.sh`](scripts/package_android.sh)，封装了 `nsh package --target android`、SDK / NDK / 原生 arm64 JDK 自动探测、APK 签名、`adb` 安装与主 Activity 拉起。

### 应用元信息（`nsh.json`）

| 字段 | 值 |
| --- | --- |
| 应用名 | `ReadWise` |
| 包名（Application ID） | `org.ohmycloud.readwise.nsh` |
| 主 Activity | `org.ohmycloud.readwise.nsh/com.longbridge.nsh.AppActivity` |
| 默认版本 | `1.0.0`（`build: 1`） |
| 输出产物 | `target/dist/ReadWise-android-<abi>-<version>.apk`（及 `.sha256`） |

### 常用命令

```bash
# 1. 一键打包、签名、安装到已连接手机并自动打开（最常用）
./scripts/package_android.sh --launch

# 2. 仅打包并输出到 target/dist/（不安装）
./scripts/package_android.sh

# 3. 打包并安装到手机（不自动打开）
./scripts/package_android.sh --install

# 4. 跳过编译，直接把 target/dist/ 已有 APK 安装并拉起
./scripts/package_android.sh --install-only --launch

# 5. 多台设备同时连接时，指定目标设备序列号
./scripts/package_android.sh --serial <device_serial> --launch

# 6. 构建 Google Play 上架用的 Release AAB
./scripts/package_android.sh \
  --format aab \
  --keystore /path/to/release.keystore \
  --key-alias readwise \
  --keystore-password '<password>'
```

### 命令行参数一览

| 参数 | 说明 |
| --- | --- |
| `--install` | 通过 `adb` 将签名后的 APK 安装到已连接手机 |
| `--launch` | 安装后自动拉起 ReadWise（自动隐含 `--install`） |
| `--install-only` | 跳过编译，直接安装 `target/dist/` 中已有 APK（隐含 `--install`） |
| `--serial <id>` | 指定目标 Android 设备序列号 |
| `--abi <abi>` | 目标架构：`arm64-v8a`（默认，亦兼容 `aarch64`）、`armeabi-v7a`、`x86_64` 或逗号分隔列表 |
| `--format <apk\|aab>` | 输出格式：`apk`（默认）或 `aab` |
| `--keystore <path>` | Release 签名 Keystore 路径 |
| `--key-alias <alias>` | Keystore 中的密钥别名 |
| `--keystore-password <pass>` | Keystore 密码 |
| `-v, --verbose` | 打印详细的 `nsh` / `cargo` 构建日志 |
| `-h, --help` | 显示脚本帮助信息 |

### 环境变量

如不想每次传参，可通过环境变量覆盖默认值：

| 环境变量 | 说明 |
| --- | --- |
| `READWISE_ANDROID_SDK_PATH` / `ANDROID_HOME` / `ANDROID_SDK_ROOT` | Android SDK 路径（需包含 `ndk/` 与 `platforms/`） |
| `ANDROID_NDK_HOME` / `ANDROID_NDK_ROOT` / `NDK_HOME` | Android NDK 路径（留空时自动选择 SDK 下最新版本） |
| `READWISE_ANDROID_SERIAL` / `ANDROID_SERIAL` | 默认目标设备序列号 |
| `READWISE_ANDROID_ABI` | 默认 ABI（默认 `arm64-v8a`） |
| `READWISE_ANDROID_FORMAT` | 默认格式（`apk` 或 `aab`） |
| `READWISE_ANDROID_KEYSTORE` | 默认 Release Keystore 路径 |
| `READWISE_ANDROID_KEY_ALIAS` | 默认 Key 别名 |
| `NSH_KEYSTORE_PASSWORD` / `READWISE_ANDROID_KEYSTORE_PASS` | Keystore 密码 |
| `JAVA_HOME` | 指定 JDK 路径（须与本机 CPU 架构一致） |

### 环境准备与常见问题排查

1. **Rust Android 目标**：脚本会自动检测并运行 `rustup target add aarch64-linux-android`（或对应 ABI 目标），无需手动配置。
2. **Apple Silicon Mac 上的 JDK 架构问题**：若本机默认 JDK 为 `x86_64` 且未安装 Rosetta，Android `apksigner` 会报 `Bad CPU type in executable`。`scripts/package_android.sh` 会自动探测并验证 `java -version`，优先切换到原生 `arm64` JDK（如 `/opt/homebrew/opt/openjdk`）。若本地尚未安装，执行 `brew install openjdk` 即可。
3. **手机端准备**：在手机「开发者选项」中开启 **USB 调试**（部分机型还需开启「USB 安装」），连接电脑后用 `adb devices` 确认设备状态为 `device`。
4. **首次构建时间**：首次 Android Release 交叉编译 `libnsh.so` 约需数分钟，后续增量构建会明显加快；仅重新安装已有包时请使用 `--install-only --launch`。

---

## 工程结构

```text
readwise/
├── nsh.json                    # NSH 应用配置（包名、版本、入口组件）
├── Cargo.toml                  # Workspace 配置（readwise / readwise-core / readwise-math）
├── src/
│   ├── app.rs                  # 应用入口、路由、桌面侧边栏 & Android M3 底部导航栏
│   ├── state.rs                # 响应式全局状态（AppState）与 SQLite 持久化调度
│   ├── palette.rs              # 6 套护眼主题 + Warm Editorial M3 配色与平台检测
│   ├── ui/
│   │   ├── reader/             # 阅读器（翻页/滚动/专注模式、块渲染、右侧笔记、浮层工具栏）
│   │   ├── library.rs          # 书库管理与 M3 卡片/筛选/导入
│   │   ├── vocab.rs            # 生词本与 FSRS-5 复习
│   │   ├── stats.rs            # 阅读时长与词汇分布直方图
│   │   ├── chat.rs             # AI 伴读与本地模型对话
│   │   ├── notes.rs            # 全局笔记中心
│   │   ├── settings.rs         # 全局设置（外观、阅读、注音、AI、传书）
│   │   └── components.rs       # 通用编辑部 & M3 控件（含底部抽屉、滑块、词卡）
│   └── services/               # EPUB/PDF 分块、代码高亮、TTS、局域网传书、AI 客户端
├── core/                       # readwise-core：SQLite v6、词典、注音引擎、FSRS-5、书架与 AI
├── math/                       # readwise-math：离线 Typst PDF 数学公式与矢量图投影
├── scripts/
│   └── package_android.sh      # Android 一键打包、签名与真机部署脚本
└── tests/                      # 桌面端与 Android M3 无头端到端回归测试
```
