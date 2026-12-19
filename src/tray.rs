use crate::{
    hotkeys::{CENTER, DOWN, FINE, LEFT, RIGHT, SAVE, TOGGLE, UP},
    position::Point,
};
use std::ptr::null;
use windows_sys::{
    core::w,
    Win32::{
        Foundation::{HWND, POINT},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

pub(crate) const TRAY: u32 = WM_APP + 1;
pub(crate) const EXIT: usize = 8;
pub(crate) const HALF_STEP: usize = 9;

/// 弹出菜单时的状态快照，避免菜单直接访问主窗口的线程局部变量。
pub(crate) struct MenuState {
    pub(crate) offset: Point,
    pub(crate) visible: bool,
    pub(crate) save_failed: bool,
    pub(crate) half_mode: bool,
    pub(crate) missing: Vec<&'static str>,
}

unsafe fn notify(hwnd: HWND, command: u32) -> bool {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: TRAY,
        // MAKEINTRESOURCEW(1) 传递资源编号，系统不会解引用它。
        hIcon: LoadIconW(GetModuleHandleW(null()), std::ptr::without_provenance(1)),
        ..Default::default()
    };
    let tip = "红点准星 · Rust 版 · 右键微调";
    // 通过局部数组设置提示，兼容 Win32 的紧凑结构布局。
    let mut buf = [0u16; 128];
    for (dst, src) in buf.iter_mut().zip(tip.encode_utf16()) {
        *dst = src;
    }
    data.szTip = buf;
    Shell_NotifyIconW(command, &data) != 0
}

pub(crate) unsafe fn add(hwnd: HWND) -> bool {
    notify(hwnd, NIM_ADD)
}

pub(crate) unsafe fn remove(hwnd: HWND) {
    notify(hwnd, NIM_DELETE);
}

// 仅返回用户选择的命令，菜单关闭后由主窗口处理。
pub(crate) unsafe fn menu(hwnd: HWND, state: MenuState) -> usize {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return 0;
    }
    let MenuState {
        offset,
        visible,
        save_failed,
        half_mode,
        missing,
    } = state;
    let [x, y] = offset.map(|v| v as f64 / 2.0);
    let info = |msg: String| {
        let label: Vec<_> = msg.encode_utf16().chain([0]).collect();
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, label.as_ptr());
    };
    info(format!("相对主屏中心   X {x:+.1}   Y {y:+.1} px"));
    if save_failed {
        info("上次自动保存失败".into());
    }
    if !missing.is_empty() {
        info(format!(
            "正在重试 Ctrl+Shift 组合键：{}",
            missing.join("、")
        ));
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(
        menu,
        MF_STRING,
        TOGGLE,
        if visible {
            w!("隐藏\tCtrl+Shift+O")
        } else {
            w!("显示\tCtrl+Shift+O")
        },
    );
    if visible {
        let check = if half_mode { MF_CHECKED } else { MF_UNCHECKED };
        AppendMenuW(
            menu,
            MF_STRING | check,
            HALF_STEP,
            w!("Ctrl+Shift+方向键改为半像素"),
        );
        let sub = CreatePopupMenu();
        if !sub.is_null() {
            for (id, label) in [
                (UP, w!("↑  上移")),
                (DOWN, w!("↓  下移")),
                (LEFT, w!("←  左移")),
                (RIGHT, w!("→  右移")),
            ] {
                AppendMenuW(sub, MF_STRING, id | FINE, label);
            }
            if AppendMenuW(menu, MF_POPUP, sub as usize, w!("微调 0.5 像素")) == 0 {
                DestroyMenu(sub);
            }
        }
        AppendMenuW(menu, MF_STRING, CENTER, w!("恢复默认位置\tCtrl+Shift+P"));
        AppendMenuW(menu, MF_STRING, SAVE, w!("立即保存\tCtrl+Shift+I"));
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    AppendMenuW(menu, MF_STRING, EXIT, w!("退出"));
    let mut cursor = POINT::default();
    GetCursorPos(&mut cursor);
    SetForegroundWindow(hwnd);
    let id = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        cursor.x,
        cursor.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(menu);
    PostMessageW(hwnd, WM_NULL, 0, 0);
    id as usize
}
