#![allow(unsafe_op_in_unsafe_fn)]
use crate::{
    App,
    draw::*,
    library::Library,
    player::*,
    ui::{self, Action, *},
};
use std::{
    cell::RefCell,
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows::Win32::{
    System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
    UI::Shell::{
        FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
    },
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::{
            Dwm::*,
            Gdi::*,
            GdiPlus::{GdiplusShutdown, GdiplusStartup, GdiplusStartupInput},
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};
thread_local! {static APP:RefCell<Option<App>>=const{RefCell::new(None)};}
pub const READY: u32 = WM_APP + 10;
pub const PICK: u32 = WM_APP + 11;
const TRAY: u32 = WM_APP + 12;
const MOVE: u32 = WM_APP + 13;
const LAYOUT: u32 = WM_APP + 14;
const MENU: u32 = WM_APP + 15;

unsafe fn pick(hwnd: HWND) -> windows::core::Result<PathBuf> {
    let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
    dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
    dialog.Show(Some(windows::Win32::Foundation::HWND(hwnd)))?;
    let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
    let s = path.to_string();
    CoTaskMemFree(Some(path.0.cast()));
    Ok(PathBuf::from(s?))
}
fn with_app(f: impl FnOnce(&mut App)) {
    APP.with_borrow_mut(|state| {
        if let Some(a) = state {
            f(a);
            a.update()
        }
    });
}
unsafe fn tray_icon(hwnd: HWND, add: bool) -> bool {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as _,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_TIP | NIF_ICON,
        uCallbackMessage: TRAY,
        hIcon: GetClassLongPtrW(hwnd, GCLP_HICON) as _,
        ..Default::default()
    };
    let tip = wide("Venava  •  Right-click for playback controls");
    data.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &data) != 0
}
unsafe fn menu(hwnd: HWND) {
    let popup = CreatePopupMenu();
    for (i, text) in [
        "Show Venava",
        "Play / Pause",
        "Previous",
        "Next",
        "Toggle dock",
        "Quit",
    ]
    .iter()
    .enumerate()
    {
        AppendMenuW(popup, MF_STRING, i + 1, wide(text).as_ptr());
    }
    let mut p = POINT::default();
    GetCursorPos(&mut p);
    SetForegroundWindow(hwnd);
    let choice = TrackPopupMenu(
        popup,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        p.x,
        p.y,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(popup);
    if choice == 6 {
        PostMessageW(hwnd, WM_CLOSE, 0, 0);
        return;
    }
    with_app(|a| match choice {
        1 => a.restore(),
        2 => a.act(Action::Toggle),
        3 => a.act(Action::Prev),
        4 => a.act(Action::Next),
        5 => {
            a.restore();
            a.switch_dock()
        }
        _ => (),
    })
}
impl App {
    pub fn hide(&mut self) {
        unsafe {
            if !self.tray && tray_icon(self.hwnd, true) {
                self.tray = true;
                self.res.discard_photos();
                ShowWindow(self.hwnd, SW_HIDE);
            } else if !self.tray {
                self.toast("The tray is unavailable.")
            }
        }
    }
    fn restore(&mut self) {
        unsafe {
            tray_icon(self.hwnd, false);
            self.tray = false;
            ShowWindow(self.hwnd, SW_SHOW);
            SetForegroundWindow(self.hwnd);
        }
    }
    pub fn switch_dock(&mut self) {
        unsafe {
            let hwnd = self.hwnd;
            if !self.dock {
                self.maximized = IsZoomed(hwnd) != 0;
                if self.maximized {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                GetWindowRect(hwnd, &mut self.old);
                self.dock = true;
                ShowWindow(self.edit, SW_HIDE);
                SetWindowLongW(
                    hwnd,
                    GWL_STYLE,
                    (WS_POPUP | WS_VISIBLE | WS_CLIPCHILDREN) as _,
                );
                let mut mi = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as _,
                    ..Default::default()
                };
                GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    mi.rcWork.right - px(506, self.dpi),
                    mi.rcWork.bottom - px(104, self.dpi),
                    px(490, self.dpi),
                    px(86, self.dpi),
                    SWP_FRAMECHANGED,
                );
            } else {
                self.dock = false;
                let r = self.old;
                SetWindowLongW(
                    hwnd,
                    GWL_STYLE,
                    (WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN) as _,
                );
                SetWindowPos(
                    hwnd,
                    HWND_NOTOPMOST,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_FRAMECHANGED,
                );
                if self.maximized {
                    ShowWindow(hwnd, SW_MAXIMIZE);
                }
                if !self.query.is_empty() {
                    ShowWindow(self.edit, SW_SHOW);
                }
            }
            self.layout();
        }
    }
    unsafe fn layout(&mut self) {
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r);
        let dpi = GetDpiForWindow(self.hwnd).max(96) as i32;
        if self.dpi != dpi || self.w != logical(r.right, dpi) {
            self.res.discard_photos()
        }
        self.dpi = dpi;
        self.w = logical(r.right, self.dpi);
        self.h = logical(r.bottom, self.dpi);
        let [x, y, w, _] = search_box(self.w);
        if !self.dock {
            let p = |n| px(n, self.dpi);
            MoveWindow(self.edit, p(x + 43), p(y + 9), p(w - 82), p(19), 1);
            SendMessageW(
                self.edit,
                WM_SETFONT,
                self.res.font(p(13), 400, false) as _,
                1,
            );
        }
        self.hover = Action::None;
    }
    unsafe fn paint(&mut self) {
        let mut ps = PAINTSTRUCT::default();
        let screen = BeginPaint(self.hwnd, &mut ps);
        if self.w < 1 || self.h < 1 {
            EndPaint(self.hwnd, &ps);
            return;
        }
        let r = ps.rcPaint;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w > 0 && h > 0 {
            let dc = CreateCompatibleDC(screen);
            let bmp = surface(screen, w, h);
            let prev = SelectObject(dc, bmp);
            SetViewportOrgEx(dc, -r.left, -r.top, null_mut());
            let bar = !self.dock && r.top >= px(self.h - FOOT, self.dpi);
            let c = Canvas {
                dc,
                dpi: self.dpi,
                res: &self.res,
            };
            let hits = ui::draw(self, &c, bar);
            if !bar {
                self.hits = hits
                    .into_iter()
                    .filter(|(b, a)| {
                        let content = matches!(
                            a,
                            Action::Row(_)
                                | Action::Like(_)
                                | Action::Hero
                                | Action::Mix(_)
                                | Action::PlaylistCard(_)
                                | Action::Refresh
                                | Action::PlayAll
                        );
                        !content || b[1] + b[3] > HEAD
                    })
                    .collect();
            }
            BitBlt(screen, r.left, r.top, w, h, dc, r.left, r.top, SRCCOPY);
            SelectObject(dc, prev);
            DeleteObject(bmp);
            DeleteDC(dc);
            if self.scroll > self.max_scroll.get() {
                self.scroll = self.max_scroll.get();
                self.update()
            }
        }
        EndPaint(self.hwnd, &ps);
    }
    // Bound repaints to the affected control. A partial paint still rebuilds
    // the hit list, but skips all offscreen GDI and image work.
    unsafe fn redraw_action(&self, action: Action) {
        if action == Action::None {
            return;
        }
        for (b, a) in &self.hits {
            if *a == action {
                let [x, y, w, h] = *b;
                let p = |v| px(v, self.dpi);
                let r = RECT {
                    left: p(x - 4),
                    top: p(y - 4),
                    right: p(x + w + 4),
                    bottom: p(y + h + 4),
                };
                InvalidateRect(self.hwnd, &r, 0);
            }
        }
    }
    unsafe fn bar(&self) {
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r);
        if !self.dock {
            r.top = px(self.h - FOOT, self.dpi);
        }
        InvalidateRect(self.hwnd, &r, 0);
    }
    unsafe fn keyboard(&mut self, key: u16, ctrl: bool) {
        use Action::*;
        match key {
            VK_ESCAPE if self.dock => self.switch_dock(),
            VK_ESCAPE => {
                self.clear_search();
                self.rebuild();
                self.scroll = 0
            }
            VK_RETURN if self.editing || self.editing_id => self.search(),
            0x46 if ctrl && !self.dock => self.act(Search),
            0x44 if ctrl => self.switch_dock(),
            0x4f if ctrl => self.act(Folder),
            VK_SPACE => self.act(Toggle),
            VK_LEFT | VK_RIGHT if ctrl => self.step(key == VK_LEFT, false),
            VK_LEFT | VK_RIGHT => self
                .player
                .seek(self.player.timeline().0 + if key == VK_LEFT { -5. } else { 5. }),
            VK_UP | VK_DOWN => self
                .player
                .volume(self.player.volume + if key == VK_UP { 0.05 } else { -0.05 }),
            0x4d => self.player.mute(),
            0x4c => self.act(Heart),
            VK_HOME => self.scroll = 0,
            VK_END => self.scroll = self.max_scroll.get(),
            _ => (),
        }
    }
    unsafe fn message(&mut self, msg: u32, wp: usize, lp: isize) -> Option<isize> {
        let hwnd = self.hwnd;
        let point = (
            logical(lp as i16 as i32, self.dpi),
            logical((lp >> 16) as i16 as i32, self.dpi),
        );
        use Action as A;
        match msg {
            WM_ERASEBKGND => return Some(1),
            WM_PAINT => {
                self.paint();
                return Some(0);
            }
            WM_SIZE if wp == SIZE_MINIMIZED as usize => self.hide(),
            WM_SIZE | LAYOUT => self.layout(),
            WM_DPICHANGED => {
                let r = *(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                self.layout();
            }
            WM_GETMINMAXINFO if !self.dock => {
                (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT {
                    x: px(830, self.dpi),
                    y: px(610, self.dpi),
                };
                return Some(0);
            }
            WM_SYSCOMMAND if wp as u32 & 0xfff0 == SC_MINIMIZE => self.hide(),
            WM_CTLCOLOREDIT => {
                SetBkColor(wp as _, rgb(FIELD));
                SetTextColor(wp as _, rgb(TEXT));
                return Some(self.brush as _);
            }
            WM_COMMAND if lp as HWND == self.edit => {
                let event = (wp >> 16) as u32;
                if event == EN_CHANGE {
                    let mut s = [0u16; 256];
                    let n = GetWindowTextW(self.edit, s.as_mut_ptr(), 256);
                    let text = String::from_utf16_lossy(&s[..n as usize]);
                    if self.editing_id {
                        self.client_id_input = text;
                    } else {
                        self.query = text;
                        if !matches!(self.page, 0 | 5) {
                            self.filter = self.query.trim().to_lowercase();
                            self.scroll = 0;
                            self.rebuild()
                        }
                    }
                } else if event == EN_KILLFOCUS {
                    self.editing = false;
                    self.editing_id = false;
                    ShowWindow(self.edit, SW_HIDE);
                } else if event == EN_SETFOCUS {
                    if !self.editing_id {
                        self.editing = true
                    }
                }
            }
            WM_MOUSEWHEEL if !self.dock => {
                self.scroll =
                    (self.scroll - (wp as i32 >> 16) * ROW / 120).clamp(0, self.max_scroll.get());
                self.hover = A::None;
                self.mood=[0.;6];
                KillTimer(hwnd,3);
            }
            WM_MOUSEMOVE => {
                let hit = self.hit(point);
                if self.drag != A::None {
                    self.slide(point.0);
                    self.bar();
                    return Some(0);
                }
                if hit == self.hover {
                    return Some(0);
                }
                                if self.dock&&self.hover!=hit{self.bar();}
                let old=self.hover;
                self.hover=hit;
                if matches!(old,A::Mix(_))||matches!(hit,A::Mix(_)){
                    self.animate_at=std::time::Instant::now();
                    SetTimer(hwnd,3,10,None);
                     }
                if old==A::None||matches!(old,A::Mix(_)){
                    let mut track=TRACKMOUSEEVENT{cbSize:size_of::<TRACKMOUSEEVENT>() as _,hwndTrack:hwnd,dwFlags:TME_LEAVE,dwHoverTime:0};
                    TrackMouseEvent(&mut track);
                }
                self.redraw_action(old);
                self.redraw_action(hit);
                return Some(0)
            }
            WM_SETCURSOR if lp as u16 == HTCLIENT as u16 && self.hover != A::None => {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                return Some(1);
            }
            WM_LBUTTONDOWN => {
                let action = self.hit(point);
                if action != A::Search && action != A::ClientIdBox {
                    self.editing = false;
                    self.editing_id = false;
                    SetFocus(hwnd);
                    ShowWindow(self.edit, SW_HIDE);
                }
                if matches!(action, A::Volume | A::Seek) {
                    SetCapture(hwnd);
                    self.drag = action;
                    self.slide(point.0);
                } else if self.dock && action == A::None {
                    PostMessageW(hwnd, MOVE, 0, 0);
                } else {
                    self.act(action)
                }
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED if self.drag != A::None => {
                self.drag = A::None;
                ReleaseCapture();
            }
            WM_RBUTTONUP if self.dock => self.hide(),
            0x02a3 /* WM_MOUSELEAVE */ =>{
                self.hover=A::None;
                if self.mood.iter().any(|&v|v>0.){SetTimer(hwnd,3,10,None);}
            }
            WM_TIMER if wp == 5 => {
                self.poll_spotify();
                return Some(0);
            }
            WM_TIMER if wp==3=>{
                let step=self.animate_at.elapsed().as_secs_f32()/0.14;
                self.animate_at=std::time::Instant::now();
                let mut moving=false;
                for i in 0..self.mood.len(){
                    let end: f32=if self.page==0&&!self.dock&&!self.tray&&self.hover==A::Mix(i){1.}else{0.};
                    let diff=end-self.mood[i];
                    if diff.abs()>0.001{
                        self.mood[i]+=diff.clamp(-step,step);
                        self.redraw_action(A::Mix(i));
                        moving|=(self.mood[i]-end).abs()>0.001;
                    }
                }
                if !moving{KillTimer(hwnd,3);}
                return Some(0);
            }
            WM_TIMER if wp == 1 => {
                self.bar();
                return Some(0);
            }
            WM_TIMER if wp == 2 => {
                KillTimer(hwnd, 2);
                self.notice.clear()
            }
            READY => self.receive(),
            ENDED => {
                self.step(false, true);
                let _ = self.player.publish();
            }
            FAILED => {
                if !self.player.retry(){self.failure();}
                let _ = self.player.publish();
            }
            CHANGED => {
                self.player.refresh();
                let _ = self.player.publish();
            }
            TRANSPORT => {
                use windows::Media::SystemMediaTransportControlsButton as B;
                match B(wp as i32) {
                    B::Play if !self.player.playing => self.act(A::Toggle),
                    B::Pause | B::Stop if self.player.playing => self.act(A::Toggle),
                    B::Next => self.act(A::Next),
                    B::Previous => self.act(A::Prev),
                    _ => (),
                }
            }
            TRAY if lp as u32 == WM_LBUTTONUP => self.restore(),
            TRAY if lp as u32 == WM_RBUTTONUP => {
                PostMessageW(hwnd, MENU, 0, 0);
            }
            WM_DESTROY => {
                if self.tray {
                    tray_icon(hwnd, false);
                }
                self.save();
                PostQuitMessage(0);
                return Some(0);
            }
            _ => return None,
        }
        self.update();
        Some(0)
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    // Native controls can synchronously re-enter the window procedure.
    let result = APP.with(|cell| cell.try_borrow_mut().ok()?.as_mut()?.message(msg, wp, lp));
    result.unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp))
}
pub unsafe fn run() -> windows::core::Result<()> {
    use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize};
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    RoInitialize(RO_INIT_SINGLETHREADED)?;
    let mut token = 0;
    GdiplusStartup(
        &mut token,
        &GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        },
        null_mut(),
    );
    let instance = GetModuleHandleW(null());
    let png = include_bytes!("../assets/notes.png");
    let icon = CreateIconFromResourceEx(png.as_ptr(), png.len() as _, 1, 0x30000, 48, 48, 0);
    let class = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: w!("VenavaWindow"),
        hIcon: icon,
        ..Default::default()
    };
    RegisterClassW(&class);
    let dpi = GetDpiForSystem() as i32;
    let mut area = RECT::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0);
    let width = px(1180, dpi).min(area.right - area.left);
    let height = px(830, dpi).min(area.bottom - area.top);
    let hwnd = CreateWindowExW(
        0,
        class.lpszClassName,
        w!("Venava"),
        WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
        (area.left + area.right - width) / 2,
        (area.top + area.bottom - height) / 2,
        width,
        height,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if hwnd.is_null() {
        return Err(windows::core::Error::from_thread());
    }
    DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE as _,
        (&1i32 as *const i32).cast(),
        4,
    );
    let edit = CreateWindowExW(
        0,
        w!("EDIT"),
        w!(""),
        WS_CHILD | ES_AUTOHSCROLL as u32,
        0,
        0,
        100,
        24,
        hwnd,
        null_mut(),
        instance,
        null(),
    );
    SendMessageW(edit, windows_sys::Win32::UI::Controls::EM_LIMITTEXT, 255, 0);
    let lib = Library::load().map_err(|_| {
        windows::core::Error::new(
            windows::core::HRESULT(-1),
            "Could not open %LOCALAPPDATA%\\Venava\\library.json. The file was left intact.",
        )
    })?;
    let mut app = App::new(hwnd, edit, lib)?;
    app.layout();
    if app.spotify.is_connected() {
        app.sync_spotify();
    }
    APP.with_borrow_mut(|s| *s = Some(app));
    ShowWindow(hwnd, SW_SHOW);
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.hwnd == hwnd {
            match msg.message {
                PICK => {
                    if let Ok(path) = pick(hwnd) {
                        with_app(|a| a.scan(path))
                    }
                    continue;
                }
                MOVE => {
                    ReleaseCapture();
                    SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as _, 0);
                    continue;
                }
                MENU => {
                    menu(hwnd);
                    continue;
                }
                _ => (),
            }
        }
        if msg.message == WM_KEYDOWN {
            let key = msg.wParam as u16;
            let ctrl = GetKeyState(VK_CONTROL as _) < 0;
            if msg.hwnd == hwnd || matches!(key, VK_ESCAPE | VK_RETURN) {
                with_app(|a| a.keyboard(key, ctrl));
                continue;
            }
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    APP.with_borrow_mut(|s| *s = None);
    GdiplusShutdown(token);
    RoUninitialize();
    Ok(())
}
