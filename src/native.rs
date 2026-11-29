//! Win32 integration. The low-level hook passes every event through and never logs keys.
#[cfg(windows)]
mod win {
    use quickfind_core::DoubleCtrl;
    use std::os::windows::process::CommandExt;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::{cell::RefCell, os::windows::ffi::OsStrExt, path::Path, ptr::null_mut, time::Instant};
    use windows_sys::Win32::{Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::{Input::KeyboardAndMouse::{VK_LCONTROL, VK_RCONTROL, VK_CONTROL}, Shell::{ShellExecuteExW, SHELLEXECUTEINFOW, SEE_MASK_NOASYNC, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS}, WindowsAndMessaging::*}};
    thread_local! { static STATE: RefCell<Option<(DoubleCtrl, Instant, async_channel::Sender<()>)>> = const { RefCell::new(None) }; }
    pub struct Instance(HANDLE);
    impl Drop for Instance { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }
    pub fn single_instance() -> Option<Instance> {
        use windows_sys::Win32::System::Threading::CreateMutexW;
        let name: Vec<u16> = "Local\\QuickFind.Desktop.v1".encode_utf16().chain(Some(0)).collect();
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if h.is_null() { return None; }
            if GetLastError() == ERROR_ALREADY_EXISTS { CloseHandle(h); return None; }
            Some(Instance(h))
        }
    }
    pub fn start() -> async_channel::Receiver<()> {
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || unsafe {
            STATE.with(|s| *s.borrow_mut() = Some((DoubleCtrl::default(), Instant::now(), tx)));
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), GetModuleHandleW(std::ptr::null()), 0);
            if hook.is_null() { eprintln!("Double Ctrl hook failed: {}", std::io::Error::last_os_error()); return; }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 { TranslateMessage(&msg); DispatchMessageW(&msg); }
            UnhookWindowsHookEx(hook);
        }); rx
    }
    unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code >= 0 && lparam != 0 {
            let event = &*(lparam as *const KBDLLHOOKSTRUCT);
            let msg = wparam as u32;
            if event.flags & LLKHF_INJECTED == 0 {
                STATE.with(|s| if let Ok(mut slot) = s.try_borrow_mut() { if let Some((ctrl, start, tx)) = slot.as_mut() {
                    let vk = event.vkCode as u16;
                    let side = if vk == VK_LCONTROL || vk == VK_CONTROL { 1 } else if vk == VK_RCONTROL { 2 } else { 0 };
                    let now = start.elapsed();
                    if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN { if side == 0 { ctrl.other_down(); } else { ctrl.ctrl_down(side, now); } }
                    else if (msg == WM_KEYUP || msg == WM_SYSKEYUP) && side != 0 && ctrl.ctrl_up(side, now) { let _ = tx.try_send(()); }
                }});
            }
        }
        CallNextHookEx(null_mut(), code, wparam, lparam)
    }
    pub fn restore(window: &gpui::Window) {
        if let Ok(handle) = HasWindowHandle::window_handle(window) { if let RawWindowHandle::Win32(h) = handle.as_raw() {
            let hwnd = h.hwnd.get() as HWND;
            unsafe { ShowWindow(hwnd, SW_RESTORE); SetForegroundWindow(hwnd); }
        }}
        window.activate_window();
    }
    pub fn reveal(path: &Path) -> Result<(), String> {
        if !path.exists() { return Err("Item is no longer available.".into()); }
        // A filesystem path cannot contain double quotes on Windows; reject anyway.
        if path.to_string_lossy().contains('"') { return Err("Invalid file path.".into()); }
        let mut arg = std::ffi::OsString::from("/select,\"");
        arg.push(path.as_os_str()); arg.push("\"");
        std::process::Command::new("explorer.exe").raw_arg(arg).spawn().map(|_| ()).map_err(|_| "Unable to open Explorer.".into())
    }
    // Shell extensions and .lnk resolution may require a COM STA. Only call from a
    // dedicated launch thread (or the standalone diagnostic command).
    struct ComSta;
    impl Drop for ComSta {
        fn drop(&mut self) { unsafe { windows_sys::Win32::System::Com::CoUninitialize(); } }
    }
    fn shell(target: &std::ffi::OsStr, directory: Option<&Path>) -> Result<(), String> {
        use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
        let hr=unsafe { CoInitializeEx(std::ptr::null(), (COINIT_APARTMENTTHREADED|COINIT_DISABLE_OLE1DDE) as u32) };
        if hr<0 { return Err(format!("Windows COM initialization failed (0x{:08X}).",hr as u32)); }
        let _com=ComSta;
        let file:Vec<u16>=target.encode_wide().chain(Some(0)).collect();
        if file[..file.len()-1].contains(&0){return Err("Invalid target path.".into());}
        let dir=directory.map(|p|p.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<u16>>());
        let mut info:SHELLEXECUTEINFOW=unsafe{std::mem::zeroed()};
        info.cbSize=std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask=SEE_MASK_NOASYNC|SEE_MASK_FLAG_NO_UI|SEE_MASK_NOCLOSEPROCESS;
        // Null verb selects the registered default action, including shortcuts and documents.
        info.lpFile=file.as_ptr();
        info.lpDirectory=dir.as_ref().map_or(std::ptr::null(),|d|d.as_ptr());
        info.nShow=SW_SHOWNORMAL;
        let ok=unsafe{ShellExecuteExW(&mut info)};
        if ok==0 {
            let error=std::io::Error::last_os_error();
            let recovery=match error.raw_os_error(){
                Some(2|3)=>"The target no longer exists. Refresh the index.",
                Some(5)=>"Access denied. Check the item's permissions.",
                Some(1155)=>"No default application is associated with this file. Set one in Windows Settings.",
                Some(740)=>"This application requires elevation. Open it manually if appropriate.",
                _=>"Try opening the item from Explorer.",
            };
            return Err(format!("{} Windows error: {}",recovery,error));
        }
        if !info.hProcess.is_null(){unsafe{CloseHandle(info.hProcess);}}
        Ok(())
    }
    pub fn open_web(raw: &str) -> Result<(), String> {
        let url=reqwest::Url::parse(raw).map_err(|_|"Invalid URL.")?;
        if !matches!(url.scheme(),"http"|"https")||url.host_str().is_none()||!url.username().is_empty()||url.password().is_some(){
            return Err("Only HTTP(S) links without embedded credentials are allowed.".into());
        }
        shell(std::ffi::OsStr::new(url.as_str()),None)
    }
    pub fn open(path: &Path) -> Result<(), String> {
        if !path.is_absolute(){return Err("Expected an absolute local path.".into());}
        let m=std::fs::metadata(path).map_err(|e|format!("Cannot access this item. Refresh the index. {e}"))?;
        if !m.is_file()&&!m.is_dir(){return Err("Not a file or folder.".into());}
        // Keep the target's original spelling: canonicalize() can create a verbatim
        // path that older Shell handlers cannot open.
        shell(path.as_os_str(),path.parent())
    }

}
#[cfg(windows)] pub use win::*;
#[cfg(not(windows))] pub fn start() -> async_channel::Receiver<()> { async_channel::bounded::<()>(1).1 }
#[cfg(not(windows))] pub fn restore(window: &gpui::Window) { window.activate_window(); }
#[cfg(not(windows))] pub fn open(_: &std::path::Path) -> Result<(), String> { Err("This prototype targets Windows.".into()) }

#[cfg(not(windows))] pub fn open_web(_: &str) -> Result<(), String> { Err("This prototype targets Windows.".into()) }

#[cfg(not(windows))] pub fn reveal(_: &std::path::Path) -> Result<(), String> { Err("This prototype targets Windows.".into()) }

#[cfg(not(windows))] pub fn single_instance() -> Option<()> { Some(()) }
