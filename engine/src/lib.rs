//! What Blood links in: the rqbit torrent engine, and the few things every
//! system does its own way. Plain C functions; text goes in and out as a
//! pointer and a length, and nothing here unwinds into Blood.

mod engine;
mod fetch;
mod ipc;
mod process;

use std::panic::{catch_unwind, AssertUnwindSafe};

/// Text from Blood. A null pointer is only ever an empty string.
unsafe fn text<'a>(p: *const u8, n: usize) -> std::borrow::Cow<'a, str> {
    if p.is_null() || n == 0 {
        return "".into();
    }
    String::from_utf8_lossy(std::slice::from_raw_parts(p, n))
}

unsafe fn bytes<'a>(p: *const u8, n: usize) -> &'a [u8] {
    if p.is_null() || n == 0 { &[] } else { std::slice::from_raw_parts(p, n) }
}

unsafe fn room<'a>(p: *mut u8, n: usize) -> &'a mut [u8] {
    if p.is_null() || n == 0 { &mut [] } else { std::slice::from_raw_parts_mut(p, n) }
}

fn guard<T>(on_panic: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(on_panic)
}

/// Start the engine from a JSON config. 0 when it's up; otherwise the length
/// of the reason, written to `err`.
#[no_mangle]
pub unsafe extern "C" fn tf_engine_start(cfg: *const u8, cfg_len: usize, err: *mut u8, err_len: usize) -> i32 {
    let (cfg, err) = (text(cfg, cfg_len), room(err, err_len));
    let why = guard("the engine crashed while starting".to_string(), || match engine::start(&cfg) {
        Ok(()) => String::new(),
        Err(e) => format!("{e:#} "),
    });
    let n = why.len().min(err.len());
    err[..n].copy_from_slice(&why.as_bytes()[..n]);
    n as i32
}

/// 1 while an engine started here is running.
#[no_mangle]
pub extern "C" fn tf_engine_running() -> i32 {
    guard(0, || engine::running() as i32)
}

/// Stop the engine started here, saving where each download got to.
#[no_mangle]
pub extern "C" fn tf_engine_stop() {
    guard((), engine::stop)
}

/// Fetch a page described in JSON. The handle holds "status\nurl\nbody", or a
/// status of 0 and the reason.
#[no_mangle]
pub unsafe extern "C" fn tf_fetch(ask: *const u8, ask_len: usize) -> u64 {
    let ask = text(ask, ask_len);
    guard(0, || fetch::fetch(&ask))
}

#[no_mangle]
pub extern "C" fn tf_reply_len(h: u64) -> u64 {
    guard(0, || fetch::len(h))
}

/// Copy a reply out and let go of it.
#[no_mangle]
pub unsafe extern "C" fn tf_reply_take(h: u64, out: *mut u8, out_len: usize) -> u64 {
    let out = room(out, out_len);
    guard(0, || fetch::take(h, out))
}

/// Connect to mpv's control socket. 0 when nothing answers there yet.
#[no_mangle]
pub unsafe extern "C" fn tf_ipc_open(path: *const u8, path_len: usize) -> u64 {
    let path = text(path, path_len);
    guard(0, || ipc::open(&path))
}

/// 1 when all of it was sent.
#[no_mangle]
pub unsafe extern "C" fn tf_ipc_send(h: u64, data: *const u8, len: usize) -> i32 {
    let data = bytes(data, len);
    guard(0, || ipc::send(h, data) as i32)
}

/// Wait for some bytes; 0 once the other end is gone.
#[no_mangle]
pub unsafe extern "C" fn tf_ipc_recv(h: u64, out: *mut u8, out_len: usize) -> u64 {
    let out = room(out, out_len);
    guard(0, || ipc::recv(h, out) as u64)
}

#[no_mangle]
pub extern "C" fn tf_ipc_close(h: u64) {
    guard((), || ipc::close(h))
}

/// Take a lock file for as long as this process lives. 0 when another has it.
#[no_mangle]
pub unsafe extern "C" fn tf_lock(path: *const u8, path_len: usize) -> i32 {
    let path = text(path, path_len);
    guard(0, || process::lock(&path) as i32)
}

/// Whether another process holds a lock file.
#[no_mangle]
pub unsafe extern "C" fn tf_locked(path: *const u8, path_len: usize) -> i32 {
    let path = text(path, path_len);
    guard(0, || process::locked(&path) as i32)
}

#[no_mangle]
pub unsafe extern "C" fn tf_unlock(path: *const u8, path_len: usize) {
    let path = text(path, path_len);
    guard((), || process::unlock(&path))
}

/// Run this same program again with `--daemon`, outliving the terminal.
#[no_mangle]
pub extern "C" fn tf_spawn_daemon() -> i32 {
    guard(0, || process::spawn_daemon().is_ok() as i32)
}
