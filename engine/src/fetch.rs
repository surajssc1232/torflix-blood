//! HTTPS for the sites Blood's own TLS can't talk to: it speaks 1.3 only.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// Above this a page isn't one torflix asked for.
const MAX_BODY: usize = 64 * 1024 * 1024;
const TOO_BIG: &str = "the reply is too big";
const TIMED_OUT: &str = "timed out";

fn said(e: reqwest::Error) -> String {
    if e.is_timeout() { TIMED_OUT.into() } else { e.to_string() }
}

#[derive(Deserialize)]
struct Ask {
    url: String,
    agent: String,
    /// Sent as a POST when there is one.
    #[serde(default)]
    json: String,
    timeout_ms: u64,
}

static REPLIES: OnceLock<Mutex<HashMap<u64, Vec<u8>>>> = OnceLock::new();
static NEXT: AtomicU64 = AtomicU64::new(1);

fn replies() -> std::sync::MutexGuard<'static, HashMap<u64, Vec<u8>>> {
    REPLIES.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

fn runtime() -> Option<&'static tokio::runtime::Runtime> {
    static RT: OnceLock<Option<tokio::runtime::Runtime>> = OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().ok()).as_ref()
}

fn client() -> Option<&'static reqwest::Client> {
    static CLIENT: OnceLock<Option<reqwest::Client>> = OnceLock::new();
    CLIENT.get_or_init(|| reqwest::Client::builder().connect_timeout(Duration::from_secs(8)).build().ok()).as_ref()
}

pub fn fetch(ask: &str) -> u64 {
    let out = match get(ask) {
        Ok(v) => v,
        Err(why) => format!("0\n\n{why}").into_bytes(),
    };
    keep(out)
}

/// A reply for Blood to collect.
pub fn keep(out: Vec<u8>) -> u64 {
    let h = NEXT.fetch_add(1, Ordering::Relaxed);
    replies().insert(h, out);
    h
}

/// Once more after a hiccup: a dropped connection, or a server too busy to answer.
fn get(ask: &str) -> Result<Vec<u8>, String> {
    let first = once(ask);
    let busy = match &first {
        Ok(r) => ["502", "503", "504"].iter().any(|s| r.starts_with(s.as_bytes())),
        Err(why) => why != TIMED_OUT && why != TOO_BIG,
    };
    if !busy {
        return first;
    }
    std::thread::sleep(Duration::from_millis(400));
    once(ask).or(first)
}

fn once(ask: &str) -> Result<Vec<u8>, String> {
    let ask: Ask = serde_json::from_str(ask).map_err(|e| e.to_string())?;
    let (rt, client) = (runtime().ok_or("no runtime")?, client().ok_or("no client")?);
    rt.block_on(async {
        let mut req = if ask.json.is_empty() {
            client.get(&ask.url)
        } else {
            client.post(&ask.url).header("Content-Type", "application/json").body(ask.json)
        };
        req = req.header("User-Agent", ask.agent).header("Accept-Encoding", "gzip").timeout(Duration::from_millis(ask.timeout_ms));
        let mut r = req.send().await.map_err(said)?;
        let mut out = format!("{}\n{}\n", r.status().as_u16(), r.url()).into_bytes();
        while let Some(part) = r.chunk().await.map_err(said)? {
            if out.len() + part.len() > MAX_BODY {
                return Err(TOO_BIG.into());
            }
            out.extend_from_slice(&part);
        }
        Ok(out)
    })
}

pub fn len(h: u64) -> u64 {
    replies().get(&h).map_or(0, |r| r.len() as u64)
}

pub fn take(h: u64, out: &mut [u8]) -> u64 {
    let Some(r) = replies().remove(&h) else { return 0 };
    let n = r.len().min(out.len());
    out[..n].copy_from_slice(&r[..n]);
    n as u64
}
