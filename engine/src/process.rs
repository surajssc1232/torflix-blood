//! Telling whether another torflix is around, and leaving one behind.
//!
//! A lock on a file goes when its process does, however it ends, so there is
//! no stale pid to be wrong about.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

static HELD: OnceLock<Mutex<HashMap<String, File>>> = OnceLock::new();

fn held() -> std::sync::MutexGuard<'static, HashMap<String, File>> {
    HELD.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

fn open(path: &str) -> std::io::Result<File> {
    if let Some(dir) = std::path::Path::new(path).parent() {
        std::fs::create_dir_all(dir)?;
    }
    OpenOptions::new().create(true).truncate(false).write(true).open(path)
}

pub fn lock(path: &str) -> bool {
    let mut held = held();
    if held.contains_key(path) {
        return true;
    }
    match open(path) {
        Ok(f) if f.try_lock().is_ok() => {
            held.insert(path.into(), f);
            true
        }
        _ => false,
    }
}

pub fn locked(path: &str) -> bool {
    if held().contains_key(path) || !std::path::Path::new(path).exists() {
        return false;
    }
    match open(path) {
        Ok(f) => match f.try_lock() {
            Ok(()) => {
                let _ = f.unlock();
                false
            }
            Err(std::fs::TryLockError::WouldBlock) => true,
            Err(_) => false,
        },
        Err(_) => false,
    }
}

pub fn unlock(path: &str) {
    if let Some(f) = held().remove(path) {
        let _ = f.unlock();
    }
}

/// This program's file. Linux says "(deleted)" once a new build took its
/// place, and the new one is the one to run then.
fn this_program() -> std::io::Result<std::path::PathBuf> {
    let exe = std::env::current_exe()?;
    match exe.to_str().and_then(|p| p.strip_suffix(" (deleted)")) {
        Some(p) if !exe.exists() => Ok(p.into()),
        _ => Ok(exe),
    }
}

pub fn spawn_daemon() -> std::io::Result<()> {
    let mut cmd = Command::new(this_program()?);
    cmd.arg("--daemon").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own group, so closing the terminal doesn't take it along.
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_is_held_once_and_let_go() {
        let path = std::env::temp_dir().join(format!("tfblood-lock-{}", std::process::id())).display().to_string();
        assert!(!locked(&path));
        assert!(lock(&path) && lock(&path));
        // Another opener is refused while it's held.
        assert!(open(&path).unwrap().try_lock().is_err());
        unlock(&path);
        assert!(!locked(&path));
        let _ = std::fs::remove_file(&path);
    }
}
