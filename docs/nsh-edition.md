<sub><strong>English</strong> · <a href="zh-CN/nsh-edition.md">简体中文</a></sub>

# The nsh Edition

dowse is released in two editions that do the same things and differ in what draws
the windows:

- **GPUI**, the standard edition, drawn on the GPU by [GPUI](https://github.com/zed-industries/zed).
- **nsh**, an experiment, drawn with the platform's own views by
  [Native Shell](https://nsh.dev). Its pages are written in TSX, as nsh recommends, and
  its engine and long lists in Rust; the pages are compiled into the program.

- [The Experiment](#the-experiment)
- [Install or Switch](#install-or-switch)
- [Requirements](#requirements)
- [Differences from the GPUI Edition](#differences-from-the-gpui-edition)
- [What nsh Has to Prove](#what-nsh-has-to-prove)
- [Reporting Problems](#reporting-problems)

---

## The Experiment

Both editions are released together from **26 December 2026 to 26 March 2027**. Then:

- If nsh supports everything dowse does, on every platform it is released for, it
  becomes the only edition: dowse drops GPUI and continues with nsh alone.
- If it does not, GPUI stays the standard edition, and whether nsh gets more time is
  decided from what is still missing.

That is where dowse is heading, so trying nsh now and reporting what is missing helps
most. Until it is settled, the GPUI edition stays the standard one.

The GPUI edition says so too: once in a notification, then in the status bar until you
choose **Don't Remind Me**. **Help > Try the nsh Edition…** is always there.

---

## Install or Switch

Download the archive with `-nsh` at the end of its name from the
[latest release](https://github.com/HenryZhang-ZHY/dowse/releases/latest):

| Platform                              | Archive                                   |
| ------------------------------------- | ----------------------------------------- |
| **Windows (x64)**                     | `dowse-<version>-windows-x86_64-nsh.zip`  |
| **macOS 14+** (Apple Silicon / Intel) | `dowse-<version>-macos-universal-nsh.zip` |
| **Linux** (x64 / arm64)               | `dowse-<version>-linux-<arch>-nsh.tar.gz` |

The programs inside have the same names as the GPUI edition's (`dowse.exe` and
`dowse.com`, `dowse.app`, `dowse`), so [Install](install.md) applies to both. To
switch, run `dowse quit` (after a command from a terminal, dowse stays running for a
while without windows) and replace its files with the other archive's. Nothing else
changes: repositories, tags, workspaces, settings, indexes and the open windows and
tabs are shared, in both directions.

- **Updates** stay with the edition that installs them. **Help > About dowse** says
  which one is running.
- **One at a time**: the editions share one configuration directory, and one dowse
  runs per directory. Starting the other edition while one runs opens a window in the
  running one. To run both side by side, give one of them its own
  `DOWSE_CONFIG_DIR`.

---

## Requirements

|             | GPUI edition                 | nsh edition                                       |
| ----------- | ---------------------------- | ------------------------------------------------- |
| **Windows** | Windows 10 or 11, x64        | The same                                          |
| **macOS**   | macOS 11+                    | macOS 14+                                         |
| **Linux**   | glibc 2.35+, a Vulkan driver | glibc 2.39+ and GTK 4.14+ (such as Ubuntu 24.04+) |

On Linux, install GTK 4 if the desktop does not have it: `sudo apt install libgtk-4-1`
on Ubuntu and Debian, `sudo dnf install gtk4` on Fedora.

---

## Differences from the GPUI Edition

Every page, command, shortcut and setting is in both, and so is the whole command
line, except the GPUI edition's invitation to try nsh. What is different:

- **Syntax colours** come from TextMate grammars instead of tree-sitter, so single
  words may be coloured differently.
- **Menus, text fields and confirmations** are the platform's or follow its habits.

Anything else that differs is a bug: please [report it](#reporting-problems).

---

## What nsh Has to Prove

GPUI is only dropped once all of these hold on Windows, macOS and Linux:

- [ ] Searching while typing, the facets, and long result lists stay as smooth as in
      the GPUI edition
- [ ] The results table sorts, resizes and scrolls through thousands of rows
- [ ] The preview opens large files and steps through matches
- [ ] Input methods (such as Chinese and Japanese) work in every text field
- [ ] Several windows, workspaces and session restoration work
- [ ] Cloning, scheduled pulls and index updates run for days without trouble
- [ ] The command line starts, uses and outlives the windows
- [ ] Updates install and restart into the same edition
- [ ] Memory use and start-up time are no worse than the GPUI edition's
- [ ] Light and dark appearance, display scaling and screen readers work

The developer tools (`F12`) show memory use and search times in both editions, to
compare them.

---

## Reporting Problems

Open an [issue](https://github.com/HenryZhang-ZHY/dowse/issues) that says it is the
nsh edition. **Copy Diagnostics** in the developer tools collects what helps; read it
before posting, as it names your folders.
