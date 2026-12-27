<sub><strong>English</strong> · <a href="zh-CN/development.md">简体中文</a></sub>

# Architecture, Contributing, and Release Workflow

This document details the internal architecture, module layout, testing practices,
and release engineering workflows for the dowse codebase.

- [Getting Started](#getting-started)
- [Architecture Overview](#architecture-overview)
- [Codebase Layout](#codebase-layout)
  - [Core Library (crates/dowse-core)](#core-library-cratesdowse-core)
  - [State and Views (crates/dowse-native)](#state-and-views-cratesdowse-native)
  - [The App and Its Pages (crates/dowse)](#the-app-and-its-pages-cratesdowse)
  - [The Windows Console Program (crates/dowse-cli)](#the-windows-console-program-cratesdowse-cli)
  - [Packaging](#packaging)
- [Testing Strategy](#testing-strategy)
- [Benchmarking](#benchmarking)
- [Release Workflow](#release-workflow)

---

## Getting Started

The tools and their exact versions are in `mise.toml`, for CI too. Install them with
[mise](https://mise.jdx.dev), and see [Install and Update](install.md#building-from-source)
for what each platform needs besides.

```bash
mise install

# Run locally against target repositories
cargo run --release -p dowse -- path/to/repo path/to/folder-of-repos

# What CI checks
mise run fmt:check
mise run lint
mise run check:pages
mise run test
```

---

## Architecture Overview

dowse is a Cargo workspace whose crates depend one way: the app on its state and views,
those on the core.

```
dowse ──▶ dowse-native ──▶ dowse-core ◀── dowse-cli
pages     state, views     engine, CLI    dowse.com on Windows
```

- **No UI in the Core**: `dowse-core` knows nothing of windows. It is compiled, tested and
  used on its own.
- **Pages Follow the State**: The UI is drawn by [nsh](https://nsh.dev) with the platform's
  own views, in two languages. Pages are TSX, which is how nsh apps are written; the state,
  and what is drawn for every line of a result, is Rust. Pages follow the state and ask it
  for changes; the state knows no page.
- **Single-Instance IPC**: A single application process serves both the desktop GUI
  and subsequent terminal CLI commands over a high-throughput local socket.
- **Rayon Parallelism**: File candidate verification and line matching run across a
  Rayon work-stealing thread pool, ensuring maximum multi-core CPU saturation.

---

## Codebase Layout

### Core Library (`crates/dowse-core/`)

What dowse does without its windows.

#### Search Engine (`src/engine/`)

Querying, indexing, git synchronization, and persistence:

- **Syntax & Querying**:
  - `syntax.rs`: Parses the GitHub-compatible query string into an abstract expression tree.
  - `query.rs`: Compiles syntax trees into regular expressions, path filters, and tgrep query plans.
  - `search.rs`: Drives parallel candidate verification and line-matching across repositories via Rayon.
  - `facets.rs`: Calculates real-time facet distributions and counts under active query filters.
- **Index Management**:
  - `index.rs`: Opens, builds, incrementally updates, and atomic-swaps repository tgrep indexes.
  - `watch.rs`: Background filesystem watcher that tracks modified/dirty files in real time.
- **Repository & Workspace**:
  - `repo.rs`: Manages repository metadata, tags, checked-out branch detection, and query scoping.
  - `library.rs`: Persistent registry of all known repositories, assigned tags, and per-repo options.
  - `workspace.rs`: Reads and writes `.dowse-workspace` configuration files.
  - `session.rs`: Serializes open windows, tabs, and scroll offsets for session restoration.
  - `settings.rs`: Application configuration keys and values (`index.location`, `tasks.clones`, etc.).
  - `config.rs`: Resolves platform configuration directories (`DOWSE_CONFIG_DIR`).
- **Git & GitHub Automation**:
  - `github.rs`: Interacts with GitHub via `gh` CLI to list and clone repositories.
  - `sync.rs`: Implements scheduled automated pulls and safe fast-forward verification.
  - `tasks.rs`: Priority queue and worker pool for background clones and pulls.
  - `process.rs`: Process execution helpers for running git and gh commands.
- **Data Presentation**:
  - `table.rs`: Formats query results into structured rows, extracts regex capture groups, and exports CSV/TSV/JSON/Markdown.
  - `preview.rs`: Prepares full file contents and match offset ranges for live preview.
- **Self-Update Subsystem (`src/engine/update/`)**:
  - `release.rs`: Parses GitHub release manifests and assets.
  - `client.rs`: Queries the GitHub release API.
  - `state.rs`: Manages update notification state and version skip preferences (`update.json`).
  - `install.rs`: Downloads release archives, verifies SHA-256 checksums, and performs atomic binary swaps.

#### Desktop Integration (`src/app/`)

What the desktop app needs besides the engine, without depending on the UI:

- `editor.rs`: External editor detection and URI scheme execution (`code -g {file}:{line}`).
- `format.rs`: Wording of counts, sizes, durations and times.
- `fuzzy.rs`: Fuzzy substring matcher powering the command palette.
- `shell.rs`: Windows Explorer context menu registry integration.

#### Command-Line Interface (`src/cli/`)

- `args.rs`: Clap command-line argument parsing and subcommand definitions.
- `client.rs`: Socket client that connects to the running dowse daemon or starts a headless background instance.
- `output.rs`: Terminal output formatting: text snippets, JSON lines, tables, and stderr summaries.
- `mod.rs`: CLI command execution dispatch and embedded `GUIDE` export (`dowse guide`).

#### Inter-Process Communication (`src/ipc/`)

- `protocol.rs`: Strongly-typed JSON-RPC protocol frames sent between CLI clients and the main process over local domain sockets or named pipes.
- `mod.rs`: Socket server listener and client connector logic.

#### Diagnostics and Metrics (`src/diagnostics/`)

- `log.rs`: High-performance in-memory ring buffer logger paired with a 5 MB rotating disk file.
- `metrics.rs`: Performance telemetry (search durations, candidate pruning counts, memory usage).

`src/launch.rs` reads what the app is started with, and hands over to the new version after
a self-update.

---

### State and Views (`crates/dowse-native/`)

What the pages stand on, exported to them as the module `dowse-native`:

- `src/state/`: What the app knows and does, kept in nsh's signals. What changes on its own
  is a signal of its own, so a binding follows only what it reads. Each type is a small
  handle to copy into closures and tasks; `mod.rs` hands out the services all windows share.
  A window and a tab each own what they made, their tasks too, which end when it closes.
  - `windows.rs`: The windows, their positions, and restoring them.
  - `hub.rs`: Repositories shared by all windows, their watchers and index queues.
  - `app.rs`, `tabs.rs`, `history.rs`: A window's search, its tabs, and going back and forward.
  - `preview.rs`, `table.rs`: The previewed file and the results table.
  - `manager.rs`, `repos.rs`, `workspace.rs`: The Repositories page and the workspace.
  - `tasks.rs`, `updates.rs`: Clones and pulls, and updating dowse.
  - `commands.rs`: The one table of commands and their keys.
  - `remote.rs`: Answers the command line.
  - `devtools.rs`: The developer tools.
  - `work.rs`: Changing the state in one step, and tasks that replace the one before.
- `src/bridge/`: The state as the pages see it: plain values to follow, and requests.
- `src/components/`: What has to keep up with thousands of rows or with typing: the
  snippets, the results table, the preview's text, the GitHub list, the log, and the
  input boxes.
- `src/system.rs`: The clipboard, file dialogs, other programs and quitting.
- `assets/icons/`: The icons, from [Lucide](https://lucide.dev).

---

### The App and Its Pages (`crates/dowse/`)

- `app/`: The pages, in TSX. `App.tsx` shows the windows the state wants; `search/`,
  `repositories/`, `dialogs/` and `tools/` hold their pages, `ui/` the look of the
  controls, over nsh's unstyled ones. `theme.json` has the colours nsh's theme lacks.
  Pages decide nothing: a text that depends on the state comes from the state.
- `src/main.rs`: Starts the app, or runs the command line.
- `build.rs`: Bundles the pages and compiles them into the program, so nothing is
  installed beside it. Building needs no Node.js.
- `tests/flows.rs`: What a user does in a window, run through the real pages without a
  display.

A build also writes the types of nsh and `dowse-native` to `app/.nsh/` (not committed), for
editors and the type checker. `mise run check:pages` builds, then checks the pages. `nsh
check` does not replace it: it knows nothing of `dowse-native`.

nsh's crates move together: change their versions in the root `Cargo.toml` in one step, and
`nsh` in `mise.toml` with them.

---

### The Windows Console Program (`crates/dowse-cli/`)

Released as `dowse.com` beside `dowse.exe`: Windows terminals do not wait for GUI programs.

---

### Packaging

`packaging/` holds each platform's metadata: `Info.plist` for macOS, icons, and Windows
resource scripts.

---

## Testing Strategy

Run the test suite with:

```bash
cargo test --workspace
```

- **In-Memory and Isolated Engine Tests**: Engine tests construct temporary repositories
  and real tgrep trigram indexes within isolated temporary directories (`tempfile`),
  verifying complete round-trip search behavior without side effects.
- **State Tests**: `dowse-native` is tested on nsh's engine, with a clock the test moves.
- **Flow Tests**: `crates/dowse/tests/flows.rs` drives whole windows headlessly by label
  and text, with the mouse and the keyboard.
- **Ignored Live Network Tests**: Two network-dependent tests verify GitHub release
  fetching and package installation against the live GitHub API:
  ```bash
  cargo test -p dowse-core -- --ignored
  ```

---

## Benchmarking

A standalone benchmarking binary measures index build speed and query throughput:

```bash
cargo run --release -p dowse-core --example bench -- <path/to/repositories> [optional_query_patterns...]
```

This times full index generation, incremental index scans, and multiple search executions,
printing detailed candidate filtering rates and matching throughput.

---

## Release Workflow

`.github/workflows/ci.yml` checks every push to `master` and every pull request on Windows,
Linux and macOS. `.github/workflows/release.yml` compiles, packages and publishes a release:

1. Update the version in the root `Cargo.toml`; every crate takes it from there. The workflow
   stops when the tag differs.
2. Commit the change and push a corresponding git tag:
   ```bash
   git tag v1.2.1
   git push origin v1.2.1
   ```
3. The release workflow starts on the tag:
   - Builds release binaries on Windows (`x86_64`), macOS (`universal` Apple Silicon + Intel),
     and Linux (`x86_64` and `aarch64`).
   - Pairs `dowse.exe` and `dowse.com` on Windows.
   - Ad-hoc codesigns `dowse.app` on macOS.
   - Generates release archives and a verified `SHA256SUMS` file.
   - Publishes a new GitHub Release under the pushed tag.
4. Active installations automatically detect and update to the new release during their daily checks.
