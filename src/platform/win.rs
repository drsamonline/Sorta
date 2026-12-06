//! Windows specifics.

use std::path::{Path, PathBuf};

/// Extended-length path prefix.
const PREFIX: &str = r"\\?\";
/// UNC form of the extended-length prefix.
const UNC_PREFIX: &str = r"\\?\UNC\";

/// `DRIVE_REMOTE` as returned by `GetDriveTypeW`.
const DRIVE_REMOTE: u32 = 4;

/// True when `path` sits on a network drive or a UNC share.
pub fn is_network_path(path: &Path) -> bool {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;

    let shown = path.to_string_lossy();

    // An extended-length UNC share is remote by definition.
    if shown.starts_with(r"\\?\UNC\") {
        return true;
    }
    // Drop any other extended-length prefix so `\\?\C:\...` is not mistaken
    // for a network share.
    let shown = shown.strip_prefix(r"\\?\").unwrap_or(&shown);

    // UNC paths are remote by definition.
    if shown.starts_with(r"\\") {
        return true;
    }

    // A drive-qualified path is checked with Windows; anything else is local.
    let mut chars = shown.chars();
    let Some(drive) = chars.next() else {
        return false;
    };
    if chars.next() != Some(':') || !drive.is_ascii_alphabetic() {
        return false;
    }

    let root = format!("{drive}:\\");
    let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives the call.
    let drive_type = unsafe { GetDriveTypeW(wide.as_ptr()) };
    drive_type == DRIVE_REMOTE
}

/// Adds the `\\?\` prefix when the path is long.
pub fn long_path(path: &Path) -> PathBuf {
    let shown = path.to_string_lossy();
    if shown.chars().count() < 260 || shown.starts_with(PREFIX) || !path.is_absolute() {
        return path.to_path_buf();
    }
    if let Some(rest) = shown.strip_prefix(r"\\") {
        return PathBuf::from(format!("{UNC_PREFIX}{rest}"));
    }
    PathBuf::from(format!("{PREFIX}{shown}"))
}

/// True when the process exists.
pub fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let filter = format!("PID eq {pid}");
    match std::process::Command::new("tasklist")
        .args(["/FI", &filter, "/NH", "/FO", "CSV"])
        .output()
    {
        Ok(output) => {
            let text = String::from_utf8_lossy(&output.stdout);
            text.contains(&pid.to_string())
        }
        Err(_) => false,
    }
}

/// Lowers this process's priority to `BELOW_NORMAL_PRIORITY_CLASS`.
pub fn set_background_priority() -> std::io::Result<()> {
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS,
    };

    // SAFETY: `GetCurrentProcess` returns a pseudo-handle valid for the process
    // lifetime; `SetPriorityClass` is safe to call with it.
    let ok = unsafe { SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS) };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// True when the machine looks idle.
pub fn is_idle() -> bool {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    const IDLE_THRESHOLD_MS: u32 = 60_000;

    let mut info = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: `info` is a valid, initialised LASTINPUTINFO whose cbSize is set.
    let ok = unsafe { GetLastInputInfo(&mut info) };
    if ok == 0 {
        return true;
    }
    // SAFETY: GetTickCount has no preconditions.
    let now = unsafe { GetTickCount() };
    now.wrapping_sub(info.dwTime) >= IDLE_THRESHOLD_MS
}
