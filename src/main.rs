#![windows_subsystem = "windows"]
mod app;
mod catalog;
mod draw;
mod library;
mod player;
mod spotify;
mod streams;
mod typeface;
mod ui;
mod win;
use app::App;

fn main() {
    unsafe {
        if let Err(e) = win::run() {
            windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                std::ptr::null_mut(),
                draw::wide(&format!("Venava could not start. {e}")).as_ptr(),
                windows_sys::core::w!("Venava"),
                16,
            );
        }
    }
}
