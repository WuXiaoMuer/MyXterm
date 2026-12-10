# 彻底推进：做到最好用的终端 + 多平台

> 2026-12-10 制定。基于实测数据，不是估计。

## 一、现状盘点

### 1.1 多平台构建：已覆盖三个桌面平台，但只有 x86_64/arm64 各一

| 平台 | 产物 | 状态 |
|---|---|---|
| Linux x86_64 | `.deb` / `.rpm` / AppImage / `.tar.gz` | ✅ CI 构建 + 8 个发行版冒烟 + 9 个安装测试 |
| macOS arm64 | `.dmg` / `.zip` | ✅ CI 构建（ad-hoc 签名） |
| Windows x86_64 | `.msi` / `.zip` / `-store.msix` | ✅ CI 构建 + MSI 装/升/降/修/卸测试 |

**缺**：
- macOS x86_64（Intel Mac）
- Linux arm64（树莓派、ARM 服务器、Chromebook）
- Windows arm64（Snapdragon X）

### 1.2 平台功能对等：Windows 有一组实质缺失

**根因**：`crates/pty-tap` 只能包装 Unix PTY。Windows 的 ConPTY reader 无法包装，
所以 Windows 本地 shell 的**输出无法被观察**（`crates/terminal/src/lib.rs:531`）。

连锁失效：

| 功能 | Unix | Windows | 代码位置 |
|---|---|---|---|
| 会话日志（TERM-014） | ✅ | ❌ 「can't be logged on this platform yet」 | `terminal_view.rs:985` |
| OSC 8 链接过滤（TERM-008） | ✅ | ⚠ `links_filtered() == false` | `lib.rs:1154` |
| OSC 7 工作目录跟踪（TERM-011） | ✅ | ❌ 文件面板无法跟随终端 | `pty-tap` 整个 crate |
| OSC 133 命令标记（TERM-010） | ✅ | ⚠ 走 legacy parser | `lib.rs:510` |
| ZMODEM 传输（XFER-101） | ✅ | ❌ 依赖 output filter | `filter::FilterReader` |
| 命令完成检测（shell_idle） | ✅ | ❌ 「ConPTY has no foreground process group」 | `shell_idle.rs:15` |

**这不是小问题**：Windows 用户拿到的终端缺 6 项能力，其中会话日志对运维场景是刚需。

### 1.2.1 为什么不能「包一层」

`alacritty_terminal` 0.26 的 Windows 实现（`src/tty/windows/mod.rs`）：

```rust
pub struct Pty {
    backend: Backend,        // 私有
    conout: ReadPipe,        // 私有
    conin: WritePipe,        // 私有
    child_watcher: ChildExitWatcher,  // 私有
}
fn reader(&mut self) -> &mut Self::Reader { &mut self.conout }
```

`EventedReadWrite::reader()` 必须返回 `&mut Self::Reader`，而 `Self::Reader` 是关联类型，
可以自定义——但包装器需要**拥有**被包装的 reader，`Pty` 只给 `&mut` 借用，没有地方安放。

Unix 版的做法（把 PTY 整个塞进 reader 里，`TapReader { source: Pty, observer }`）
在 Windows 上行不通，因为 `Pty::new` 是私有的，字段也不可拆。

**结论**：必须自建 ConPTY。复制 alacritty 的 `conpty.rs`（316 行）+ `child.rs`（168 行）
+ `blocking.rs`（276 行），依赖 `windows-sys` / `miow` / `piper` / `polling`（全部已在 `Cargo.lock` 里）。

工作量约 600 行 FFI + 适配层，风险在于 ConPTY 的 drop 顺序（`backend` 必须在 `conout` 之前 drop，
否则死锁，见 alacritty 的注释）。

### 1.2.2 或者：ADR-0001 的自研引擎

`docs/architecture/adr/ADR-0001-terminal-engine.md` 已提议「`vte` parser + 自研 grid」，
原型数据（`prototypes/grid-proto`）：

| | alacritty | 自研 v2 | 目标 |
|---|---|---|---|
| ASCII MB/s | 167 | **254** | 400（fail < 280） |
| SGR MB/s | 172 | **121** | 120 ✅ |
| Unicode MB/s | 96 | **153** | 100 ✅ |
| 回滚/10万行 | 281 MiB | **2.63 MiB** | ≤ 25 MB ✅ |

自研引擎同时解决 Windows tap、性能和内存三个问题，但需要 8–15k 行 VT grid 代码。

**建议**：先自建 ConPTY（解除 6 项失效），ADR-0001 作为独立里程碑——它的收益更大但周期更长。

### 1.3 平台测试覆盖

| 指标 | 值 |
|---|---|
| 总测试数 | 1775 |
| 三平台都跑 | 1711 |
| `#[cfg(unix)]` 门控 | 52 |
| `#[cfg(windows)]` 门控 | **1** |

**Windows 专属测试只有 1 个**，Unix 有 52 个。平台差异的验证严重偏向 Unix。

### 1.4 项目整体（来自 `PROJECT_STATUS.md`）

| 指标 | 值 |
|---|---|
| 功能总数 | 211 |
| **verified** | **0** |
| P0 `test_status = none` | 46 |
| MOBA 缺陷（竞品） | 140 open，60 critical/high |

### 1.5 i18n

| 语言 | 覆盖 |
|---|---|
| English / 简体中文 | 289/289 |
| de / fr / ru / uk / pt-BR / es | 36/289（12%） |

剩余 129 处硬编码英文在 19 个文件。

---

## 二、计划

### 阶段 1：Windows 平台对等（最高优先级）

**目标**：Windows 用户拿到和 macOS/Linux 一样的终端能力。

**1.1 Windows ConPTY 输出观察**

这是 1.2 表格里 6 项失效的共同根因。**不能包一层**（见 1.2.1），必须自建：

复制 alacritty 的 `conpty.rs` / `child.rs` / `blocking.rs` 到 `crates/pty-tap/src/windows/`，
依赖 `windows-sys` / `miow` / `piper` / `polling`（全部已在 `Cargo.lock`）。

| 要点 | 说明 |
|---|---|
| ConPTY API | `CreatePseudoConsole` / `ResizePseudoConsole` / `ClosePseudoConsole`，优先从 `conpty.dll` 加载 |
| 管道 | `miow::pipe::anonymous` 造 conin/conout |
| 阻塞读写 | `piper` + `polling` 的 IOCP 扩展（alacritty 的 `UnblockedReader`/`UnblockedWriter`） |
| 子进程退出 | `RegisterWaitForSingleObject` |
| **drop 顺序** | `backend` 必须在 `conout` 之前 drop，否则 `ClosePseudoConsole` 死锁 |
| tap 接入 | 自建的 reader 可拥有，所以 Unix 版的 `TapReader { source, observer }` 布局直接可用 |

约 600 行 FFI + 适配层。**只能靠 CI 编译验证**（本地内存不足）。

**验收**：Windows 上会话日志、OSC 8 过滤、OSC 7 跟踪、ZMODEM、命令标记全部可用，
且有 Windows 专属测试（`#[cfg(windows)]` 测试从 1 个增到 20+）。

**1.2 Windows 专属测试从 1 个补到 20+**

覆盖：ConPTY 观察、路径处理、凭据管理器、Shell 检测、MSI 交互。

**1.3 ADR-0001 自研引擎（独立里程碑，可选）**

见 1.2.2。同时解决 Windows tap、性能（ASCII 167→254 MB/s）和内存（回滚 281→2.63 MiB）。
8–15k 行，周期长，不阻塞 1.1。

### 阶段 2：i18n 补完

**2.1** 剩余 129 处硬编码（按文件分批，每批 CI 验证）
**2.2** 6 种语言补到 289/289（173 键 × 6 = 1038 条）
**2.3** `option_as_meta` 平台变体键

**验收**：中文界面下不出现英文（终端内容、主机名、命令除外）；语言选择器 8 种语言都显示满格。

### 阶段 3：多架构构建

**3.1** macOS x86_64（Intel Mac）
**3.2** Linux aarch64（树莓派、ARM 服务器）
**3.3** Windows arm64（Snapdragon X）

每项需要：CI job、打包脚本、冒烟测试。

**注意**：Linux arm64 用 `almalinux:9` 镜像需要确认有 arm64 变体；AppImage 的
`runtime-x86_64` 需要换成 arm64 版本并重新核对 SHA256。

### 阶段 4：验收证据（长期瓶颈）

**4.1** 46 项 `test_status = none` 的 P0 补测试
**4.2** 走通 `verified` 判定（先 3–5 项，再批量）

**这是项目从 pre-alpha 走出来的唯一路径**，但工作量最大，排在功能后面。

### 阶段 5：P0 wave 1 功能

`features.toml` 里 9 项未开始的 P0：

| ID | 内容 | 备注 |
|---|---|---|
| **TERM-012** | IME/CJK 输入法 | **中文用户硬需求，优先** |
| TERM-018 | 转义序列加固 + fuzz | 安全 |
| SAFE-001 | 生产环境安全策略 | 安全 |
| TERM-005 | 有界回滚（热环 + 冷层） | 内存（100 标签） |
| TERM-013 | 屏幕阅读器支持 | 无障碍 |
| SSH-002 | 连接诊断时间线 | 排障 |
| XFER-001 | 传输队列 | 文件传输 |
| APP-009 | 键盘模型、Leader 层 | 效率 |
| TERM-114 | 同步输出（DEC 2026） | 渲染 |

---

## 三、执行顺序

```
阶段 1（Windows 对等）  ← 立刻开始，影响最大
   ↓
阶段 2（i18n 补完）     ← 与 1 可并行，纯机械
   ↓
阶段 3（多架构）        ← 依赖 CI 资源
   ↓
阶段 5（TERM-012 优先） ← 中文用户体验
   ↓
阶段 4（验收证据）      ← 长期，贯穿始终
```

## 四、不做的事

- **不追求 `verified` 百分比**：文档明确要求数字必须由 `cargo xtask status` 生成
- **不做 VNC 内置客户端**：CHANGELOG 说「no built-in VNC yet」
- **不做 Unix userland on Windows**：REQUIREMENTS 明确排除
- **不逐条实现 MOBA 的 140 条缺陷**：竞品问题，当 touchpoint 对照检查
- **不碰用户 AppData 78 GB**
