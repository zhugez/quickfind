#[derive(Clone, Copy)]
pub enum Integration {
    Startup,
    Explorer,
}

#[cfg(windows)]
mod win {
    use super::Integration;
    use std::{
        io,
        os::windows::ffi::OsStrExt,
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND},
        System::Registry::*,
    };

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const MENU: [(&str, &str); 2] = [
        (r"Software\Classes\Directory\shell\QuickFind.Search", "%1"),
        (
            r"Software\Classes\Directory\Background\shell\QuickFind.Search",
            "%V",
        ),
    ];

    fn wide(value: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
        value.as_ref().encode_wide().chain(Some(0)).collect()
    }
    fn check(code: u32) -> io::Result<()> {
        if code == 0 {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(code as i32))
        }
    }
    fn missing(code: u32) -> bool {
        matches!(code, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND)
    }
    fn read(path: &str, name: &str) -> io::Result<bool> {
        let mut bytes = 0;
        let code = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                wide(path).as_ptr(),
                wide(name).as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                null_mut(),
                &mut bytes,
            )
        };
        if missing(code) {
            return Ok(false);
        }
        check(code)?;
        Ok(bytes > 2)
    }

    fn write(path: &str, name: &str, value: impl AsRef<std::ffi::OsStr>) -> io::Result<()> {
        let mut key = null_mut();
        let data = wide(value);
        unsafe {
            check(RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(path).as_ptr(),
                0,
                null(),
                0,
                KEY_SET_VALUE,
                null(),
                &mut key,
                null_mut(),
            ))?;
            let code = RegSetKeyValueW(
                key,
                null(),
                wide(name).as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            );
            RegCloseKey(key);
            check(code)
        }
    }

    pub fn enabled(setting: Integration) -> io::Result<bool> {
        match setting {
            Integration::Startup => read(RUN, "QuickFind"),
            Integration::Explorer => {
                for (path, _) in MENU {
                    if !read(&format!("{path}\\command"), "")? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
        }
    }

    pub fn configure(setting: Integration, enable: bool) -> io::Result<()> {
        if enable {
            let exe = std::env::current_exe()?;
            let mut command = std::ffi::OsString::from("\"");
            command.push(exe.as_os_str());
            command.push("\"");
            match setting {
                Integration::Startup => {
                    command.push(" --startup");
                    write(RUN, "QuickFind", command)
                }
                Integration::Explorer => {
                    for (path, placeholder) in MENU {
                        write(path, "", "Search with Fynix")?;
                        write(path, "Icon", exe.as_os_str())?;
                        let mut command = command.clone();
                        command.push(format!(" --context --root \"{placeholder}\\.\""));
                        write(&format!("{path}\\command"), "", command)?;
                    }
                    Ok(())
                }
            }
        } else {
            let mut first_err = None;
            let mut record = |code| {
                if !missing(code) {
                    if let Err(err) = check(code) {
                        first_err.get_or_insert(err);
                    }
                }
            };
            unsafe {
                match setting {
                    Integration::Startup => record(RegDeleteKeyValueW(
                        HKEY_CURRENT_USER,
                        wide(RUN).as_ptr(),
                        wide("QuickFind").as_ptr(),
                    )),
                    Integration::Explorer => {
                        for (path, _) in MENU {
                            record(RegDeleteTreeW(HKEY_CURRENT_USER, wide(path).as_ptr()));
                        }
                    }
                }
            }
            first_err.map_or(Ok(()), Err)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn integrations_turn_on_and_off_without_leftovers() {
            // Redirect HKEY_CURRENT_USER for this process, so real settings stay untouched.
            let scratch = format!("Software\\Fynix.Test.{}", std::process::id());
            let mut key = null_mut();
            unsafe {
                check(RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    wide(&scratch).as_ptr(),
                    0,
                    null(),
                    0,
                    KEY_ALL_ACCESS,
                    null(),
                    &mut key,
                    null_mut(),
                ))
                .unwrap();
                check(RegOverridePredefKey(HKEY_CURRENT_USER, key)).unwrap();
            }
            let run = || -> io::Result<()> {
                for setting in [Integration::Startup, Integration::Explorer] {
                    assert!(!enabled(setting)?);
                    configure(setting, false)?; // Turning off twice is not an error.
                    configure(setting, true)?;
                    assert!(enabled(setting)?);
                    configure(setting, false)?;
                    assert!(!enabled(setting)?);
                }
                for (path, _) in MENU {
                    assert!(!read(path, "")?, "{path} was left behind");
                }
                Ok(())
            };
            let result = std::panic::catch_unwind(run);
            unsafe {
                RegOverridePredefKey(HKEY_CURRENT_USER, null_mut());
                RegCloseKey(key);
                RegDeleteTreeW(HKEY_CURRENT_USER, wide(&scratch).as_ptr());
            }
            result.unwrap().unwrap();
        }
    }
}

#[cfg(windows)]
pub use win::{configure, enabled};

#[cfg(not(windows))]
pub fn enabled(_: Integration) -> std::io::Result<bool> {
    Ok(false)
}
#[cfg(not(windows))]
pub fn configure(_: Integration, _: bool) -> std::io::Result<()> {
    Err(std::io::Error::other("Requires Windows"))
}
