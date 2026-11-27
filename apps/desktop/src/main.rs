//! MyXterm desktop app (v0.1, macOS first). GPUI shell around `myxterm-terminal` sessions.

#![forbid(unsafe_code)]

mod about;
mod assets;
mod connect;
mod files_panel;
mod keys;
mod session_editor;
mod terminal_view;
mod text_input;
mod theme;
mod workspace;

use gpui::{
    App, Bounds, KeyBinding, Menu, MenuItem, SystemMenuType, TitlebarOptions, WindowBounds,
    WindowOptions, actions, point, prelude::*, px, size,
};
use gpui_platform::application;
use workspace::Workspace;

actions!(
    myxterm,
    [
        Quit,
        NewTab,
        CloseTab,
        NextTab,
        PrevTab,
        OpenAbout,
        QuickConnect,
        Copy,
        Paste,
        ClearScrollback,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        Minimize,
        ToggleSidebar,
        ToggleFiles,
        ImportMobaXterm,
        ShowHosts,
        NewSession,
        EditSession,
        DuplicateSession,
        SessionActions
    ]
);

// Select tab N (1–8; 9 = last), like Terminal.app and browsers.
actions!(
    myxterm,
    [
        SelectTab1, SelectTab2, SelectTab3, SelectTab4, SelectTab5, SelectTab6, SelectTab7,
        SelectTab8, SelectTab9
    ]
);

fn bindings(cx: &mut App) {
    let mut b = vec![
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-t", NewTab, None),
        KeyBinding::new("cmd-w", CloseTab, None),
        KeyBinding::new("cmd-shift-]", NextTab, None),
        KeyBinding::new("cmd-shift-[", PrevTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PrevTab, None),
        KeyBinding::new("cmd-k", QuickConnect, None),
        KeyBinding::new("cmd-o", QuickConnect, None),
        KeyBinding::new("cmd-c", Copy, None),
        KeyBinding::new("cmd-v", Paste, None),
        KeyBinding::new("cmd-shift-k", ClearScrollback, None),
        KeyBinding::new("cmd-=", ZoomIn, None),
        KeyBinding::new("cmd-+", ZoomIn, None),
        KeyBinding::new("cmd--", ZoomOut, None),
        KeyBinding::new("cmd-0", ZoomReset, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-b", ToggleSidebar, None),
        KeyBinding::new("cmd-shift-l", ToggleFiles, None),
        KeyBinding::new("cmd-shift-h", ShowHosts, None),
        KeyBinding::new("cmd-n", NewSession, None),
        KeyBinding::new("cmd-e", EditSession, None),
        KeyBinding::new("cmd-d", DuplicateSession, None),
        KeyBinding::new("shift-f10", SessionActions, None),
    ];
    b.extend([
        KeyBinding::new("cmd-1", SelectTab1, None),
        KeyBinding::new("cmd-2", SelectTab2, None),
        KeyBinding::new("cmd-3", SelectTab3, None),
        KeyBinding::new("cmd-4", SelectTab4, None),
        KeyBinding::new("cmd-5", SelectTab5, None),
        KeyBinding::new("cmd-6", SelectTab6, None),
        KeyBinding::new("cmd-7", SelectTab7, None),
        KeyBinding::new("cmd-8", SelectTab8, None),
        KeyBinding::new("cmd-9", SelectTab9, None),
    ]);
    cx.bind_keys(b);
}

fn menus(cx: &mut App) {
    cx.set_menus([
        Menu::new("MyXterm").items([
            MenuItem::action("About MyXterm", OpenAbout),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Quit MyXterm", Quit),
        ]),
        Menu::new("Shell").items([
            MenuItem::action("New Tab", NewTab),
            MenuItem::action("Hosts", ShowHosts),
            MenuItem::action("New Session…", NewSession),
            MenuItem::action("Edit Session…", EditSession),
            MenuItem::action("Duplicate Session", DuplicateSession),
            MenuItem::action("Session Actions…", SessionActions),
            MenuItem::action("Connect…", QuickConnect),
            MenuItem::action("Import MobaXterm Sessions…", ImportMobaXterm),
            MenuItem::separator(),
            MenuItem::action("Close Tab", CloseTab),
        ]),
        Menu::new("Edit").items([
            MenuItem::action("Copy", Copy),
            MenuItem::action("Paste", Paste),
            MenuItem::separator(),
            MenuItem::action("Clear Scrollback", ClearScrollback),
        ]),
        Menu::new("View").items([
            MenuItem::action("Zoom In", ZoomIn),
            MenuItem::action("Zoom Out", ZoomOut),
            MenuItem::action("Actual Size", ZoomReset),
            MenuItem::separator(),
            MenuItem::action("Toggle Sessions Sidebar", ToggleSidebar),
            MenuItem::action("Toggle Files Panel", ToggleFiles),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::separator(),
            MenuItem::action("Show Next Tab", NextTab),
            MenuItem::action("Show Previous Tab", PrevTab),
        ]),
    ]);
}

/// Process start, for `MYXTERM_TRACE_STARTUP=1` (prints time to the first Workspace render on stderr).
pub static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn main() {
    STARTED.get_or_init(std::time::Instant::now);
    application()
        .with_assets(assets::Assets)
        .run(|cx: &mut App| {
            bindings(cx);
            text_input::bind_keys(cx);
            menus(cx);
            cx.on_action(|_: &Quit, cx| cx.quit());
            let bounds = Bounds::centered(None, size(px(1180.0), px(760.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("MyXterm".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(12.0), px(11.0))),
                }),
                window_min_size: Some(size(px(480.0), px(300.0))),
                ..Default::default()
            };
            cx.open_window(options, |window, cx| {
                cx.new(|cx| Workspace::new(window, cx))
            })
            .expect("open the main window");
            cx.activate(true);
        });
}
