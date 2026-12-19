use std::cell::Cell;
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::{KillTimer, SetTimer},
    },
};

pub const TOGGLE: usize = 1;
pub const CENTER: usize = 2;
pub const SAVE: usize = 3;
pub const LEFT: usize = 4;
pub const RIGHT: usize = 5;
pub const UP: usize = 6;
pub const DOWN: usize = 7;
pub const FINE: usize = 16;
pub const RETRY_TIMER: usize = 2;

const KEYS: [(usize, u16, &str); 11] = [
    (TOGGLE, VK_O, "O"),
    (CENTER, VK_P, "P"),
    (SAVE, VK_I, "I"),
    (LEFT, VK_LEFT, "←"),
    (RIGHT, VK_RIGHT, "→"),
    (UP, VK_UP, "↑"),
    (DOWN, VK_DOWN, "↓"),
    (LEFT | FINE, VK_LEFT, "Alt+←"),
    (RIGHT | FINE, VK_RIGHT, "Alt+→"),
    (UP | FINE, VK_UP, "Alt+↑"),
    (DOWN | FINE, VK_DOWN, "Alt+↓"),
];

thread_local! {
    // 仅在窗口线程读写，避免重复注册同一快捷键。
    static REGISTERED: Cell<u32> = const { Cell::new(0) };
}

pub fn missing(visible: bool) -> Vec<&'static str> {
    KEYS.iter()
        .filter_map(|&(id, _, label)| {
            ((visible || id == TOGGLE) && REGISTERED.get() & (1 << id) == 0).then_some(label)
        })
        .collect()
}

// 隐藏后释放编辑器也常用的快捷键，仅保留显示开关。只在有冲突时重试。
pub unsafe fn sync(hwnd: HWND, visible: bool) {
    let mut mask = REGISTERED.get();
    let mut retry = false;
    for (id, key, _) in KEYS {
        let bit = 1 << id;
        let wanted = visible || id == TOGGLE;
        if mask & bit != 0 {
            if !wanted {
                UnregisterHotKey(hwnd, id as i32);
                mask &= !bit;
            }
        } else if wanted {
            let mut mods = MOD_CONTROL | MOD_SHIFT;
            if id & FINE != 0 {
                mods |= MOD_ALT;
            }
            if id <= SAVE {
                mods |= MOD_NOREPEAT;
            }
            if RegisterHotKey(hwnd, id as i32, mods, key.into()) != 0 {
                mask |= bit;
            } else {
                retry = true;
            }
        }
    }
    REGISTERED.set(mask);
    if retry {
        SetTimer(hwnd, RETRY_TIMER, 3000, None);
    } else {
        KillTimer(hwnd, RETRY_TIMER);
    }
}

pub unsafe fn release(hwnd: HWND) {
    KillTimer(hwnd, RETRY_TIMER);
    let mask = REGISTERED.replace(0);
    for (id, _, _) in KEYS {
        if mask & (1 << id) != 0 {
            UnregisterHotKey(hwnd, id as i32);
        }
    }
}
