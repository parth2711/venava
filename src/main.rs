#![windows_subsystem = "windows"]
mod app;
mod catalog;
mod draw;
mod library;
mod player;
mod ui;
mod win;
use app::App;

fn main() {
    unsafe {
        if let Err(e) = win::run() {
            windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                std::ptr::null_mut(),
                draw::wide(&format!("Flay could not start. {e}")).as_ptr(),
                windows_sys::core::w!("Flay"),
                16,
            );
        }
    }
}
