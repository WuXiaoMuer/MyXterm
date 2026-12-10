#!/usr/bin/env python3
"""The sign-in cards (auth_card.rs), in English and Chinese.

Same shape as `chrome.py` / `upd.py`: (key, english, chinese). `python scripts/i18n/auth.py 1|2 <indent>`
prints the block for one catalogue.

What is never translated here: a host name, a user name, a port, a key fingerprint, a credential label, a
store name (the OS keychain's), a category code, or text the server sent. Only the card's own words are.
"""

AUTH = [
    # --- The unverified box -------------------------------------------------------
    ("auth.unverified", "FROM THE SERVER · NOT VERIFIED", "来自服务器 · 未校验"),
    ("auth.server_label", "SERVER:", "服务器："),
    ("auth.echo_shown", "shown while typing (server's choice)", "输入时显示（服务器的选择）"),
    # --- Card titles ----------------------------------------------------------------
    ("auth.title.host_key", "New host key", "新的主机密钥"),
    ("auth.title.password", "Password", "密码"),
    ("auth.title.key_passphrase", "Key passphrase", "密钥口令"),
    ("auth.title.question", "Sign-in question", "登录提问"),
    ("auth.title.send_stored", "Send stored password?", "发送已保存的密码？"),
    ("auth.title.proxy", "Sign in to the proxy?", "登录代理？"),
    # --- Card bodies ----------------------------------------------------------------
    (
        "auth.host_key.first",
        "First connection to {host}:{port} from this computer: its identity can't be checked yet. Compare the fingerprint with one from the host's owner before trusting it.",
        "这是本机首次连接 {host}:{port}：它的身份还无法核对。信任之前，请把指纹与主机所有者提供的一致指纹比对。",
    ),
    ("auth.kv.key_type", "Key type", "密钥类型"),
    ("auth.kv.fingerprint", "Fingerprint", "指纹"),
    ("auth.kv.expected", "Expected", "期望"),
    ("auth.kv.presented", "Presented", "对方出示"),
    ("auth.password.for", "Password for {user}@{host}{jump}.", "{user}@{host}{jump} 的密码。"),
    ("auth.password.jump", " (a jump host, not the target)", "（跳板机，不是目标主机）"),
    (
        "auth.password.system",
        "Password for {user}@{host} (system OpenSSH asks for it).",
        "{user}@{host} 的密码（由系统 OpenSSH 询问）。",
    ),
    (
        "auth.passphrase.unlock",
        "Unlock {path}{fingerprint} to sign in. The passphrase never leaves this computer.",
        "解锁 {path}{fingerprint} 以登录。口令不会离开本机。",
    ),
    (
        "auth.question.one",
        "The server asks 1 question (keyboard-interactive). The text below is the server's own; check it before answering.",
        "服务器提出了 1 个问题（keyboard-interactive）。下面的文字是服务器自己的；回答前请先核对。",
    ),
    (
        "auth.question.many",
        "The server asks {count} questions (keyboard-interactive). The text below is the server's own; check it before answering.",
        "服务器提出了 {count} 个问题（keyboard-interactive）。下面的文字是服务器自己的；回答前请先核对。",
    ),
    (
        "auth.send_stored.body",
        "“{credential}” asks for confirmation before each use. Send it to {user}@{host}:{port}?",
        "“{credential}”每次使用前都要求确认。把它发送给 {user}@{host}:{port}？",
    ),
    (
        "auth.proxy.body",
        "“{credential}” asks for confirmation before each use. Send it as {user} to the {proxy} proxy?",
        "“{credential}”每次使用前都要求确认。以 {user} 身份发送给 {proxy} 代理？",
    ),
    (
        "auth.proxy.unencrypted",
        "Proxy sign-in is not encrypted: anyone on the path to the proxy can read it.",
        "代理登录未加密：代理路径上的任何人都能读到它。",
    ),
    # --- Buttons --------------------------------------------------------------------
    ("auth.btn.trust_save", "Trust and save", "信任并保存"),
    ("auth.btn.trust_once", "Trust once", "仅本次信任"),
    ("auth.btn.cancel", "Cancel", "取消"),
    ("auth.btn.unlock_key", "Unlock key", "解锁密钥"),
    ("auth.btn.skip_key", "Skip key", "跳过此密钥"),
    ("auth.btn.sign_in", "Sign in", "登录"),
    ("auth.btn.type_in_terminal", "Type in terminal", "在终端中输入"),
    ("auth.btn.send_stored", "Send stored password", "发送已保存的密码"),
    ("auth.btn.type_instead", "Type it instead", "改为手动输入"),
    ("auth.btn.send_to_proxy", "Send to the proxy", "发送给代理"),
    ("auth.btn.disconnect", "Disconnect", "断开连接"),
    # --- Hints ----------------------------------------------------------------------
    (
        "auth.hint.host_key",
        "{prod}No default: click a button, or Tab to one and press Enter. Trust and save adds the key to known_hosts; Trust once is for this connection only · Esc: cancel",
        "{prod}没有默认按钮：点击某个按钮，或用 Tab 选中后按回车。「信任并保存」把密钥写入 known_hosts；「仅本次信任」只对本次连接有效 · Esc：取消",
    ),
    ("auth.hint.prod_prefix", "PROD. ", "生产环境。"),
    (
        "auth.hint.password.remember",
        "Enter: sign in · Tab: the checkbox, Space ticks it · Esc: cancel this connection",
        "回车：登录 · Tab：移到复选框，空格勾选 · Esc：取消本次连接",
    ),
    (
        "auth.hint.password",
        "Enter: sign in · Esc: cancel this connection",
        "回车：登录 · Esc：取消本次连接",
    ),
    (
        "auth.hint.passphrase",
        "Enter: unlock (on an empty field: skip this key) · Esc: cancel",
        "回车：解锁（输入框为空时：跳过此密钥）· Esc：取消",
    ),
    (
        "auth.hint.question",
        "Enter: send · Tab: next field · Esc: cancel this connection",
        "回车：发送 · Tab：下一个输入框 · Esc：取消本次连接",
    ),
    (
        "auth.hint.system.remember",
        "Enter: sign in · Tab: the checkbox, Space ticks it · Esc: type it in the terminal instead",
        "回车：登录 · Tab：移到复选框，空格勾选 · Esc：改为在终端中输入",
    ),
    (
        "auth.hint.system",
        "Enter: sign in · Esc: type it in the terminal instead",
        "回车：登录 · Esc：改为在终端中输入",
    ),
    (
        "auth.hint.send_stored",
        "No default: click Send, or Tab to it and press Enter · Esc: type the password instead",
        "没有默认按钮：点击「发送」，或用 Tab 选中后按回车 · Esc：改为手动输入密码",
    ),
    (
        "auth.hint.proxy",
        "No default: click Send, or Tab to it and press Enter · Esc: cancel this connection",
        "没有默认按钮：点击「发送」，或用 Tab 选中后按回车 · Esc：取消本次连接",
    ),
    ("auth.hint.disconnect", "Enter: disconnect and close this tab", "回车：断开连接并关闭此标签页"),
    ("auth.hint.close", "Enter: close this tab", "回车：关闭此标签页"),
    # --- Remember this password -----------------------------------------------------
    (
        "auth.remember.offer",
        "Remember this password in the {store} as “{label}” (stored only after a successful sign-in)",
        "在{store}中把它记为“{label}”（仅在登录成功后才保存）",
    ),
    (
        "auth.remember.update",
        "Update the saved password “{label}” in the {store} (only after a successful sign-in)",
        "更新{store}中已保存的密码“{label}”（仅在登录成功后才写入）",
    ),
    (
        "auth.remember.shared",
        "It is {count}: all of them sign in with the new password. If the sign-in fails, nothing is changed.",
        "它被 {count} 个会话使用：它们都会用新密码登录。如果登录失败，不做任何改动。",
    ),
    ("auth.remember.fail_unchanged", "If the sign-in fails, nothing is changed.", "如果登录失败，不做任何改动。"),
    (
        "auth.remember.prod",
        "PROD: the password is kept for this host only and never sent to another one.",
        "生产环境：该密码只为此主机保存，绝不会发给其他主机。",
    ),
    (
        "auth.remember.kept",
        "Kept for this host only, never in the sessions file. If the sign-in fails, nothing is stored.",
        "只为此主机保存，不写入会话文件。如果登录失败，不保存任何内容。",
    ),
    (
        "auth.remember.unticked",
        "Unticked: the typed password is used for this sign-in only; the saved one stays as it is.",
        "未勾选：输入的密码只用于本次登录；已保存的密码保持不变。",
    ),
    # --- The paused line (BUG-066) ---------------------------------------------------
    (
        "auth.paused.host_key",
        "Typing was paused while this host key is unconfirmed: nothing typed was sent.",
        "在此主机密钥未确认期间输入已暂停：输入的内容都没有发送。",
    ),
    (
        "auth.paused.question",
        "Typing was paused while this question is open: nothing typed was sent.",
        "在此问题未回答期间输入已暂停：输入的内容都没有发送。",
    ),
    (
        "auth.paused.moment",
        "Typing was paused for a moment when this card appeared: nothing typed was sent.",
        "此卡片出现时输入暂停了片刻：输入的内容都没有发送。",
    ),
    # --- Hard stops -----------------------------------------------------------------
    ("auth.stop.changed.title", "Host key changed: not connecting", "主机密钥已变更：不连接"),
    (
        "auth.stop.changed.lead",
        "This host's key changed. This can mean an attack. Verify with the host owner.",
        "此主机的密钥变了。这可能意味着攻击。请与主机所有者核实。",
    ),
    ("auth.stop.revoked.title", "Host key revoked: not connecting", "主机密钥已吊销：不连接"),
    (
        "auth.stop.revoked.lead",
        "known_hosts marks the key this host presented as @revoked. This can mean an attack. Verify with the host owner.",
        "known_hosts 把此主机出示的密钥标记为 @revoked。这可能意味着攻击。请与主机所有者核实。",
    ),
    ("auth.stop.unverifiable.title", "Host key can't be checked: not connecting", "无法核对主机密钥：不连接"),
    (
        "auth.stop.unverifiable.lead",
        "known_hosts line {line} pins this host but can't be read ({reason}), so the presented key can't be compared with it. Verify with the host owner.",
        "known_hosts 第 {line} 行固定了此主机，但无法读取（{reason}），因此无法把对方出示的密钥与它比对。请与主机所有者核实。",
    ),
    ("auth.stop.unsupported.title", "Host key can't be verified: not connecting", "无法校验主机密钥：不连接"),
    (
        "auth.stop.unsupported.lead",
        "{reason}. The built-in engine can't validate this host's key yet; the system ssh may.",
        "{reason}。内置引擎目前无法校验此主机的密钥；系统 ssh 也许可以。",
    ),
    (
        "auth.stop.nothing_sent",
        "Nothing was sent to this host: no password, no key signature.",
        "没有向此主机发送任何内容：没有密码，也没有密钥签名。",
    ),
    # --- Other failures ---------------------------------------------------------------
    ("auth.fail.title", "Couldn't connect ({category})", "无法连接（{category}）"),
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
    print(f"{indent}// --- Sign-in cards (scripts/i18n/auth.py) --------------------------------")
    for row in AUTH:
        print(emit(row[0], row[which], indent))
