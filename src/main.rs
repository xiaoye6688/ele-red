#![windows_subsystem = "windows"]

mod hotkeys;
mod position;
use hotkeys::{CENTER, DOWN, FINE, LEFT, RIGHT, SAVE, TOGGLE, UP};
use position::{Point, SIZE};
use std::{
    cell::Cell,
    io,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
};

const CLASS: *const u16 = w!("EleRed.Native.2");
const TRAY: u32 = WM_APP + 1;
const EXIT: usize = 8;
const HALF_STEP: usize = 9;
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

unsafe fn screen() -> Point {
    [GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)]
}

unsafe fn place(hwnd: HWND, offset: Point) -> io::Result<()> {
    let dot = position::locate(screen(), offset);
    let [x, y] = dot.origin;
    let [cx, cy] = dot.size;
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = cx;
    info.bmiHeader.biHeight = -cy;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bitmap.is_null() {
        return Err(io::Error::last_os_error());
    }
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        let err = io::Error::last_os_error();
        DeleteObject(bitmap);
        return Err(err);
    }
    // 32 位自顶向下的 DIB，每行正好 cx 个像素，红色分量按透明度预乘。
    let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (cx * cy) as usize);
    for row in 0..cy {
        for col in 0..cx {
            let a = dot.alpha(col, row);
            pixels[(row * cx + col) as usize] = (a << 24) | (a << 16);
        }
    }
    let old = SelectObject(dc, bitmap);
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let ok = !old.is_null()
        && UpdateLayeredWindow(
            hwnd,
            null_mut(),
            &POINT { x, y },
            &SIZE { cx, cy },
            dc,
            &POINT::default(),
            0,
            &blend,
            ULW_ALPHA,
        ) != 0;
    let result = if ok {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    };
    if !old.is_null() {
        SelectObject(dc, old);
    }
    DeleteDC(dc);
    DeleteObject(bitmap);
    result
}

unsafe fn flush(hwnd: HWND, manual: bool) {
    KillTimer(hwnd, SAVE_TIMER);
    if !manual && !DIRTY.get() {
        return;
    }
    match position::save(OFFSET.get()) {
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
    if let Err(err) = place(hwnd, offset) {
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
            calibrate(hwnd, position::shifted(screen(), OFFSET.get(), delta));
        }
        _ => {}
    }
}

unsafe fn tray(hwnd: HWND, command: u32) -> bool {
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

unsafe fn menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let visible = IsWindowVisible(hwnd) != 0;
    let [x, y] = OFFSET.get().map(|v| v as f64 / 2.0);
    let info = |msg: String| {
        let label: Vec<_> = msg.encode_utf16().chain([0]).collect();
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, label.as_ptr());
    };
    info(format!("相对主屏中心   X {x:+.1}   Y {y:+.1} px"));
    if SAVE_FAILED.get() {
        info("上次自动保存失败".into());
    }
    let missing = hotkeys::missing(visible);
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
        let check = if HALF_MODE.get() {
            MF_CHECKED
        } else {
            MF_UNCHECKED
        };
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
    action(hwnd, id as usize);
}

// 所有窗口和托盘操作都在创建窗口的线程上执行。
unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY if wp == TOGGLE || IsWindowVisible(hwnd) != 0 => action(hwnd, wp),
        WM_TIMER if wp == SAVE_TIMER => flush(hwnd, false),
        WM_TIMER if wp == hotkeys::RETRY_TIMER => hotkeys::sync(hwnd, IsWindowVisible(hwnd) != 0),
        WM_DISPLAYCHANGE => {
            if let Err(err) = place(hwnd, OFFSET.get()) {
                report(&format!("重新定位失败：{err}"));
            }
        }
        WM_QUERYENDSESSION => {
            flush(hwnd, false);
            return 1;
        }
        TRAY if lp as u32 == WM_RBUTTONUP => menu(hwnd),
        WM_DESTROY => {
            hotkeys::release(hwnd);
            flush(hwnd, false);
            tray(hwnd, NIM_DELETE);
            PostQuitMessage(0);
        }
        _ if msg >= 0xc000 && msg == RegisterWindowMessageW(w!("TaskbarCreated")) => {
            tray(hwnd, NIM_ADD);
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
    let instance = GetModuleHandleW(null());
    let class = WNDCLASSW {
        lpfnWndProc: Some(wnd_proc),
        hInstance: instance,
        lpszClassName: CLASS,
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 {
        return Err(io::Error::last_os_error());
    }
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        CLASS,
        w!("红点准星"),
        WS_POPUP,
        0,
        0,
        SIZE,
        SIZE,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if hwnd.is_null() {
        return Err(io::Error::last_os_error());
    }
    match position::load() {
        Ok(offset) => OFFSET.set(offset),
        Err(err) => report(&format!("无法读取上次位置，暂用默认位置：{err}")),
    }
    place(hwnd, OFFSET.get())?;
    if !tray(hwnd, NIM_ADD) {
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
