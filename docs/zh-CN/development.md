<sub><a href="../development.md">English</a> · <strong>简体中文</strong></sub>

# 架构设计、贡献开发与发布流程

本文档详细介绍了 dowse 代码库的内部架构设计、模块划分原则、自动化测试规范以及发布工作流。

- [开发起步与本地构建](#开发起步与本地构建)
- [核心架构设计原则](#核心架构设计原则)
- [代码库目录结构与模块说明](#代码库目录结构与模块说明)
  - [核心库 (crates/dowse-core)](#核心库-cratesdowse-core)
  - [状态与视图 (crates/dowse-native)](#状态与视图-cratesdowse-native)
  - [应用与页面 (crates/dowse)](#应用与页面-cratesdowse)
  - [Windows 控制台程序 (crates/dowse-cli)](#windows-控制台程序-cratesdowse-cli)
  - [打包资源](#打包资源)
- [自动化测试策略](#自动化测试策略)
- [性能基准压测](#性能基准压测)
- [自动化发布工作流](#自动化发布工作流)

---

## 开发起步与本地构建

所需工具及其确切版本都写在 `mise.toml` 中，CI 也使用同一份。用 [mise](https://mise.jdx.dev) 安装即可；各平台的其他依赖请参阅 [安装、更新与环境配置](install.md#从源码编译构建)。

```bash
mise install

# 针对目标代码仓库直接运行本地开发版本
cargo run --release -p dowse -- path/to/repo path/to/folder-of-repos

# CI 执行的检查
mise run fmt:check
mise run lint
mise run check:pages
mise run test
```

---

## 核心架构设计原则

dowse 是一个 Cargo workspace，各 crate 单向依赖：应用依赖状态与视图，状态与视图依赖核心库。

```
dowse ──▶ dowse-native ──▶ dowse-core ◀── dowse-cli
页面       状态与视图         引擎与命令行     Windows 上的 dowse.com
```

- **核心库不含 UI**：`dowse-core` 不知道窗口的存在，可以单独编译、测试和使用。
- **页面跟随状态**：界面由 [nsh](https://nsh.dev) 使用各平台的原生视图绘制，分别用两种语言编写：页面用 TSX，这是 nsh 推荐的写法；状态，以及需要为每一行结果绘制的部分，用 Rust。页面跟随状态并向它发出请求，状态不知道任何页面。
- **单实例 Socket IPC 通信**：无论用户启动桌面图形界面，还是在不同终端中频繁调用 CLI 命令，所有进程均通过本地 Socket 复用同一个主进程，实现常驻内存的热索引共享。
- **Rayon 线程池分块并行**：对候选文件的磁盘读取与逐行正则匹配完全基于 Rayon 工作窃取线程池实现，充分释放多核 CPU 算力。

---

## 代码库目录结构与模块说明

### 核心库 (`crates/dowse-core/`)

dowse 除窗口以外的全部功能。

#### 检索引擎 (`src/engine/`)

负责处理语法编译、Trigram 索引交互、Git 仓库同步及状态持久化：

- **语法编译与并行检索**：
  - `syntax.rs`：将 GitHub 风格的查询字符串解析为抽象表达式语法树（AST）。
  - `query.rs`：将语法树编译为正则表达式、路径通配规则及 tgrep 索引查询计划。
  - `search.rs`：驱动 Rayon 线程池并发读取各仓库候选文件并执行正则短路校验。
  - `facets.rs`：在当前生效的查询过滤规则下，动态统计各维度 Facet 分布及计数。
- **Trigram 索引管理**：
  - `index.rs`：负责单个仓库 tgrep 索引的打开、构建、增量更新及原子切换。
  - `watch.rs`：后台文件系统监听器，实时捕获被修改、新增或删除的变动文件集合。
- **仓库与工作区配置**：
  - `repo.rs`：仓库元数据封装、标签管理、当前分支感知与检索范围判定。
  - `library.rs`：持久化管理所有已知仓库、标签映射及各仓库专属偏好。
  - `workspace.rs`：读写 `.dowse-workspace` 工作区配置文件。
  - `session.rs`：序列化已打开的窗口、标签页与滚动状态以支持会话恢复。
  - `settings.rs`：全局设置项（如 `index.location`、`tasks.clones` 等）。
  - `config.rs`：定位系统配置目录（解析 `DOWSE_CONFIG_DIR`）。
- **Git 与 GitHub 自动化**：
  - `github.rs`：通过宿主机 `gh` CLI 查询和批量克隆 GitHub 仓库。
  - `sync.rs`：定时自动拉取逻辑与安全快进合并（Fast-forward）合法性判定。
  - `tasks.rs`：后台异步克隆与拉取任务队列及工作线程池调度。
  - `process.rs`：调用 git 与 gh 外部进程的安全封装。
- **数据排版与预览呈现**：
  - `table.rs`：将搜索结果转换为结构化数据行，提取命名正则捕获组并导出 CSV/TSV/JSON/Markdown。
  - `preview.rs`：为右侧预览窗格准备全量文件内容与匹配项高亮偏移区间。
- **自更新子系统 (`src/engine/update/`)**：
  - `release.rs`：解析 GitHub Release 的清单与发布产物元数据。
  - `client.rs`：向 GitHub API 发送更新查询请求。
  - `state.rs`：管理更新状态、版本跳过偏好持久化（`update.json`）。
  - `install.rs`：下载发行包、核对 SHA-256 签名并在本地执行原子二进制热替换。

#### 桌面集成 (`src/app/`)

桌面应用在引擎之外需要的功能，不依赖 UI：

- `editor.rs`：外部编辑器探测与跳转 URI 格式化（`code -g {file}:{line}`）。
- `format.rs`：数量、大小、耗时与时间的文字表述。
- `fuzzy.rs`：命令面板使用的模糊匹配算法。
- `shell.rs`：Windows 资源管理器右键菜单的注册表操作。

#### 命令行交互端 (`src/cli/`)

- `args.rs`：基于 Clap 的 CLI 命令行参数解析与子命令类型定义。
- `client.rs`：IPC 客户端逻辑，负责连接主进程 Socket 或拉起后台无头守护进程。
- `output.rs`：终端输出排版格式化：代码片段文本、流式 JSON 行、数据表格与 stderr 统计。
- `mod.rs`：CLI 入口分发调度与静态内嵌 Agent 指南（`dowse guide`）。

#### 进程间通信 (`src/ipc/`)

- `protocol.rs`：定义 CLI 与守护进程之间通过本地 Socket 传输的强类型 JSON-RPC 数据帧。
- `mod.rs`：本地监听服务端与客户端连接管理。

#### 系统诊断与指标 (`src/diagnostics/`)

- `log.rs`：高性能内存环形缓冲区日志器，配合 5 MB 自动轮转的磁盘日志文件。
- `metrics.rs`：性能遥测指标记录器（检索耗时分布、候选集裁剪率、内存消耗统计）。

`src/launch.rs` 解析应用的启动参数，并在自动更新后把运行权交给新版本。

---

### 状态与视图 (`crates/dowse-native/`)

页面所依赖的部分，以 `dowse-native` 模块的形式导出给页面：

- `src/state/`：应用的数据与行为，保存在 nsh 的 signal 中。会单独变化的值各自是一个 signal，因此绑定只跟随自己读取的内容。每个类型都是可以复制进闭包和任务的小句柄；所有窗口共享的服务由 `mod.rs` 提供。窗口和标签页各自拥有自己创建的内容和任务，关闭时一并结束。
  - `windows.rs`：所有窗口、窗口位置与会话恢复。
  - `hub.rs`：各窗口共享的仓库、文件监听器与索引队列。
  - `app.rs`、`tabs.rs`、`history.rs`：单个窗口的搜索、标签页，以及前进与后退。
  - `preview.rs`、`table.rs`：预览的文件与结果表格。
  - `manager.rs`、`repos.rs`、`workspace.rs`：仓库管理页面与工作区。
  - `tasks.rs`、`updates.rs`：克隆与拉取任务，以及 dowse 自身的更新。
  - `commands.rs`：所有命令及其快捷键都在这一张表里。
  - `remote.rs`：响应命令行的请求。
  - `devtools.rs`：开发者工具。
  - `work.rs`：一次性提交对状态的修改，以及会取代前一个任务的任务。
- `src/bridge/`：页面眼中的状态，包括可以跟随的普通值和可以发出的请求。
- `src/components/`：必须跟得上数千行数据或键盘输入的部分，包括结果片段、结果表格、预览文本、GitHub 仓库列表、日志和输入框。
- `src/system.rs`：剪贴板、文件对话框、启动其他程序与退出。
- `assets/icons/`：图标，来自 [Lucide](https://lucide.dev)。

---

### 应用与页面 (`crates/dowse/`)

- `app/`：TSX 页面。`App.tsx` 显示状态要求打开的窗口；各个页面在 `search/`、`repositories/`、`dialogs/` 和 `tools/` 中；`ui/` 在 nsh 无样式控件之上定义外观；`theme.json` 补充 nsh 主题里没有的颜色。页面不做判断：随状态变化的文字都由状态给出。
- `src/main.rs`：启动应用，或执行命令行。
- `build.rs`：打包页面并编译进程序，因此程序旁边不需要附带任何文件。编译不需要 Node.js。
- `tests/flows.rs`：不需要显示器，通过真实页面模拟用户在窗口中的操作。

每次编译还会把 nsh 和 `dowse-native` 的类型写入 `app/.nsh/`（不提交），供编辑器和类型检查使用。`mise run check:pages` 会先编译再检查页面；`nsh check` 不能代替它，因为它不认识 `dowse-native`。

nsh 的各个 crate 版本必须一致，升级时请在根目录的 `Cargo.toml` 中一起修改，并同步 `mise.toml` 中的 `nsh`。

---

### Windows 控制台程序 (`crates/dowse-cli/`)

以 `dowse.com` 为名与 `dowse.exe` 一起发布，因为 Windows 终端不会等待 GUI 程序结束。

---

### 打包资源

`packaging/` 存放各平台的打包元数据：macOS 的 `Info.plist`、应用图标和 Windows 资源文件。

---

## 自动化测试策略

执行完整测试套件：

```bash
cargo test --workspace
```

- **隔离的内存与临时索引测试**：引擎单元测试通过 `tempfile` 在独立的系统临时目录中构建真实的 Git 仓库与 tgrep Trigram 索引，完整验证端到端检索行为且不产生任何环境副作用。
- **状态测试**：`dowse-native` 在 nsh 引擎上测试，时钟由测试推进。
- **流程测试**：`crates/dowse/tests/flows.rs` 通过标签和文字无头驱动整个窗口，包括鼠标和键盘操作。
- **依赖真实网络的测试**：两个依赖外部网络的测试用于验证与 GitHub Releases 接口的通讯与安装逻辑，默认跳过，需要时显式执行：
  ```bash
  cargo test -p dowse-core -- --ignored
  ```

---

## 性能基准压测

使用专用的压测二进制分析索引构建速度与搜索吞吐：

```bash
cargo run --release -p dowse-core --example bench -- <代码仓库路径> [查询词...]
```

该工具会精确测量全量索引耗时、增量更新耗时以及多组搜索查询的端到端延迟，输出候选集裁剪比率与吞吐数据。

---

## 自动化发布工作流

`.github/workflows/ci.yml` 在 Windows、Linux 和 macOS 上检查每次推送到 `master` 的提交和每个 Pull Request。`.github/workflows/release.yml` 负责编译、打包与发布：

1. 修改根目录 `Cargo.toml` 中的版本号，所有 crate 都从这里取值；与 Tag 不一致时流水线会停止。
2. 提交代码并推送对应的 Git Tag：
   ```bash
   git tag v1.2.1
   git push origin v1.2.1
   ```
3. GitHub Actions 流水线（`.github/workflows/release.yml`）自动触发：
   - 在 Windows (`x86_64`)、macOS (`universal` 兼顾 Apple Silicon 与 Intel) 及 Linux (`x86_64` 与 `aarch64`) 上编译 Release 构建产物。
   - 在 Windows 上配对打包 `dowse.exe` 与 `dowse.com`。
   - 在 macOS 上为 `dowse.app` 完成 Ad-hoc 代码签名。
   - 生成各平台压缩包与对应的校验文件 `SHA256SUMS`。
   - 自动在 GitHub 创建对应 Release 并挂载发布资产。
4. 全球运行中的各平台 dowse 客户端将在每日定时检查中收到更新通知。
