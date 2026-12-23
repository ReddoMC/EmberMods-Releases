//! Keyboard focus belongs to WebView2's child HWND during normal use. Tao's
//! is_focused() requires keyboard focus on the outer HWND, so it cannot tell
//! whether this app is in the foreground once the user clicks its content.
use tao::{platform::windows::WindowExtWindows, window::Window};
#[link(name = "user32")]
unsafe extern "system" {
    fn GetForegroundWindow() -> isize;
    fn IsZoomed(window: isize) -> i32;
    fn IsIconic(window: isize) -> i32;
}
pub fn state(window: &Window) -> (bool, bool, bool) {
    let hwnd = window.hwnd();
    // These functions only query the live outer window owned by this process.
    unsafe { (IsZoomed(hwnd) != 0, GetForegroundWindow() == hwnd, IsIconic(hwnd) != 0) }
}
