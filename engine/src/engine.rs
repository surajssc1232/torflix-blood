//! The torrent engine, on a thread of its own, answering over HTTP on this
//! machine only: the player streams from there, and so does another torflix.

use anyhow::{anyhow, Context, Result};
use librqbit::dht::DhtPersistenceConfig;
use librqbit::http_api::{HttpApi, HttpApiOptions};
use librqbit::{Api, DhtSessionConfig, ListenerOptions, Session, SessionOptions, SessionPersistenceConfig};
use serde::Deserialize;
use std::net::{Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::Duration;

#[derive(Deserialize, Clone)]
struct Config {
    /// `127.0.0.1:3031`
    api: String,
    /// The first of a few ports to try for peers.
    peer_port: u16,
    downloads: PathBuf,
    session: PathBuf,
    /// Where the DHT's peer table is kept. Its own file, so that another
    /// rqbit on this machine doesn't fight over it.
    dht: PathBuf,
}

struct Engine {
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

fn held() -> std::sync::MutexGuard<'static, Option<Engine>> {
    ENGINE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn running() -> bool {
    held().as_ref().is_some_and(|e| e.thread.as_ref().is_some_and(|t| !t.is_finished()))
}

pub fn stop() {
    let Some(mut e) = held().take() else { return };
    if let Some(tx) = e.shutdown.take() {
        let _ = tx.send(());
    }
    if let Some(t) = e.thread.take() {
        // Trackers are told goodbye on the way out; don't wait on a slow one.
        let until = std::time::Instant::now() + Duration::from_secs(8);
        while !t.is_finished() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        if t.is_finished() {
            let _ = t.join();
        }
    }
}

pub fn start(cfg: &str) -> Result<()> {
    let cfg: Config = serde_json::from_str(cfg).context("engine config")?;
    let addr: SocketAddr = cfg.api.parse().map_err(|_| anyhow!("{} isn't an address the engine can use", cfg.api))?;
    if running() {
        return Ok(());
    }
    // Every peer is a socket, and the usual limit is 1024 open files. Past it
    // the engine can't be reached either. Not fatal if refused.
    let _ = librqbit::try_increase_nofile_limit();
    std::fs::create_dir_all(&cfg.downloads).context("making the download folder")?;
    std::fs::create_dir_all(&cfg.session).context("making the session folder")?;
    if let Some(dir) = cfg.dht.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let (shutdown, stopped) = tokio::sync::oneshot::channel::<()>();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();
    let thread = std::thread::Builder::new().name("torrent-engine".into()).spawn(move || {
        let rt = match tokio::runtime::Runtime::new() {
            Ok(rt) => rt,
            Err(e) => return drop(ready_tx.send(Err(e.to_string()))),
        };
        rt.block_on(run(cfg, addr, stopped, ready_tx));
        rt.shutdown_timeout(Duration::from_secs(2));
    })?;
    *held() = Some(Engine { shutdown: Some(shutdown), thread: Some(thread) });
    match ready_rx.recv_timeout(Duration::from_secs(60)) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(e)) => {
            stop();
            Err(anyhow!(e))
        }
        Err(_) => {
            stop();
            Err(anyhow!("the torrent engine did not start"))
        }
    }
}

fn options(cfg: &Config, port: Option<u16>) -> SessionOptions {
    SessionOptions {
        // Remember torrents across restarts, so unfinished downloads pick up
        // where they left off, without checking every file again first.
        persistence: Some(SessionPersistenceConfig::Json { folder: Some(cfg.session.clone()) }),
        fastresume: true,
        dht: Some(DhtSessionConfig {
            persistence: Some(DhtPersistenceConfig { config_filename: Some(cfg.dht.clone()), ..Default::default() }),
            ..Default::default()
        }),
        // Without a port no peer can reach us, only the ones we dial.
        listen: port.map(|port| ListenerOptions {
            listen_addr: (Ipv6Addr::UNSPECIFIED, port).into(),
            enable_upnp_port_forwarding: true,
            ..Default::default()
        }),
        ..Default::default()
    }
}

async fn run(cfg: Config, addr: SocketAddr, stopped: tokio::sync::oneshot::Receiver<()>, ready: std::sync::mpsc::Sender<Result<(), String>>) {
    // First, since it's the one that says whether another engine is there.
    let listener = match librqbit_dualstack_sockets::TcpListener::bind_tcp(addr, Default::default()) {
        Ok(l) => l,
        Err(e) => return drop(ready.send(Err(format!("{addr} is taken: {e:#}")))),
    };
    // A port of our own, so peers that knew us last time find us again; the
    // next few if it's taken, then any, then none rather than no engine.
    let ports = (0..4).map(|i| cfg.peer_port.checked_add(i)).chain([Some(0), None]);
    let mut session = Err(anyhow!("no port tried"));
    for port in ports {
        session = Session::new_with_opts(cfg.downloads.clone(), options(&cfg, port)).await;
        if session.is_ok() {
            break;
        }
    }
    let session = match session {
        Ok(s) => s,
        Err(e) => return drop(ready.send(Err(format!("{e:#}")))),
    };
    let api = Api::new(session.clone(), None, None);
    let http = HttpApi::new(api, Some(HttpApiOptions { read_only: false, allow_create: true, ..Default::default() }));
    let _ = ready.send(Ok(()));
    tokio::select! {
        _ = http.make_http_api_and_run(listener, None) => {}
        _ = stopped => {}
    }
    // Pauses everything, so where each download got to is on disk. Not saved
    // as "paused": they carry on next time.
    session.stop().await;
}
