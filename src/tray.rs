use eframe::egui::{self, ViewportCommand};
use muda::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const ICON_PNG_BYTES: &[u8] = include_bytes!("../assets/icon.png");
const ID_OPEN: &str = "tracer_open";
const ID_MINI_HUD: &str = "tracer_mini_hud";
const ID_QUIT: &str = "tracer_quit";
const TRAY_GUID: u128 = 0x7A4C_E201_9B1D_4E3F_91A0_55D2_2026_0001;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    ShowMain,
    ToggleMiniHud,
    Quit,
}

#[derive(Default)]
pub struct TrayShared {
    hwnd: AtomicIsize,
    egui_ctx: Mutex<Option<egui::Context>>,
    callback: Mutex<Option<Arc<dyn Fn(TrayCommand) + Send + Sync>>>,
}

impl TrayShared {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_hwnd(&self, hwnd: isize) {
        self.hwnd.store(hwnd, Ordering::SeqCst);
    }

    pub fn hwnd(&self) -> isize {
        self.hwnd.load(Ordering::SeqCst)
    }

    pub fn set_egui_ctx(&self, ctx: egui::Context) {
        if let Ok(mut guard) = self.egui_ctx.lock() {
            *guard = Some(ctx);
        }
    }

    pub fn register_eframe(&self, source: &impl HasWindowHandle, ctx: &egui::Context) {
        self.set_egui_ctx(ctx.clone());
        if let Ok(handle) = source.window_handle() {
            if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                self.set_hwnd(win32.hwnd.get());
            }
        }
    }

    pub fn set_callback(&self, cb: Arc<dyn Fn(TrayCommand) + Send + Sync>) {
        if let Ok(mut guard) = self.callback.lock() {
            *guard = Some(cb);
        }
    }

    pub fn hide_to_tray(&self) {
        if let Ok(guard) = self.egui_ctx.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                ctx.request_repaint();
            }
        }
        #[cfg(target_os = "windows")]
        {
            let hwnd = self.hwnd();
            if hwnd != 0 {
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(
                        hwnd as _,
                        windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE,
                    );
                }
            }
        }
    }

    pub fn restore_main_window(&self) {
        #[cfg(target_os = "windows")]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
            };
            let hwnd = self.hwnd();
            if hwnd != 0 {
                unsafe {
                    if IsIconic(hwnd as _) != 0 {
                        ShowWindow(hwnd as _, SW_RESTORE);
                    } else {
                        ShowWindow(hwnd as _, SW_SHOW);
                    }
                    SetForegroundWindow(hwnd as _);
                }
            }
        }

        if let Ok(guard) = self.egui_ctx.lock() {
            if let Some(ctx) = guard.as_ref() {
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
                ctx.request_repaint();
            }
        }
    }

    fn dispatch(&self, cmd: TrayCommand) {
        match cmd {
            TrayCommand::ShowMain | TrayCommand::ToggleMiniHud => {
                self.restore_main_window();
            }
            TrayCommand::Quit => {
                if let Ok(guard) = self.egui_ctx.lock() {
                    if let Some(ctx) = guard.as_ref() {
                        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                        ctx.request_repaint();
                    }
                }
            }
        }

        if let Ok(guard) = self.callback.lock() {
            if let Some(cb) = guard.as_ref() {
                cb(cmd);
            }
        }
    }
}

/// Manages the Windows system tray icon (`tray-icon` + `muda`) and its background listener thread.
/// Keep this struct alive on the GUI thread for the lifetime of the application.
pub struct TrayController {
    _tray_icon: TrayIcon,
    rx: mpsc::Receiver<TrayCommand>,
    shared: Arc<TrayShared>,
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl TrayController {
    /// Initializes the tray icon, menu (`TRACER'ı Aç`, `Mini HUD Modu`, `Çıkış`),
    /// and dedicated background event listener thread.
    pub fn new(on_command: Option<Arc<dyn Fn(TrayCommand) + Send + Sync>>) -> Result<Self, String> {
        let icon = load_tray_icon()?;

        let open_item = MenuItem::with_id(ID_OPEN, "TRACER'ı Aç", true, None);
        let mini_item = MenuItem::with_id(ID_MINI_HUD, "Mini HUD Modu", true, None);
        let separator = PredefinedMenuItem::separator();
        let quit_item = MenuItem::with_id(ID_QUIT, "Çıkış", true, None);

        let menu = Menu::with_items(&[&open_item, &mini_item, &separator, &quit_item])
            .map_err(|e| format!("Sistem tepsisi menüsü oluşturulamadı: {e}"))?;

        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("TRACER v2.0 — CS2 Analiz & Canlı Koç")
            .with_icon(icon)
            .with_menu_on_left_click(false)
            .with_menu_on_right_click(true)
            .with_guid(TRAY_GUID)
            .build()
            .map_err(|e| format!("Sistem tepsisi ikonu oluşturulamadı: {e}"))?;

        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(TrayShared::new());
        if let Some(cb) = on_command {
            shared.set_callback(cb);
        }

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_ref = Arc::clone(&stop_flag);
        let shared_ref = Arc::clone(&shared);

        let worker = thread::Builder::new()
            .name("tracer-tray-events".to_string())
            .spawn(move || {
                let id_open = MenuId::new(ID_OPEN);
                let id_mini = MenuId::new(ID_MINI_HUD);
                let id_quit = MenuId::new(ID_QUIT);
                let menu_rx = MenuEvent::receiver();
                let tray_rx = TrayIconEvent::receiver();

                while !stop_ref.load(Ordering::Relaxed) {
                    let mut handled = false;

                    while let Ok(ev) = menu_rx.try_recv() {
                        handled = true;
                        let cmd = if ev.id == id_open {
                            Some(TrayCommand::ShowMain)
                        } else if ev.id == id_mini {
                            Some(TrayCommand::ToggleMiniHud)
                        } else if ev.id == id_quit {
                            Some(TrayCommand::Quit)
                        } else {
                            None
                        };
                        if let Some(cmd) = cmd {
                            let _ = tx.send(cmd);
                            shared_ref.dispatch(cmd);
                        }
                    }

                    while let Ok(ev) = tray_rx.try_recv() {
                        handled = true;
                        let should_show = matches!(
                            ev,
                            TrayIconEvent::DoubleClick {
                                button: MouseButton::Left,
                                ..
                            } | TrayIconEvent::Click {
                                button: MouseButton::Left,
                                button_state: MouseButtonState::Up,
                                ..
                            }
                        );
                        if should_show {
                            let _ = tx.send(TrayCommand::ShowMain);
                            shared_ref.dispatch(TrayCommand::ShowMain);
                        }
                    }

                    if !handled {
                        thread::sleep(Duration::from_millis(35));
                    }
                }
            })
            .map_err(|e| format!("Tepsi dinleyici iş parçacığı başlatılamadı: {e}"))?;

        Ok(Self {
            _tray_icon: tray_icon,
            rx,
            shared,
            stop_flag,
            worker: Some(worker),
        })
    }

    pub fn shared(&self) -> Arc<TrayShared> {
        Arc::clone(&self.shared)
    }

    pub fn register_eframe(&self, source: &impl HasWindowHandle, ctx: &egui::Context) {
        self.shared.register_eframe(source, ctx);
    }

    pub fn set_tooltip(&self, text: &str) {
        let _ = self._tray_icon.set_tooltip(Some(text));
    }

    pub fn try_recv(&self) -> Option<TrayCommand> {
        self.rx.try_recv().ok()
    }

    pub fn drain_commands(&self) -> Vec<TrayCommand> {
        let mut cmds = Vec::new();
        while let Ok(cmd) = self.rx.try_recv() {
            cmds.push(cmd);
        }
        cmds
    }
}

impl Drop for TrayController {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn load_tray_icon() -> Result<Icon, String> {
    if let Ok(dyn_img) = image::load_from_memory(ICON_PNG_BYTES) {
        let rgba = dyn_img.to_rgba8();
        let (w, h) = rgba.dimensions();
        if let Ok(icon) = Icon::from_rgba(rgba.into_raw(), w, h) {
            return Ok(icon);
        }
    }

    // Crisp fallback 32x32 obsidian + tactical gold badge if embedded PNG fails
    let (w, h) = (32u32, 32u32);
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let border = x < 2 || y < 2 || x >= w - 2 || y >= h - 2;
            let bar = (8..24).contains(&x) && (8..12).contains(&y)
                || (14..18).contains(&x) && (8..24).contains(&y);
            let (r, g, b) = if border || bar {
                (234, 179, 8)
            } else {
                (11, 13, 17)
            };
            pixels[idx] = r;
            pixels[idx + 1] = g;
            pixels[idx + 2] = b;
            pixels[idx + 3] = 255;
        }
    }
    Icon::from_rgba(pixels, w, h)
        .map_err(|e| format!("Varsayılan tepsi ikonu oluşturulamadı: {e}"))
}

/// Returns current process WorkingSet memory footprint in MiB (`WorkingSetSize`).
#[cfg(target_os = "windows")]
pub fn current_process_ram_mb() -> f32 {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    let mut counters: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    if ok != 0 {
        counters.WorkingSetSize as f32 / (1024.0 * 1024.0)
    } else {
        0.0
    }
}

/// Hints Windows to trim unused pages from this process's working set after heavy
/// demo parsing or when minimized to the system tray alongside CS2.
#[cfg(target_os = "windows")]
pub fn trim_working_set() {
    use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let _ = K32EmptyWorkingSet(GetCurrentProcess());
    }
}

#[cfg(not(target_os = "windows"))]
pub fn trim_working_set() {}

#[cfg(not(target_os = "windows"))]
pub fn current_process_ram_mb() -> f32 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(statm) = std::fs::read_to_string("/proc/self/statm") {
            if let Some(rss_pages) = statm
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<u64>().ok())
            {
                return (rss_pages * 4096) as f32 / (1024.0 * 1024.0);
            }
        }
    }
    0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_tray_icon_decodes_cleanly() {
        let icon = load_tray_icon();
        assert!(icon.is_ok());
    }

    #[test]
    fn reports_nonzero_process_ram_mb() {
        let mb = current_process_ram_mb();
        #[cfg(target_os = "windows")]
        assert!(mb > 0.5 && mb < 4096.0, "Unexpected RAM reading: {mb} MB");
        #[cfg(not(target_os = "windows"))]
        assert!(mb >= 0.0);
    }
}
