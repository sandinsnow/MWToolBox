//! Custom window controls for the borderless main window.
//!
//! All operations target the exact HWND of this GPUI window rather than
//! `GetForegroundWindow`, which could resolve to an unrelated window.

use std::ffi::c_void;

use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle, Win32WindowHandle};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, HTCAPTION, IsZoomed, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SendMessageW,
    ShowWindowAsync, WM_NCLBUTTONDOWN,
};

fn hwnd(window: &Window) -> Option<HWND> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(Win32WindowHandle { hwnd, .. }) => {
            Some(HWND(hwnd.get() as *mut c_void))
        }
        _ => None,
    }
}

pub fn cursor_pos() -> Option<(i32, i32)> {
    let mut cursor = POINT::default();
    unsafe { GetCursorPos(&mut cursor).ok()? };
    Some((cursor.x, cursor.y))
}

/// Start the native Windows caption drag loop so the borderless window can be
/// moved by pressing any part of the title bar.
pub fn begin_move(window: &Window) {
    let Some(handle) = hwnd(window) else { return };
    let Some((x, y)) = cursor_pos() else { return };
    unsafe {
        let _ = ReleaseCapture();
        let lparam = ((y as isize) << 16) | ((x as u16) as isize);
        let _ = SendMessageW(
            handle,
            WM_NCLBUTTONDOWN,
            Some(WPARAM(HTCAPTION as usize)),
            Some(LPARAM(lparam)),
        );
    }
}

pub fn minimize(window: &Window) {
    let Some(handle) = hwnd(window) else { return };
    unsafe {
        let _ = ShowWindowAsync(handle, SW_MINIMIZE);
    }
}

/// Use `ShowWindowAsync`: calling `ShowWindow` re-entrantly inside GPUI's
/// mouse handler breaks its swap-chain resize on maximize.
pub fn toggle_maximize(window: &Window) {
    let Some(handle) = hwnd(window) else { return };
    unsafe {
        let _ = ShowWindowAsync(
            handle,
            if IsZoomed(handle).into() {
                SW_RESTORE
            } else {
                SW_MAXIMIZE
            },
        );
    }
}
