#!/usr/bin/env python3
"""The Settings page's own chrome (titles, buttons, placeholders, notices), in English and Chinese.

The rows themselves are in `zh_rows.py`; this file holds everything around them. A separate file because this
is the part a human edits when the wording changes.

Placeholders are `{name}`. English plurals use two keys (`.one` / `.many`) rather than a `{s}` placeholder, so
a language without plurals writes the same text twice instead of passing an empty string.
"""

# (key, english, chinese)
CHROME = [
    # --- The page ---------------------------------------------------------------
    ("settings.title", "Settings", "设置"),
    (
        "settings.subtitle",
        "Saved on this computer in settings.toml. No account, nothing synced.",
        "保存在本机的 settings.toml 中。没有账号，不同步任何内容。",
    ),
    ("settings.search.placeholder", "Search settings", "搜索设置"),
    (
        "settings.no_match",
        "No setting matches “{query}”.",
        "没有设置匹配“{query}”。",
    ),
    ("settings.reset", "Reset", "重置"),
    ("settings.clear", "Clear", "清空"),
    ("settings.open_updates", "Open Updates", "打开更新页"),
    (
        "settings.locked_by",
        "Locked by {origin}: {reason}",
        "已被 {origin} 锁定：{reason}",
    ),
    ("settings.needs.reconnect", "applies to new sessions", "对新建的会话生效"),
    ("settings.needs.restart", "needs a restart", "需要重启"),
    # --- The rows' own controls -------------------------------------------------
    ("settings.recent.saved", "{count} saved", "已保存 {count} 个"),
    ("settings.font.system", "System", "系统字体"),
    ("settings.log_folder.placeholder", "Full path of the log folder", "日志文件夹的完整路径"),
    ("settings.log_if_exists.new", "New file", "新建文件"),
    ("settings.log_if_exists.append", "Append", "追加"),
    ("settings.log_rotate.never", "Never", "从不"),
    ("settings.updates.not_chosen", "Not chosen", "未选择"),
    ("settings.updates.off", "Off", "关闭"),
    ("settings.env_labels.none", "None of your own", "没有自定义的"),
    ("settings.env_labels.one", "1 label", "1 个标签"),
    ("settings.env_labels.many", "{count} labels", "{count} 个标签"),
    # --- The theme picker --------------------------------------------------------
    ("settings.theme.system", "System", "跟随系统"),
    ("settings.theme.dark", "Dark", "深色"),
    ("settings.theme.light", "Light", "浅色"),
    ("settings.theme.high_contrast", "High contrast", "高对比度"),
    # --- The segmented choices ---------------------------------------------------
    ("seg.off", "Off", "关闭"),
    ("seg.on", "On", "开启"),
    ("seg.left", "Left", "左"),
    ("seg.right", "Right", "右"),
    ("seg.both", "Both", "两者"),
    ("seg.right_click", "Right click", "右键"),
    ("seg.middle_click", "Middle click", "中键"),
    ("seg.built_in", "Built-in", "内置"),
    ("seg.system_app", "System app", "系统程序"),
    ("seg.plain", "Plain", "纯文本"),
    ("seg.raw", "Raw", "原始"),
    ("seg.local", "Local", "本地时间"),
    ("seg.utc", "UTC", "UTC"),
    ("seg.never", "Never", "从不"),
    # --- Environment labels: the card -------------------------------------------
    ("env.title", "Environment labels", "环境标签"),
    ("env.new.placeholder", "New label, e.g. QA or Acme DR", "新标签，例如 QA 或 Acme DR"),
    ("env.add", "Add", "添加"),
    ("env.delete", "Delete", "删除"),
    ("env.import", "Import…", "导入…"),
    ("env.export", "Export…", "导出…"),
    ("env.import.prompt", "Import labels", "导入标签"),
    (
        "env.built_in",
        "Built in. PROD always has every production guard.",
        "内置。PROD 始终拥有全部生产保护。",
    ),
    (
        "env.failed_closed",
        "environments.toml couldn't be read: every custom-labelled session is treated as PROD until it is fixed or replaced here.",
        "无法读取 environments.toml：在修复或替换之前，所有带自定义标签的会话都按 PROD 处理。",
    ),
    ("env.prod_like", "Production-like", "类似生产"),
    ("env.prod_like.guards", "Production-like: PROD guards", "类似生产：PROD 保护"),
    ("env.usage.unused", "unused", "未使用"),
    ("env.usage.one", "1 session", "1 个会话"),
    ("env.usage.many", "{count} sessions", "{count} 个会话"),
    (
        "env.none_yet",
        "No labels of your own yet. Add DEV, QA, DR, a customer name…",
        "还没有自定义标签。可以添加 DEV、QA、DR、客户名……",
    ),
    # --- Environment labels: the notices ----------------------------------------
    (
        "env.arm.one",
        "1 session labelled {labels} would lose the PROD guards. Press again within {seconds} s to confirm.",
        "{labels} 标签下的 1 个会话将失去 PROD 保护。在 {seconds} 秒内再按一次确认。",
    ),
    (
        "env.arm.many",
        "{count} sessions labelled {labels} would lose the PROD guards. Press again within {seconds} s to confirm.",
        "{labels} 标签下的 {count} 个会话将失去 PROD 保护。在 {seconds} 秒内再按一次确认。",
    ),
    (
        "env.save_failed",
        "The labels couldn't be saved ({error}); nothing changed.",
        "标签保存失败（{error}）；没有任何改动。",
    ),
    ("env.no_data_folder", "no data folder", "没有数据目录"),
    ("env.not_added", "Not added: {error}.", "未添加：{error}。"),
    ("env.not_changed", "Not changed: {error}.", "未修改：{error}。"),
    (
        "env.added",
        "Added “{name}”. Pick it in a session's Environment.",
        "已添加“{name}”。在会话的「环境」里选用它。",
    ),
    (
        "env.changed",
        "“{name}”: {colour}, {state}.",
        "“{name}”：{colour}，{state}。",
    ),
    ("env.state.prod_like", "production-like (PROD guards)", "类似生产（PROD 保护）"),
    ("env.state.not_prod_like", "not production-like", "非类似生产"),
    ("env.deleted", "Deleted “{name}”.", "已删除“{name}”。"),
    (
        "env.deleted.one",
        "Deleted “{name}”. 1 session keeps the tag as plain text.",
        "已删除“{name}”。1 个会话保留该标签作为纯文本。",
    ),
    (
        "env.deleted.many",
        "Deleted “{name}”. {count} sessions keep the tag as plain text.",
        "已删除“{name}”。{count} 个会话保留该标签作为纯文本。",
    ),
    ("env.exported", "Exported to {path}.", "已导出到 {path}。"),
    ("env.export_failed", "Couldn't export to {path}: {error}.", "无法导出到 {path}：{error}。"),
    ("env.import_empty", "{path} has no labels.", "{path} 里没有标签。"),
    (
        "env.import_failed",
        "Not imported from {path}: {error}.",
        "未能从 {path} 导入：{error}。",
    ),
    (
        "env.imported",
        "Imported from {path}: {added} added, {replaced} updated.",
        "已从 {path} 导入：新增 {added} 个，更新 {replaced} 个。",
    ),
]


def rust_str(s: str) -> str:
    return (
        s.replace("\\", "\\\\")
        .replace('"', '\\"')
        .replace("\n", "\\n")
        .replace("\t", "\\t")
        .replace("\r", "\\r")
    )


def emit(key: str, text: str, indent: str) -> str:
    one = f'{indent}("{key}", "{rust_str(text)}"),'
    if len(one) <= 100:
        return one
    pad = " " * (len(indent) + 4)
    return f'{indent}(\n{pad}"{key}",\n{pad}"{rust_str(text)}",\n{indent}),'


def block(indent: str, which: int) -> str:
    """The entries for one language: `which` 1 = English, 2 = Chinese."""
    lines = [f"{indent}// --- Settings chrome and environment labels (scripts/i18n/chrome.py) ----------"]
    for row in CHROME:
        lines.append(emit(row[0], row[which], indent))
    return "\n".join(lines)


if __name__ == "__main__":
    import sys

    which = int(sys.argv[1]) if len(sys.argv) > 1 else 1
    indent = sys.argv[2] if len(sys.argv) > 2 else "    "
    print(block(indent, which))
