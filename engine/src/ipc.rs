//! mpv's control channel: a socket file, or a named pipe on Windows.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

#[cfg(unix)]
type Conn = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Conn = std::fs::File;

#[cfg(unix)]
fn connect(path: &str) -> std::io::Result<Conn> {
    Conn::connect(path)
}

#[cfg(windows)]
fn connect(path: &str) -> std::io::Result<Conn> {
    std::fs::OpenOptions::new().read(true).write(true).open(path)
}

static OPEN: OnceLock<Mutex<HashMap<u64, Arc<Conn>>>> = OnceLock::new();
static NEXT: AtomicU64 = AtomicU64::new(1);

fn all() -> std::sync::MutexGuard<'static, HashMap<u64, Arc<Conn>>> {
    OPEN.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

fn conn(h: u64) -> Option<Arc<Conn>> {
    all().get(&h).cloned()
}

pub fn open(path: &str) -> u64 {
    let Ok(c) = connect(path) else { return 0 };
    let h = NEXT.fetch_add(1, Ordering::Relaxed);
    all().insert(h, Arc::new(c));
    h
}

pub fn send(h: u64, data: &[u8]) -> bool {
    conn(h).is_some_and(|c| (&*c).write_all(data).is_ok())
}

pub fn recv(h: u64, out: &mut [u8]) -> usize {
    conn(h).and_then(|c| (&*c).read(out).ok()).unwrap_or(0)
}

pub fn close(h: u64) {
    all().remove(&h);
}
