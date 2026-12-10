# 后续开发计划

> 基于 2026-12-10 的仓库状态。数据来源：`docs/PROJECT_STATUS.md`（`cargo xtask status` 生成）、
> `docs/features.toml`、`docs/bugs.toml`、`scripts/i18n/audit.py`。

## 一、现状

### 已经做完的（这一轮）

| 项 | 状态 |
|---|---|
| Windows 设置页无法滚动 | 修复（`min_h_0()`），另外 8 个工具页一并修 |
| 设置页可见滚动条 | 新增（GPUI 不画滚动条），可拖动 |
| 中文界面 | 设置页 + 环境标签 + 菜单栏 + 命令栏 + 命令面板，209 键 100% |
| 终端着色性能 | highlight spans 按行缓存 |
| 日期本地化 | `Nov 17` / `6月15日` |
| fork 发布 release | 手动触发也能出 draft release |
| MSIX 多语言声明 | 8 种语言 |
| i18n 漂移检查 | 进 CI（`i18n catalogue` job） |

### 项目的真实瓶颈

`PROJECT_STATUS.md` 的数字：

| 指标 | 值 |
|---|---|
| 功能总数 | 211 |
| **verified** | **0** |
| P0 总数 | 95（31 planned / 1 in_progress / 63 partial / 0 implemented） |
| P0 `test_status = none` | 46 |
| P0 `partial` 且无测试 | 15 |
| MOBA 回归要求 | 140 条（56 未实现 / 5 已实现 / 79 通过） |
| MOBA 缺陷 | 140 条全 open，其中 60 条 critical/high |
| MyXterm 缺陷 | 85 条（83 已修 / 2 open） |

**结论**：63 项 P0 是「partial」——代码写了但没有验收证据。项目卡在「能跑」到「可发布」之间，
而不是卡在功能数量。

### i18n 的剩余缺口

| 语言 | 覆盖 |
|---|---|
| English | 209/209 |
| 简体中文 | 209/209 |
| de / fr / ru / uk / pt-BR / es | **36/209（17%）** |

另有 **129 处硬编码英文字符串**分布在 19 个文件里（`workspace.rs` 18、`update_view.rs` 15、
`keys_view.rs` 13、`auth_card.rs` 10、`run_on_view.rs` 10……），中文界面下这些仍是英文。

---

## 二、计划

### 阶段 A：把 i18n 做完（当前最高优先级）

用户最初的诉求就是「没有中文语言」。设置页已经 100%，但整个应用还没有。

**A1. 剩余 129 处硬编码字符串接入目录**
- 按文件分批：`update_view.rs`(15) → `keys_view.rs`(13) → `auth_card.rs`(10) →
  `run_on_view.rs`(10) → `nettools_view.rs`(9) → `session_editor.rs`(9) →
  `tunnels_view.rs`(8) → `credentials_view.rs`(7) → `sidebar_tree.rs`(6) → 其余
- 每批：建表 → 改代码 → 审计 → CI
- 验收：中文界面下不再出现英文（终端内容、主机名、命令除外）

**A2. 另外 6 种语言补到 100%**
- 现在语言选择器显示 `Deutsch 36/209`，看起来像半成品
- 173 键 × 6 语言 = 1038 条翻译
- 验收：8 种语言都显示 `209/209`

**A3. `option_as_meta` 的平台变体**
- 这一行的英文由 `platform::key()` 运行时选（macOS 是 Option，其他是 Alt）
- 需要给目录加平台变体键（`settings.option_as_meta.label.mac` / `.other`）
- 验收：中文界面下这一行不再是英文

### 阶段 B：出包验证

**B1. 触发 `release-build`，出 `v0.1.0-rc.8`**
- 包含这一轮全部改动（滚动条、缓存、翻译）
- 验收：draft release 创建成功，Windows 包能装能跑

**B2. 在真实 Windows 上人工验证**
- 设置页能滚、滚动条可见可拖
- 中文界面完整
- 终端着色正常
- 这一步**必须人工做**：GPUI 的渲染无法在 CI 里验证

### 阶段 C：补验收证据（项目真正的瓶颈）

**C1. 15 项「有代码无测试」的 P0 补测试**

| ID | 内容 |
|---|---|
| APP-001 | 原生窗口、菜单、高 DPI、多显示器 |
| APP-004 | 命令框（palette + Go-to） |
| APP-005 | 状态栏、通知中心 |
| APP-008 | 关于页 |
| TERM-003 | 标签页分组、固定、颜色、徽章 |
| TERM-009 | 多行粘贴守卫 |
| TERM-017 | 身份条 |
| TERM-019 | 字体、Unicode/emoji 宽度 |
| SSH-017 | Agent 转发警告 |
| APP-102 / TERM-103 / SAFE-101 / SSH-101 / SSH-106 / SESS-104 | 其余 |

- 目标：P0 `test_status = none` 从 46 降到 0
- 这是把 `verified` 从 0 往上推的唯一途径

**C2. 把 `verified` 的判定跑通**
- `verified` = implemented **且** 每个适用平台都有通过的测试记录
- 现在 0 项，说明这条流水线从没跑通过
- 先挑 3～5 项最容易达标的走通全流程，再批量推

### 阶段 D：P0 功能开发（wave 1）

`features.toml` 里 P0 wave 1 还没开始的 9 项：

| ID | 内容 | 为什么重要 |
|---|---|---|
| TERM-018 | 转义序列加固 + 解析器 fuzz | 安全 |
| SAFE-001 | 生产环境安全策略 | 安全 |
| TERM-005 | 有界回滚（热环 + 压缩冷层） | 内存 |
| TERM-012 | IME/CJK 输入法 | 中文用户必需 |
| TERM-013 | 屏幕阅读器支持 | 无障碍 |
| SSH-002 | 连接诊断时间线 | 排障 |
| XFER-001 | 传输队列 | 文件传输 |
| APP-009 | 键盘模型、Leader 层 | 效率 |
| TERM-114 | 同步输出（DEC 2026） | 渲染 |

**TERM-012（IME/CJK）对中文用户是硬需求**，建议排在最前。

### 阶段 E：MOBA 的 60 条 critical/high 缺陷

`bugs.toml` 里 140 条 MobaXterm 缺陷全 open，60 条 critical/high。它们是**竞品的问题**，
不是 MyXterm 的——但每条都对应一个「MyXterm 是否也有」的检查项。

建议做法：不逐条实现，而是当 touchpoint 碰到时对照检查（比如做 SFTP 时对照 MOBA-012/013/014）。

---

## 三、优先级排序的理由

1. **阶段 A 在最前**：用户最初的诉求，且是纯机械工作，风险低、收益直接。
2. **阶段 B 紧跟**：不出包就无法验证这一轮改动是否真的可用。
3. **阶段 C 是长期瓶颈**：不补测试，`verified` 永远是 0，项目无法从 pre-alpha 走出来。
4. **阶段 D 按 wave 走**：项目自己的优先级，TERM-012 因中文需求提前。
5. **阶段 E 不主动做**：竞品缺陷清单当参考，不当任务。

## 四、不做的事

- **不追求 `verified` 百分比**：文档明确要求「never quote a progress percentage that doesn't
  come from it」，数字必须由 `cargo xtask status` 生成。
- **不做 VNC 内置客户端**：CHANGELOG 说「no built-in VNC yet」，不在当前范围。
- **不做 Unix userland on Windows**：REQUIREMENTS 明确排除（用 WSL/Git Bash）。
- **不碰 AppData 78 GB**：用户自己的应用数据。
