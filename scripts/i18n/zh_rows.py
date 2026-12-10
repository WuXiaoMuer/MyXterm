#!/usr/bin/env python3
"""The zh-CN translation of the settings rows, as a table, plus the block generator.

A separate file because the translation is the part a human edits: `python scripts/i18n/zh_rows.py`
rewrites the zh_cn settings-row block of catalogues.rs from this table, so the English source and the
Chinese text stay side by side in one place.

The placeholder tokens ({folder}, {session}, ...) and the product names (MyXterm, MobaXterm, PuTTY,
SecureCRT, RDP, SFTP, PROD/STG/LAB) are never translated.
"""

# id -> (label, help). `None` as help = no help text in the English source.
ZH = {
    "language": (
        "语言",
        "界面显示的语言。终端输出、主机名和命令永远不翻译。",
    ),
    "theme": (
        "主题",
        "跟随系统，或始终使用深色、浅色或高对比度。",
    ),
    "command_bar_pinned": (
        "固定命令栏",
        "不固定时不占空间；标签栏上的 ☰ 按钮可以呼出它。",
    ),
    "command_bar_labels": (
        "命令栏按钮显示文字",
        "在图标旁显示文字。窗口变窄时会自动隐藏。",
    ),
    "ui_font": (
        "界面字体",
        "使用本机的系统字体。",
    ),
    "terminal_font": (
        "终端字体",
        "内置 JetBrains Mono，关闭连字。用 ⌘+ / ⌘− 缩放（Windows 和 Linux 上是 Ctrl+Shift）。",
    ),
    "log_sessions": (
        "记录会话日志",
        "把每个新终端窗格收到的内容写入文件。「窗格 → 开始/停止记录」任何时候都可用。",
    ),
    "log_folder": (
        "日志文件夹",
        "完整路径，或 ~/ 表示主目录。留空则使用 MyXterm 数据目录。",
    ),
    "log_template": (
        "日志文件名",
        "{folder} {session} {host} {user} {port} {date} {time} {year} {month} {day} {pid}；用 / 创建子文件夹。系统不允许的字符会变成 _；文件名总是以 .log 或 .txt 结尾。每个已保存的会话可以在它的「日志」页单独覆盖。",
    ),
    "log_format": (
        "日志格式",
        "纯文本：所见即所得，去掉颜色和控制码。原始：收到什么字节就存什么（可用 cat 回放）。",
    ),
    "log_timestamps": (
        "每行加时间戳",
        "ISO 8601，带毫秒，可用本地时间或 UTC。仅对纯文本日志生效。",
    ),
    "log_if_exists": (
        "日志文件已存在时",
        "新建文件：自动加序号（name-1.log）。追加：继续写你自己的私有文件，每次连接加一行文件头；追加的日志不会按大小切分。",
    ),
    "log_header": (
        "文件头和文件尾",
        "纯文本日志：新日志和追加日志都会写一行会话、主机和开始时间，结束时再写一行结束时间。默认开启；追加时始终开启。远程主机也能打印出看起来一样的行，所以日志是记录，不是证据。",
    ),
    "log_rotate": (
        "达到大小后新建文件",
        "切分永远不会把一行截成两半：文件在超过大小后的第一个行尾结束。",
    ),
    "log_lock_input": (
        "写日志失败时锁定输入",
        "当日志写不进去时（磁盘已满、文件夹被删），在你重试或停止记录之前，你输入的内容不会发给会话。",
    ),
    "highlight_output": (
        "高亮输出",
        "给错误、警告和状态变化（链路断开或恢复）上色，并把时间戳调暗。只处理服务器没上色的文字；全屏程序里不生效；复制的文字和日志不受影响。",
    ),
    "highlight_rich": (
        "丰富着色",
        "还会给 IP 和 MAC 地址、接口名、URL 以及 ok、running 这类词上色，和 MobaXterm 一样。画面更花：网络输出的每一行都会出现好几种颜色。",
    ),
    "copy_on_select": (
        "选中即复制",
        "在终端里用鼠标选中文字，松开按钮就进剪贴板，和 PuTTY 一样。它会替换剪贴板里原有的内容。关闭时用 ⌘C 复制（Windows 和 Linux 上是 Ctrl+Shift+C）。",
    ),
    "mouse_paste": (
        "鼠标粘贴",
        "右键、中键或任一按钮把剪贴板粘贴进终端，和 PuTTY 一样。多行内容或含隐藏字符时仍需按回车确认。PROD 会话中永不生效：那里用 ⌘V 粘贴（Windows 和 Linux 上是 Ctrl+Shift+V）。",
    ),
    "files_auto_open": (
        "自动打开文件面板",
        "当 SSH 会话的服务器提供 SFTP 时，文件面板会自动连接并打开。",
    ),
    "environment_labels": (
        "环境标签",
        "在 PROD、STG 和 LAB 之外加上你自己的环境：一个名称和一种颜色。类似生产的环境会套用 PROD 的全部保护。在下方编辑。",
    ),
    "recent": (
        "最近的主机",
        "你最近打开的会话，显示在主机列表顶部。只保存标识，只存在本机。",
    ),
    "lock_arrangement": (
        "锁定会话树",
        "会话侧边栏里不能拖动、剪切粘贴、重命名或删除。用于共用控制台。",
    ),
    "rdp_client": (
        "RDP 客户端",
        "内置：RDP 会话在 MyXterm 标签页里打开，带身份条和窗格内登录，不需要其他程序。系统程序：在本机的 RDP 程序里打开（Windows App、远程桌面连接、Remmina、FreeRDP）。选中的那个不可用时，会改用另一个并给出提示。会话自己的「打开方式」设置优先。使用 SSH 隧道的会话始终在系统程序里打开。内置客户端目前不支持驱动器和声音。",
    ),
    "rdp_clipboard": (
        "RDP 标签页里的剪贴板",
        "在本机和远程会话之间复制粘贴文字。只有当你在该标签页里操作时远程端索要，你的文字才会发过去；远程端复制的文字只有在你刚用过该标签页后才到达你的剪贴板（否则会出现「复制远程文字」）。PROD 主机只在你主动粘贴时才收到你的文字，多行文字需要再按一次粘贴。在 macOS 上，⌘C、⌘X 和 ⌘V 会按 Ctrl 发送。文件（对 PROD 主机不生效）：远程端复制的文件会显示为「保存 N 个远程文件…」，只有你选了文件夹才下载，且绝不覆盖已有文件；你的文件通过「发送文件…」、拖到桌面上，或粘贴在 Finder 或资源管理器里复制的文件发过去，并在你离开该标签页时从远程剪贴板清除。文件夹：暂不支持。",
    ),
    "restore_last_session": (
        "启动时恢复上次会话",
        "重新打开你上次开着的标签页，但不连接：每个都等你点「连接」。会把打开的标签页（包括未保存的主机和文件夹）记在 last-session.toml 里；关闭此项会删除该文件。",
    ),
    "connect_restored": (
        "自动连接恢复的标签页",
        "恢复出来的和批量打开的标签页会自己连接，一次四个。PROD、带启动命令的会话和未保存的主机除外：那些等你点「连接」。",
    ),
    "open_many_cold": (
        "打开文件夹和所选项但不连接",
        "「全部打开」和「打开所选」只添加标签页，每个都等你点「连接」。关闭时它们会一次连接四个（PROD 始终等待）。",
    ),
    "data_location": (
        "MyXterm 存放文件的位置",
        "设置、已保存的会话、隧道、日志和已知主机。密码永远不在这里。",
    ),
    "saved_passwords": (
        "已保存的密码",
        "只存在本机的系统密钥链里，永远不会写进 MyXterm 的文件。",
    ),
    "updates": (
        "检查更新",
        "在你选择之前保持关闭。只从 github.com 取一个带签名的小文件，不含任何标识。设置、预览、跳过的版本和回退都在「更新」页。",
    ),
}


def rust_str(s: str) -> str:
    return (
        s.replace("\\", "\\\\")
        .replace('"', '\\"')
        .replace("\n", "\\n")
        .replace("\t", "\\t")
        .replace("\r", "\\r")
    )


def emit(key: str, text: str) -> str:
    one = f'        ("{key}", "{rust_str(text)}"),'
    if len(one) <= 100:
        return one
    return f'        (\n            "{key}",\n            "{rust_str(text)}",\n        ),'


if __name__ == "__main__":
    print("        // --- Settings page: the rows (scripts/i18n/zh_rows.py) -------------------")
    for rid, (label, help_) in ZH.items():
        print(emit(f"settings.{rid}.label", label))
        if help_:
            print(emit(f"settings.{rid}.help", help_))
