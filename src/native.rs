//! Win32 integration. The low-level hook passes every event through and never logs keys.
pub enum DesktopEvent {
    Open,
    Quit,
    Error(String),
}

#[cfg(windows)]
mod win {
    use super::DesktopEvent;
    use quickfind_core::DoubleCtrl;
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    const OPEN: u32 = WM_APP + 1;
    const TRAY: u32 = WM_APP + 2;
    const STOP: u32 = WM_APP + 3;
    fn desktop_class() -> Vec<u16> {
        "Fynix.Desktop.Events.v1"
            .encode_utf16()
            .chain(Some(0))
            .collect()
    }
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::os::windows::process::CommandExt;
    use std::{
        cell::RefCell, os::windows::ffi::OsStrExt, path::Path, ptr::null_mut, time::Instant,
    };
    use windows_sys::Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::KeyboardAndMouse::{VK_CONTROL, VK_LCONTROL, VK_RCONTROL},
            Shell::{
                ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
                SHELLEXECUTEINFOW,
            },
            WindowsAndMessaging::*,
        },
    };
    thread_local! {
        static STATE: RefCell<Option<(DoubleCtrl, Instant, async_channel::Sender<DesktopEvent>)>> = const { RefCell::new(None) };
    }
    fn send(event: DesktopEvent) {
        STATE.with(|state| {
            if let Some((_, _, tx)) = state.borrow().as_ref() {
                let _ = tx.try_send(event);
            }
        });
    }
    pub struct Desktop(std::sync::Arc<std::sync::atomic::AtomicBool>);
    impl Drop for Desktop {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::Release);
            unsafe {
                let hwnd = FindWindowW(desktop_class().as_ptr(), std::ptr::null());
                if !hwnd.is_null() {
                    SendMessageTimeoutW(hwnd, STOP, 0, 0, SMTO_ABORTIFHUNG, 500, null_mut());
                }
            }
        }
    }
    pub struct Instance(HANDLE);
    impl Drop for Instance {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    pub fn single_instance() -> Option<Instance> {
        use windows_sys::Win32::System::Threading::CreateMutexW;
        let name: Vec<u16> = "Local\\QuickFind.Desktop.v1"
            .encode_utf16()
            .chain(Some(0))
            .collect();
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if h.is_null() {
                return None;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(h);
                return None;
            }
            Some(Instance(h))
        }
    }
    pub fn wake() {
        for _ in 0..20 {
            unsafe {
                let hwnd = FindWindowW(desktop_class().as_ptr(), std::ptr::null());
                if !hwnd.is_null() {
                    let mut pid = 0;
                    GetWindowThreadProcessId(hwnd, &mut pid);
                    if pid != 0 {
                        AllowSetForegroundWindow(pid);
                    }
                    PostMessageW(hwnd, OPEN, 0, 0);
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    pub fn start() -> (Desktop, async_channel::Receiver<DesktopEvent>) {
        let (tx, rx) = async_channel::unbounded();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let thread_stop = stop.clone();
        std::thread::spawn(move || unsafe {
            STATE.with(|s| *s.borrow_mut() = Some((DoubleCtrl::default(), Instant::now(), tx)));
            let module = GetModuleHandleW(std::ptr::null());
            let class = desktop_class();
            let wc = WNDCLASSW {
                lpfnWndProc: Some(desktop_proc),
                hInstance: module,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                module,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                send(DesktopEvent::Error(
                    "Could not initialize system tray.".into(),
                ));
                return;
            }
            if thread_stop.load(std::sync::atomic::Ordering::Acquire) {
                DestroyWindow(hwnd);
                return;
            }
            add_tray(hwnd);
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), module, 0);
            if hook.is_null() {
                send(DesktopEvent::Error("Double Ctrl is unavailable.".into()));
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if !hook.is_null() {
                UnhookWindowsHookEx(hook);
            }
            DestroyWindow(hwnd);
        });
        (Desktop(stop), rx)
    }

    fn notify_data(hwnd: HWND) -> NOTIFYICONDATAW {
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = 1;
        data
    }

    unsafe fn add_tray(hwnd: HWND) {
        let mut data = notify_data(hwnd);
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = TRAY;
        data.hIcon = LoadIconW(GetModuleHandleW(std::ptr::null()), 1usize as *const u16);
        if data.hIcon.is_null() {
            data.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        for (slot, c) in data.szTip.iter_mut().zip("Fynix".encode_utf16()) {
            *slot = c;
        }
        if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
            send(DesktopEvent::Error(
                "Windows could not add the tray icon.".into(),
            ));
        }
    }

    unsafe extern "system" fn desktop_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        static TASKBAR_CREATED: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        match msg {
            OPEN => send(DesktopEvent::Open),
            STOP => {
                Shell_NotifyIconW(NIM_DELETE, &notify_data(hwnd));
                PostQuitMessage(0);
            }
            TRAY if l as u32 == WM_LBUTTONUP => send(DesktopEvent::Open),
            TRAY if l as u32 == WM_RBUTTONUP => {
                let menu = CreatePopupMenu();
                if menu.is_null() {
                    return 0;
                }
                let open: Vec<_> = "Open Fynix".encode_utf16().chain(Some(0)).collect();
                let quit: Vec<_> = "Quit Fynix".encode_utf16().chain(Some(0)).collect();
                AppendMenuW(menu, MF_STRING, 1, open.as_ptr());
                AppendMenuW(menu, MF_STRING, 2, quit.as_ptr());
                let mut point: POINT = std::mem::zeroed();
                GetCursorPos(&mut point);
                SetForegroundWindow(hwnd);
                let command = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    point.x,
                    point.y,
                    0,
                    hwnd,
                    std::ptr::null(),
                );
                PostMessageW(hwnd, WM_NULL, 0, 0);
                DestroyMenu(menu);
                match command {
                    1 => send(DesktopEvent::Open),
                    2 => send(DesktopEvent::Quit),
                    _ => {}
                }
            }
            _ => {
                let taskbar = *TASKBAR_CREATED.get_or_init(|| {
                    let name: Vec<_> = "TaskbarCreated".encode_utf16().chain(Some(0)).collect();
                    RegisterWindowMessageW(name.as_ptr())
                });
                if taskbar != 0 && msg == taskbar {
                    add_tray(hwnd);
                }
                return DefWindowProcW(hwnd, msg, w, l);
            }
        }
        0
    }
    unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && lparam != 0 {
            let event = &*(lparam as *const KBDLLHOOKSTRUCT);
            let msg = wparam as u32;
            if event.flags & LLKHF_INJECTED == 0 {
                STATE.with(|s| {
                    if let Ok(mut slot) = s.try_borrow_mut() {
                        if let Some((ctrl, start, tx)) = slot.as_mut() {
                            let vk = event.vkCode as u16;
                            let side = if vk == VK_LCONTROL || vk == VK_CONTROL {
                                1
                            } else if vk == VK_RCONTROL {
                                2
                            } else {
                                0
                            };
                            let now = start.elapsed();
                            if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                                if side == 0 {
                                    ctrl.other_down();
                                } else {
                                    ctrl.ctrl_down(side, now);
                                }
                            } else if (msg == WM_KEYUP || msg == WM_SYSKEYUP)
                                && side != 0
                                && ctrl.ctrl_up(side, now)
                            {
                                let _ = tx.try_send(DesktopEvent::Open);
                            }
                        }
                    }
                });
            }
        }
        CallNextHookEx(null_mut(), code, wparam, lparam)
    }
    pub fn hide(window: &mut gpui::Window) {
        if let Ok(handle) = HasWindowHandle::window_handle(window) {
            if let RawWindowHandle::Win32(h) = handle.as_raw() {
                unsafe {
                    ShowWindow(h.hwnd.get() as HWND, SW_HIDE);
                }
            }
        }
    }
    // Bottom of the monitor work area (excludes the taskbar) in GPUI logical pixels.
    pub fn work_area_bottom(window: &gpui::Window) -> Option<f32> {
        use windows_sys::Win32::Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        };
        let RawWindowHandle::Win32(h) = HasWindowHandle::window_handle(window).ok()?.as_raw()
        else {
            return None;
        };
        unsafe {
            let monitor = MonitorFromWindow(h.hwnd.get() as HWND, MONITOR_DEFAULTTONEAREST);
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            (GetMonitorInfoW(monitor, &mut info) != 0)
                .then(|| info.rcWork.bottom as f32 / window.scale_factor())
        }
    }
    pub fn restore(window: &gpui::Window) {
        if let Ok(handle) = HasWindowHandle::window_handle(window) {
            if let RawWindowHandle::Win32(h) = handle.as_raw() {
                let hwnd = h.hwnd.get() as HWND;
                unsafe {
                    ShowWindow(hwnd, SW_RESTORE);
                    SetForegroundWindow(hwnd);
                }
            }
        }
        window.activate_window();
    }
    pub fn reduced_motion() -> bool {
        let mut enabled: BOOL = 0;
        unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                &mut enabled as *mut _ as *mut _,
                0,
            ) == 0
                || enabled == 0
        }
    }

    fn start_external(mut command: std::process::Command, missing: &str) -> Result<(), String> {
        command.spawn().map(drop).map_err(|err| {
            if err.kind() == std::io::ErrorKind::NotFound {
                missing.to_owned()
            } else {
                format!("Could not start the application: {err}")
            }
        })
    }

    fn check_directory(path: &Path) -> Result<(), String> {
        if path.is_dir() {
            Ok(())
        } else {
            Err("The item's folder is no longer available.".into())
        }
    }

    fn system_program(relative: &str) -> Result<std::path::PathBuf, String> {
        let mut buffer = vec![0u16; 32768];
        let len = unsafe {
            windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
                buffer.as_mut_ptr(),
                buffer.len() as u32,
            )
        } as usize;
        if len == 0 || len >= buffer.len() {
            return Err("Cannot locate the Windows system directory.".into());
        }
        use std::os::windows::ffi::OsStringExt;
        Ok(std::path::PathBuf::from(std::ffi::OsString::from_wide(&buffer[..len])).join(relative))
    }

    const WINDOWS_POWERSHELL: &str = r"WindowsPowerShell\v1.0\powershell.exe";

    #[cfg(test)]
    mod system_program_tests {
        use super::{system_program, WINDOWS_POWERSHELL};

        #[test]
        fn powershell_system_path_has_no_control_characters() {
            let path = system_program(WINDOWS_POWERSHELL).unwrap();
            let path = path.to_string_lossy();
            assert!(path.ends_with(WINDOWS_POWERSHELL));
            assert!(!path.chars().any(char::is_control));
        }
    }

    fn console_command(program: &Path, directory: &Path) -> std::process::Command {
        use std::os::windows::process::CommandExt;
        let mut command = std::process::Command::new(program);
        command
            .current_dir(directory)
            .creation_flags(windows_sys::Win32::System::Threading::CREATE_NEW_CONSOLE);
        command
    }

    pub fn open_terminal(directory: &Path) -> Result<(), String> {
        check_directory(directory)?;
        let mut command = console_command(&system_program("cmd.exe")?, directory);
        command.arg("/d");
        start_external(command, "Windows Command Prompt was not found.")
    }

    pub fn open_editor(path: &Path, directory: &Path) -> Result<(), String> {
        check_directory(directory)?;
        if !path.exists() {
            return Err("The item is no longer available.".into());
        }
        let executable = std::env::var_os("FYNIX_EDITOR")
            .map(std::path::PathBuf::from)
            .ok_or("Set FYNIX_EDITOR to the full editor .exe path.")?;
        if !executable.is_absolute()
            || !executable.is_file()
            || !executable
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        {
            return Err(
                "Set FYNIX_EDITOR to an existing absolute .exe path, without arguments.".into(),
            );
        }
        let mut command = std::process::Command::new(executable);
        command.arg(path).current_dir(directory);
        start_external(
            command,
            "The editor executable was not found. Check FYNIX_EDITOR.",
        )
    }

    pub fn open_pi_agent(directory: &Path) -> Result<(), String> {
        check_directory(directory)?;
        let name = std::env::var("FYNIX_PI_AGENT").unwrap_or_else(|_| "pi".into());
        if !crate::actions::safe_agent_command(&name) {
            return Err(
                "FYNIX_PI_AGENT must be a command name without a path or arguments.".into(),
            );
        }
        let executable = std::env::var_os("PATH").into_iter()
            .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
            .filter(|path| path.is_absolute())
            .flat_map(|path| {
                if Path::new(&name).extension().is_some() {
                    vec![path.join(&name)]
                } else {
                    vec![path.join(format!("{name}.exe")), path.join(format!("{name}.cmd"))]
                }
            })
            .find(|path| path.is_file())
            .ok_or("Pi Agent was not found on PATH. Install Pi or set FYNIX_PI_AGENT to its command name.")?;
        let extension = executable
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("");
        if !extension.eq_ignore_ascii_case("exe") && !extension.eq_ignore_ascii_case("cmd") {
            return Err("Pi Agent must resolve to an .exe or .cmd file.".into());
        }
        if extension.eq_ignore_ascii_case("cmd") && !crate::actions::safe_batch_path(&executable) {
            return Err("The Pi .cmd path contains shell control characters. Install Pi in a plain path or use an .exe.".into());
        }
        let mut command = console_command(&system_program(WINDOWS_POWERSHELL)?, directory);
        command
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NoExit",
                "-Command",
                "& ($env:FYNIX_PI_EXECUTABLE)",
            ])
            .env("FYNIX_PI_EXECUTABLE", executable);
        start_external(
            command,
            "Windows PowerShell was not found. Repair Windows PowerShell to use Pi Agent.",
        )
    }

    pub fn reveal(path: &Path) -> Result<(), String> {
        if !path.exists() {
            return Err("Item is no longer available.".into());
        }
        // A filesystem path cannot contain double quotes on Windows; reject anyway.
        if path.to_string_lossy().contains('"') {
            return Err("Invalid file path.".into());
        }
        let mut arg = std::ffi::OsString::from("/select,\"");
        arg.push(path.as_os_str());
        arg.push("\"");
        std::process::Command::new("explorer.exe")
            .raw_arg(arg)
            .spawn()
            .map(|_| ())
            .map_err(|_| "Unable to open Explorer.".into())
    }
    // Shell extensions and .lnk resolution may require a COM STA. Only call from a
    // dedicated launch thread (or the standalone diagnostic command).
    struct ComSta;
    impl Drop for ComSta {
        fn drop(&mut self) {
            unsafe {
                windows_sys::Win32::System::Com::CoUninitialize();
            }
        }
    }
    fn shell(target: &std::ffi::OsStr, directory: Option<&Path>) -> Result<(), String> {
        use windows_sys::Win32::System::Com::{
            CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
        };
        let hr = unsafe {
            CoInitializeEx(
                std::ptr::null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            )
        };
        if hr < 0 {
            return Err(format!(
                "Windows COM initialization failed (0x{:08X}).",
                hr as u32
            ));
        }
        let _com = ComSta;
        let file: Vec<u16> = target.encode_wide().chain(Some(0)).collect();
        if file[..file.len() - 1].contains(&0) {
            return Err("Invalid target path.".into());
        }
        let dir = directory.map(|p| {
            p.as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect::<Vec<u16>>()
        });
        let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOCLOSEPROCESS;
        // Null verb selects the registered default action, including shortcuts and documents.
        info.lpFile = file.as_ptr();
        info.lpDirectory = dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
        info.nShow = SW_SHOWNORMAL;
        let ok = unsafe { ShellExecuteExW(&mut info) };
        if ok == 0 {
            let error = std::io::Error::last_os_error();
            let recovery=match error.raw_os_error(){
                Some(2|3)=>"The target no longer exists. Refresh the index.",
                Some(5)=>"Access denied. Check the item's permissions.",
                Some(1155)=>"No default application is associated with this file. Set one in Windows Settings.",
                Some(740)=>"This application requires elevation. Open it manually if appropriate.",
                _=>"Try opening the item from Explorer.",
            };
            return Err(format!("{} Windows error: {}", recovery, error));
        }
        if !info.hProcess.is_null() {
            unsafe {
                CloseHandle(info.hProcess);
            }
        }
        Ok(())
    }
    pub fn open_web(raw: &str) -> Result<(), String> {
        let url = reqwest::Url::parse(raw).map_err(|_| "Invalid URL.")?;
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("Only HTTP(S) links without embedded credentials are allowed.".into());
        }
        shell(std::ffi::OsStr::new(url.as_str()), None)
    }
    pub fn open(path: &Path) -> Result<(), String> {
        if !path.is_absolute() {
            return Err("Expected an absolute local path.".into());
        }
        let m = std::fs::metadata(path)
            .map_err(|e| format!("Cannot access this item. Refresh the index. {e}"))?;
        if !m.is_file() && !m.is_dir() {
            return Err("Not a file or folder.".into());
        }
        // Keep the target's original spelling: canonicalize() can create a verbatim
        // path that older Shell handlers cannot open.
        shell(path.as_os_str(), path.parent())
    }
}
#[cfg(windows)]
pub use win::*;
#[cfg(not(windows))]
pub struct Desktop;
#[cfg(not(windows))]
pub fn start() -> (Desktop, async_channel::Receiver<DesktopEvent>) {
    (Desktop, async_channel::unbounded().1)
}
#[cfg(not(windows))]
pub fn hide(window: &mut gpui::Window) {
    window.minimize_window();
}
#[cfg(not(windows))]
pub fn wake() {}
#[cfg(not(windows))]
pub fn restore(window: &gpui::Window) {
    window.activate_window();
}
#[cfg(not(windows))]
pub fn open(_: &std::path::Path) -> Result<(), String> {
    Err("This prototype targets Windows.".into())
}

#[cfg(not(windows))]
pub fn open_web(_: &str) -> Result<(), String> {
    Err("This prototype targets Windows.".into())
}

#[cfg(not(windows))]
pub fn work_area_bottom(_: &gpui::Window) -> Option<f32> {
    None
}
#[cfg(not(windows))]
pub fn reduced_motion() -> bool {
    true
}
#[cfg(not(windows))]
pub fn open_terminal(_: &std::path::Path) -> Result<(), String> {
    Err("This prototype targets Windows.".into())
}
#[cfg(not(windows))]
pub fn open_editor(_: &std::path::Path, _: &std::path::Path) -> Result<(), String> {
    Err("This prototype targets Windows.".into())
}
#[cfg(not(windows))]
pub fn open_pi_agent(_: &std::path::Path) -> Result<(), String> {
    Err("This prototype targets Windows.".into())
}
#[cfg(not(windows))]
pub fn reveal(_: &std::path::Path) -> Result<(), String> {
    Err("This prototype targets Windows.".into())
}

#[cfg(not(windows))]
pub fn single_instance() -> Option<()> {
    Some(())
}
