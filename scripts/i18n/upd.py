#!/usr/bin/env python3
"""The Updates page and its sheets, in English and Chinese.

Same shape as `chrome.py`: (key, english, chinese). `python scripts/i18n/upd.py 1|2 <indent>` prints
the block to paste into the English or the Chinese catalogue.

Placeholders are `{name}`. Product names (MyXterm, GitHub, PRODUCTION) stay as they are; a command, a
path or a version is never translated.
"""

UPD = [
    # --- The consent strip ---------------------------------------------------------
    (
        "upd.strip.ask",
        "Check for updates daily? Fetches a small signed file from github.com. No identifiers, no version, no system details. GitHub sees your IP address, as with any download.",
        "每天检查更新？只从 github.com 取一个带签名的小文件。不含任何标识、版本或系统信息。GitHub 会看到你的 IP 地址，和任何下载一样。",
    ),
    ("upd.strip.turn_on", "Turn on", "开启"),
    ("upd.strip.keep_off", "Keep off", "保持关闭"),
    ("upd.strip.details", "Details", "详情"),
    ("upd.strip.not_now", "Not now (asked once more on a later launch)", "暂不（下次启动还会再问一次）"),
    # --- Section headings -----------------------------------------------------------
    ("upd.section.status", "Status", "状态"),
    ("upd.section.available", "Available", "可用"),
    ("upd.section.settings", "Settings", "设置"),
    ("upd.section.previous", "Previous version", "上一个版本"),
    ("upd.section.skipped", "Skipped versions", "已跳过的版本"),
    ("upd.section.what_is_sent", "What is sent", "发送的内容"),
    ("upd.section.signing_keys", "Signing keys", "签名密钥"),
    # --- Status rows: the label, then its value ------------------------------------
    ("upd.fact.policy", "Policy", "策略"),
    ("upd.fact.checks", "Checks", "检查"),
    ("upd.fact.last", "Last check", "上次检查"),
    ("upd.fact.next", "Next check", "下次检查"),
    ("upd.fact.managed_by", "Managed by", "管理方"),
    ("upd.fact.source", "Source", "来源"),
    ("upd.fact.now", "Now", "当前"),
    (
        "upd.consent.undecided",
        "You have not chosen yet: no checks are made until you do.",
        "你还没有选择：在选择之前不会进行任何检查。",
    ),
    ("upd.consent.off", "Update checks are off.", "更新检查已关闭。"),
    ("upd.consent.on", "On: {frequency}.", "已开启：{frequency}。"),
    ("upd.never", "Never", "从未"),
    ("upd.only_when_asked", "Only when you ask", "仅在你要求时"),
    ("upd.mirror_only", "Mirror only: {mirrors}", "仅镜像：{mirrors}"),
    ("upd.phase.checking", "Checking… {seconds} s", "正在检查… {seconds} 秒"),
    ("upd.phase.downloading", "Downloading {done} of {total}", "正在下载 {done} / {total}"),
    ("upd.phase.verifying", "Verifying the download…", "正在校验下载内容…"),
    (
        "upd.phase.ready",
        "{version} is ready and installs when you quit.",
        "{version} 已就绪，会在你退出时安装。",
    ),
    # --- Settings -------------------------------------------------------------------
    ("upd.check.title", "Check for updates", "检查更新"),
    ("upd.previews.title", "Include preview builds", "包含预览版"),
    ("upd.when_found.title", "When an update is found", "发现更新时"),
    ("upd.auto.tell_me", "Tell me", "通知我"),
    ("upd.auto.download", "Download it, install when I quit", "下载，退出时安装"),
    ("upd.check_now", "Check now", "立即检查"),
    ("upd.cancel_download", "Cancel download", "取消下载"),
    # --- Previous version -----------------------------------------------------------
    ("upd.revert.reverts", "Reverts to {version} when you quit.", "退出时回退到 {version}。"),
    ("upd.revert.kept", "{version} kept until {until}.", "{version} 保留到 {until}。"),
    ("upd.revert.dont", "Don't revert", "不回退"),
    ("upd.revert.do", "Revert…", "回退…"),
    # --- The offer ------------------------------------------------------------------
    (
        "upd.released_you_have",
        "Released {date} · you have {version}{download}",
        "发布于 {date} · 你当前是 {version}{download}",
    ),
    ("upd.download_size", " · download {size}", " · 下载包 {size}"),
    (
        "upd.signed_by",
        "Signed by the MyXterm release key …{signer} · verified {verified} · source: {source}",
        "由 MyXterm 发布密钥 …{signer} 签名 · 校验于 {verified} · 来源：{source}",
    ),
    ("upd.security_severity", "Security update, severity {severity}.", "安全更新，严重程度 {severity}。"),
    (
        "upd.known_issue",
        "This version has a known security issue. Nothing will restart unless you choose it.",
        "此版本有已知的安全问题。除非你选择，否则不会重启任何东西。",
    ),
    ("upd.notes_on_web", "Full notes on the web:", "完整说明见网页："),
    ("upd.unskip", "Un-skip", "取消跳过"),
    (
        "upd.keys",
        "Release key {release} · root key {root} (published in docs/release/UPDATE_KEYS.md)",
        "发布密钥 {release} · 根密钥 {root}（公布在 docs/release/UPDATE_KEYS.md）",
    ),
    (
        "upd.no_keys",
        "No signing keys in this build: it trusts no update data.",
        "此构建没有签名密钥：它不信任任何更新数据。",
    ),
    ("upd.failed_rolled_back", "{version} failed to start on this computer and was rolled back.", "{version} 在本机启动失败，已回滚。"),
    ("upd.try_again", "Try again", "重试"),
    ("upd.install_on_quit", "Download and install when I quit", "下载并在退出时安装"),
    ("upd.restart_now", "Restart now…", "立即重启…"),
    ("upd.copy_command", "Copy command", "复制命令"),
    ("upd.open_in_browser", "Download in the browser", "在浏览器中下载"),
    ("upd.mute", "Mute for 7 days", "静音 7 天"),
    ("upd.skip", "Skip this version", "跳过此版本"),
    ("upd.remind_tomorrow", "Remind me tomorrow", "明天提醒我"),
    ("upd.remind_week", "In a week", "一周后"),
    # --- The restart / revert sheet -------------------------------------------------
    ("upd.sheet.revert_on_quit", "Revert when I quit", "退出时回退"),
    ("upd.sheet.install_on_quit", "Install when I quit", "退出时安装"),
    ("upd.sheet.cancel", "Cancel", "取消"),
    ("upd.sheet.verb.revert", "Revert", "回退"),
    ("upd.sheet.verb.restart", "Restart", "重启"),
    ("upd.sheet.sessions.one", "1 session", "1 个会话"),
    ("upd.sheet.sessions.many", "{count} sessions", "{count} 个会话"),
    ("upd.sheet.now", "{verb} now", "立即{verb}"),
    ("upd.sheet.now_close", "{verb} now and close {sessions}", "立即{verb}并关闭 {sessions}"),
    (
        "upd.sheet.now_close_prod",
        "{verb} now and close {sessions} ({count} PRODUCTION)",
        "立即{verb}并关闭 {sessions}（{count} 个生产环境）",
    ),
    ("upd.sheet.and_more", "and {count} more", "还有 {count} 个"),
    ("upd.sheet.title.reverting_stops", "Reverting stops what is running", "回退会停止正在运行的程序"),
    ("upd.sheet.title.restarting_stops", "Restarting stops what is running", "重启会停止正在运行的程序"),
    ("upd.sheet.title.reverting_close", "Reverting will close {sessions}", "回退将关闭 {sessions}"),
    ("upd.sheet.title.restarting_close", "Restarting will close {sessions}", "重启将关闭 {sessions}"),
    ("upd.sheet.also_stops", "Also stops: {work}.", "同时停止：{work}。"),
    (
        "upd.sheet.closed_not_suspended",
        "Sessions will be closed, not suspended. They reopen as cold tabs; nothing reconnects by itself.",
        "会话会被关闭，而不是挂起。它们会以未连接的标签页重新打开；不会自动重连。",
    ),
    (
        "upd.sheet.revert_restores",
        "Reverting restores the session store from the snapshot taken before the update: changes made since then are lost unless you export them first.",
        "回退会把会话库恢复到更新前的快照：此后所做的修改会丢失，除非你先导出。",
    ),
    (
        "upd.sheet.unsaved",
        "The session editor has unsaved changes: save or close it before restarting.",
        "会话编辑器有未保存的修改：重启前请先保存或关闭它。",
    ),
    (
        "upd.sheet.hint.revert",
        "↩ reverts when you quit · tab, then space to revert now · esc cancels",
        "↩ 退出时回退 · Tab 后按空格立即回退 · Esc 取消",
    ),
    (
        "upd.sheet.hint.install",
        "↩ installs when you quit · tab, then space to restart · esc cancels",
        "↩ 退出时安装 · Tab 后按空格立即重启 · Esc 取消",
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


if __name__ == "__main__":
    import sys

    which = int(sys.argv[1]) if len(sys.argv) > 1 else 1
    indent = sys.argv[2] if len(sys.argv) > 2 else "    "
    print(f"{indent}// --- Updates page and its sheets (scripts/i18n/upd.py) -------------------")
    for row in UPD:
        print(emit(row[0], row[which], indent))
