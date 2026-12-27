//! Starts other programs

use std::collections::BTreeMap;
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use windows::core::w;
use windows::Win32::System::Registry::*;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn start(command: &mut Command, env: &BTreeMap<String, String>) {
    command.env_clear().envs(env).creation_flags(CREATE_NO_WINDOW);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(home) = std::env::var_os("USERPROFILE") {
        command.current_dir(home);
    }
    if let Err(e) = command.spawn() {
        super::app::log(&format!("Failed to start {command:?}: {e}"));
    }
}

pub fn shell(script: &str, env: &BTreeMap<String, String>) {
    // /s: only the outer quotes are removed, the script is taken as it is
    start(Command::new("cmd.exe").raw_arg(format!("/d /s /c \"{script}\"")), env);
}

pub fn program(args: &[String], env: &BTreeMap<String, String>) {
    if let Some((program, args)) = args.split_first() {
        start(Command::new(program).args(args), env);
    }
}

pub fn set_start_at_login(enabled: bool) {
    let Ok(path) = std::env::current_exe() else { return };
    unsafe {
        let mut key = HKEY::default();
        let run = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
        if RegOpenKeyExW(HKEY_CURRENT_USER, run, None, KEY_SET_VALUE, &mut key).is_err() {
            return;
        }
        if enabled {
            let value = super::wide(&format!("\"{}\"", path.display()));
            let bytes = std::slice::from_raw_parts(value.as_ptr() as *const u8, value.len() * 2);
            let _ = RegSetValueExW(key, w!("nospace"), None, REG_SZ, Some(bytes));
        } else {
            let _ = RegDeleteValueW(key, w!("nospace"));
        }
        let _ = RegCloseKey(key);
    }
}
