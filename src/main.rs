#![windows_subsystem = "windows"]

mod hotkeys;
mod overlay;
mod position;
mod settings;
mod tray;

use hotkeys::{CENTER, DOWN, FINE, LEFT, RIGHT, SAVE, TOGGLE, UP};
use position::Point;
use std::{
    cell::Cell,
    io,
    ptr::{null, null_mut},
};
use tray::{EXIT, HALF_STEP, TRAY};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        System::Threading::CreateMutexW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
};

const CLASS: *const u16 = w!("EleRed.Native.2");
const SAVE_TIMER: usize = 1;

thread_local! {
    // 不从窗口矩形反推偏移，避免切换分辨率时混用新旧坐标。
    static OFFSET: Cell<Point> = const { Cell::new(position::DEFAULT_OFFSET) };
    static DIRTY: Cell<bool> = const { Cell::new(false) };
    static SAVE_FAILED: Cell<bool> = const { Cell::new(false) };
    static HALF_MODE: Cell<bool> = const { Cell::new(false) };
}

fn report(message: &str) {
    let msg: Vec<_> = message.encode_utf16().chain([0]).collect();
    unsafe {
        MessageBoxW(null_mut(), msg.as_ptr(), w!("红点准星"), MB_ICONWARNING);
    }
}

unsafe fn flush(hwnd: HWND, manual: bool) {
    KillTimer(hwnd, SAVE_TIMER);
    if !manual && !DIRTY.get() {
        return;
    }
    match settings::save(OFFSET.get()) {
        Ok(()) => {
            DIRTY.set(false);
            SAVE_FAILED.set(false);
        }
        Err(err) => {
            // 写入失败时保留内存中的偏移，下次移动、手动保存或退出再试。
            DIRTY.set(true);
            let warned = SAVE_FAILED.replace(true);
            if manual || !warned {
                report(&format!("保存位置失败：{err}"));
            }
        }
    }
}

unsafe fn calibrate(hwnd: HWND, offset: Point) {
    if let Err(err) = overlay::place(hwnd, offset) {
        report(&format!("更新准星失败：{err}"));
        return;
    }
    OFFSET.set(offset);
    DIRTY.set(true);
    // 连按期间只更新画面。停手后写一次，若定时器不可用则立即写入。
    if SetTimer(hwnd, SAVE_TIMER, 250, None) == 0 {
        flush(hwnd, false);
    }
}

unsafe fn action(hwnd: HWND, id: usize) {
    let step = if id & FINE != 0 || HALF_MODE.get() {
        1
    } else {
        2
    };
    match id & !FINE {
        TOGGLE => {
            let show = IsWindowVisible(hwnd) == 0;
            ShowWindow(hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
            hotkeys::sync(hwnd, show);
            if !show {
                flush(hwnd, false);
            }
        }
        CENTER => calibrate(hwnd, position::DEFAULT_OFFSET),
        SAVE => flush(hwnd, true),
        HALF_STEP => HALF_MODE.set(!HALF_MODE.get()),
        EXIT => {
            DestroyWindow(hwnd);
        }
        direction @ (LEFT | RIGHT | UP | DOWN) => {
            let delta = match direction {
                LEFT => [-step, 0],
                RIGHT => [step, 0],
                UP => [0, -step],
                _ => [0, step],
            };
            calibrate(
                hwnd,
                position::shifted(overlay::screen(), OFFSET.get(), delta),
            );
        }
        _ => {}
    }
}

// 所有窗口和托盘操作都在创建窗口的线程上执行。
unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY if wp == TOGGLE || IsWindowVisible(hwnd) != 0 => action(hwnd, wp),
        WM_TIMER if wp == SAVE_TIMER => flush(hwnd, false),
        WM_TIMER if wp == hotkeys::RETRY_TIMER => hotkeys::sync(hwnd, IsWindowVisible(hwnd) != 0),
        WM_DISPLAYCHANGE => {
            if let Err(err) = overlay::place(hwnd, OFFSET.get()) {
                report(&format!("重新定位失败：{err}"));
            }
        }
        WM_QUERYENDSESSION => {
            flush(hwnd, false);
            return 1;
        }
        TRAY if lp as u32 == WM_RBUTTONUP => {
            let visible = IsWindowVisible(hwnd) != 0;
            let state = tray::MenuState {
                offset: OFFSET.get(),
                visible,
                save_failed: SAVE_FAILED.get(),
                half_mode: HALF_MODE.get(),
                missing: hotkeys::missing(visible),
            };
            let id = tray::menu(hwnd, state);
            action(hwnd, id);
        }
        WM_DESTROY => {
            hotkeys::release(hwnd);
            flush(hwnd, false);
            tray::remove(hwnd);
            PostQuitMessage(0);
        }
        _ if msg >= 0xc000 && msg == RegisterWindowMessageW(w!("TaskbarCreated")) => {
            tray::add(hwnd);
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

unsafe fn run() -> io::Result<()> {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    // 互斥量由进程持有至退出，重复启动只通知本应用关闭。
    let lock = CreateMutexW(null(), 0, w!("Local\\EleRed.Native.2"));
    if lock.is_null() {
        return Err(io::Error::last_os_error());
    }
    if GetLastError() == ERROR_ALREADY_EXISTS {
        // 快速连续启动时首个实例可能刚创建互斥量，还没有窗口。
        for _ in 0..20 {
            let previous = FindWindowW(CLASS, null());
            if !previous.is_null() {
                if PostMessageW(previous, WM_CLOSE, 0, 0) == 0 {
                    return Err(io::Error::last_os_error());
                }
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        return Ok(());
    }
    let hwnd = overlay::create(CLASS, Some(wnd_proc))?;
    match settings::load() {
        Ok(offset) => OFFSET.set(offset),
        Err(err) => report(&format!("无法读取上次位置，暂用默认位置：{err}")),
    }
    overlay::place(hwnd, OFFSET.get())?;
    if !tray::add(hwnd) {
        return Err(io::Error::other("无法创建托盘图标"));
    }
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    hotkeys::sync(hwnd, true);
    let mut msg = MSG::default();
    loop {
        match GetMessageW(&mut msg, null_mut(), 0, 0) {
            -1 => return Err(io::Error::last_os_error()),
            0 => return Ok(()),
            _ => {
                DispatchMessageW(&msg);
            }
        }
    }
}

fn main() {
    if let Err(err) = unsafe { run() } {
        report(&err.to_string());
    }
}
