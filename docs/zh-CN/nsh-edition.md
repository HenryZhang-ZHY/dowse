<sub><a href="../nsh-edition.md">English</a> · <strong>简体中文</strong></sub>

# nsh 版

dowse 同时发布两个版本，功能相同，区别只在于窗口由什么来绘制：

- **GPUI 版**：标准版，由 [GPUI](https://github.com/zed-industries/zed) 在 GPU 上绘制。
- **nsh 版**：实验版，由 [Native Shell](https://nsh.dev) 使用各平台的原生视图绘制。页面按 nsh 推荐的方式用 TSX 编写，引擎和长列表用 Rust；页面会编译进程序。

- [实验安排](#实验安排)
- [安装与切换](#安装与切换)
- [运行要求](#运行要求)
- [与 GPUI 版的差异](#与-gpui-版的差异)
- [nsh 需要证明什么](#nsh-需要证明什么)
- [反馈问题](#反馈问题)

---

## 实验安排

**2026 年 12 月 26 日至 2027 年 3 月 26 日**，两个版本同时发布。实验结束后：

- 如果 nsh 在所有发布平台上都能支持 dowse 的全部场景，它就会成为唯一的主路线：淘汰 GPUI，以后只保留 nsh。
- 如果做不到，GPUI 继续作为标准版，并根据还缺什么来决定是否延长 nsh 的实验。

这就是 dowse 的方向，所以现在试用 nsh 并反馈缺了什么，帮助最大。在有定论之前，GPUI 版仍是标准版。

GPUI 版也会主动提示：先弹一次通知，之后在状态栏里保留入口，直到你选择 **Don't Remind Me**。**Help > Try the nsh Edition…** 则一直都在。

---

## 安装与切换

在[最新发布](https://github.com/HenryZhang-ZHY/dowse/releases/latest)中下载文件名以 `-nsh` 结尾的压缩包：

| 平台                                  | 压缩包                                    |
| ------------------------------------- | ----------------------------------------- |
| **Windows (x64)**                     | `dowse-<version>-windows-x86_64-nsh.zip`  |
| **macOS 14+** (Apple Silicon / Intel) | `dowse-<version>-macos-universal-nsh.zip` |
| **Linux** (x64 / arm64)               | `dowse-<version>-linux-<arch>-nsh.tar.gz` |

压缩包内的程序与 GPUI 版同名（`dowse.exe` 与 `dowse.com`、`dowse.app`、`dowse`），因此[安装指南](install.md)对两个版本都适用。切换时先执行 `dowse quit`（在终端里用过命令后，dowse 关掉窗口仍会在后台停留一段时间），再用另一个压缩包里的文件覆盖即可。其他一切不变：仓库、标签、工作区、设置、索引，以及打开的窗口和标签页都是共用的，来回切换都可以。

- **更新**：每个版本只更新到自己的新版本。**Help > About dowse** 会显示当前运行的是哪个版本。
- **同时只运行一个**：两个版本共用一个配置目录，而每个配置目录只运行一个 dowse。一个版本运行时启动另一个，会在正在运行的那个版本里打开一个新窗口。想并排对比，请为其中一个单独设置 `DOWSE_CONFIG_DIR`。

---

## 运行要求

|             | GPUI 版                  | nsh 版                                       |
| ----------- | ------------------------ | -------------------------------------------- |
| **Windows** | Windows 10 或 11，x64    | 相同                                         |
| **macOS**   | macOS 11+                | macOS 14+                                    |
| **Linux**   | glibc 2.35+，Vulkan 驱动 | glibc 2.39+ 与 GTK 4.14+（如 Ubuntu 24.04+） |

如果 Linux 桌面没有自带 GTK 4，Ubuntu 和 Debian 上执行 `sudo apt install libgtk-4-1`，Fedora 上执行 `sudo dnf install gtk4`。

---

## 与 GPUI 版的差异

所有页面、命令、快捷键和设置两个版本都有，命令行也完全一致，唯独试用 nsh 的邀请只在 GPUI 版里出现。差异只有：

- **语法配色**：使用 TextMate 语法而不是 tree-sitter，个别单词的颜色可能不同。
- **菜单、输入框和确认框**：使用平台自带的控件，或遵循平台的习惯。

除此之外的任何差异都是 bug，欢迎[反馈](#反馈问题)。

---

## nsh 需要证明什么

只有以下各项在 Windows、macOS 和 Linux 上全部成立，才会淘汰 GPUI：

- [ ] 边输入边搜索、分面筛选和长结果列表与 GPUI 版一样流畅
- [ ] 结果表格在数千行数据下可以排序、调整列宽和滚动
- [ ] 预览可以打开大文件，并逐个跳转匹配
- [ ] 所有输入框都支持输入法（如中文和日文）
- [ ] 多窗口、工作区和会话恢复正常
- [ ] 克隆、定时拉取和索引更新能连续运行数天不出问题
- [ ] 命令行可以启动应用、使用应用，并在窗口关闭后继续工作
- [ ] 更新能够安装，并重启到同一个版本
- [ ] 内存占用和启动时间不比 GPUI 版差
- [ ] 浅色与深色外观、显示缩放和屏幕阅读器正常

两个版本的开发者工具（`F12`）都会显示内存占用和搜索耗时，可以用来对比。

---

## 反馈问题

请提交 [issue](https://github.com/HenryZhang-ZHY/dowse/issues)，并注明是 nsh 版。开发者工具里的 **Copy Diagnostics** 会收集有用的信息；其中包含你的文件夹路径，发布前请先检查一遍。
