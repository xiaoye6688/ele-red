//! Win32 透明窗口的创建与分层位图绘制。
use crate::position::{self, Point};
use std::{
    io,
    ptr::{null, null_mut},
};
use windows_sys::core::w;
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

pub(crate) unsafe fn create(class_name: *const u16, proc: WNDPROC) -> io::Result<HWND> {
    let instance = GetModuleHandleW(null());
    let class = WNDCLASSW {
        lpfnWndProc: proc,
        hInstance: instance,
        lpszClassName: class_name,
        ..Default::default()
    };
    if RegisterClassW(&class) == 0 {
        return Err(io::Error::last_os_error());
    }
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        class_name,
        w!("红点准星"),
        WS_POPUP,
        0,
        0,
        position::SIZE,
        position::SIZE,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if hwnd.is_null() {
        return Err(io::Error::last_os_error());
    }
    Ok(hwnd)
}

pub(crate) unsafe fn screen() -> Point {
    [GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)]
}

pub(crate) unsafe fn place(hwnd: HWND, offset: Point) -> io::Result<()> {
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
