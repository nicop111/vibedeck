//! Pseudo terminals for agents, builds and shells.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use anyhow::{Context, Result};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::cmd;

/// Output kept for showing a terminal again and for build logs.
const KEEP: usize = 2 << 20;

pub enum Event {
    /// New output, and its position in the whole stream.
    Output {
        id: String,
        offset: u64,
        data: Vec<u8>,
    },
    Exit {
        id: String,
        code: Option<i32>,
        output: Vec<u8>,
    },
}

type Sink = Arc<dyn Fn(Event) + Send + Sync>;

struct Output {
    data: Vec<u8>,
    /// Stream position of `data[0]`.
    start: u64,
    last: std::time::Instant,
}

struct Term {
    master: Box<dyn MasterPty + Send>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    pid: u32,
    output: Arc<Mutex<Output>>,
}

#[derive(Clone)]
pub struct Terminals {
    terms: Arc<Mutex<HashMap<String, Term>>>,
    sink: Sink,
}

pub struct Start<'a> {
    pub id: &'a str,
    pub argv: &'a [String],
    pub dir: &'a Path,
    pub env: &'a [(&'a str, String)],
    pub cols: u16,
    pub rows: u16,
}

fn lock<T: ?Sized>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize { cols: cols.max(2), rows: rows.max(2), pixel_width: 0, pixel_height: 0 }
}

impl Terminals {
    pub fn new(sink: impl Fn(Event) + Send + Sync + 'static) -> Self {
        Self { terms: Default::default(), sink: Arc::new(sink) }
    }

    pub fn start(&self, s: &Start) -> Result<()> {
        let program = cmd::which(&s.argv[0]).with_context(|| format!("{} is not installed", s.argv[0]))?;
        let pair = native_pty_system().openpty(size(s.cols, s.rows))?;
        let mut c = CommandBuilder::new(program);
        c.args(&s.argv[1..]);
        c.cwd(s.dir);
        c.env("PATH", cmd::login_path());
        c.env("TERM", "xterm-256color");
        c.env("COLORTERM", "truecolor");
        // Left over when vibedeck itself was started by an agent; they confuse nested sessions.
        for v in [
            "CLAUDECODE",
            "CLAUDE_CODE_ENTRYPOINT",
            "CLAUDE_CODE_SESSION_ID",
            "CLAUDE_CODE_SSE_PORT",
            "CLAUDE_CODE_CHILD_SESSION",
        ] {
            c.env_remove(v);
        }
        for (k, v) in s.env {
            c.env(k, v);
        }
        let mut child = pair.slave.spawn_command(c).with_context(|| format!("could not start {}", s.argv[0]))?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        let output = Arc::new(Mutex::new(Output { data: vec![], start: 0, last: std::time::Instant::now() }));
        let pid = child.process_id().unwrap_or(0);
        lock(&self.terms).insert(
            s.id.into(),
            Term { master: pair.master, writer: Arc::new(Mutex::new(writer)), pid, output: output.clone() },
        );

        let (sink, id, out) = (self.sink.clone(), s.id.to_string(), output.clone());
        let reading = std::thread::spawn(move || {
            let mut buf = vec![0; 64 << 10];
            while let Ok(n @ 1..) = reader.read(&mut buf) {
                let offset = {
                    let mut o = lock(&out);
                    let offset = o.start + o.data.len() as u64;
                    o.data.extend_from_slice(&buf[..n]);
                    if o.data.len() > KEEP * 2 {
                        let cut = o.data.len() - KEEP;
                        o.data.drain(..cut);
                        o.start += cut as u64;
                    }
                    o.last = std::time::Instant::now();
                    offset
                };
                sink(Event::Output { id: id.clone(), offset, data: buf[..n].to_vec() });
            }
        });

        let (me, id) = (self.clone(), s.id.to_string());
        std::thread::spawn(move || {
            let code = child.wait().ok().map(|s| s.exit_code() as i32);
            // Background processes may keep the terminal open; give the last output a moment only.
            cmd::wait_until(Duration::from_millis(500), || reading.is_finished());
            let data = lock(&output).data.clone();
            lock(&me.terms).remove(&id);
            (me.sink)(Event::Exit { id, code, output: data });
        });
        Ok(())
    }

    /// Output so far, and the stream position right after it.
    pub fn snapshot(&self, id: &str) -> Option<(Vec<u8>, u64)> {
        let out = lock(&self.terms).get(id)?.output.clone();
        let o = lock(&out);
        Some((o.data.clone(), o.start + o.data.len() as u64))
    }

    pub fn write(&self, id: &str, data: &[u8]) -> Result<()> {
        let w = lock(&self.terms).get(id).context("the terminal has ended")?.writer.clone();
        let mut w = lock(&w);
        w.write_all(data)?;
        Ok(w.flush()?)
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<()> {
        if let Some(t) = lock(&self.terms).get(id) {
            t.master.resize(size(cols, rows))?;
        }
        Ok(())
    }

    /// Running terminals with the seconds since their last output.
    pub fn running(&self) -> HashMap<String, u64> {
        lock(&self.terms).iter().map(|(id, t)| (id.clone(), lock(&t.output).last.elapsed().as_secs())).collect()
    }

    /// End a terminal with everything started in it. Blocks until it is gone.
    pub fn stop(&self, id: &str) {
        let Some(pid) = lock(&self.terms).get(id).map(|t| t.pid) else { return };
        end_session(pid);
        cmd::wait_until(Duration::from_secs(2), || !lock(&self.terms).contains_key(id));
    }

    pub fn stop_all(&self) {
        let ids: Vec<String> = lock(&self.terms).keys().cloned().collect();
        let threads: Vec<_> = ids
            .into_iter()
            .map(|id| {
                let me = self.clone();
                std::thread::spawn(move || me.stop(&id))
            })
            .collect();
        for t in threads {
            let _ = t.join();
        }
    }
}

/// Processes of a terminal session, including those in other process groups, plus descendants.
#[cfg(target_os = "linux")]
fn session_processes(leader: u32) -> Vec<i32> {
    let all: Vec<(i32, i32, i32)> = std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let pid: i32 = e.file_name().to_str()?.parse().ok()?;
            let stat = std::fs::read_to_string(e.path().join("stat")).ok()?;
            // pid (name) state ppid pgrp session …; the name may contain anything.
            let mut f = stat.rsplit_once(") ")?.1.split(' ');
            if f.next()? == "Z" {
                return None;
            }
            let ppid = f.next()?.parse().ok()?;
            let session = f.nth(1)?.parse().ok()?;
            Some((pid, ppid, session))
        })
        .collect();
    let leader = leader as i32;
    let mut out: Vec<i32> = all.iter().filter(|(p, _, s)| *p == leader || *s == leader).map(|p| p.0).collect();
    loop {
        let more: Vec<i32> =
            all.iter().filter(|(p, pp, _)| out.contains(pp) && !out.contains(p)).map(|p| p.0).collect();
        if more.is_empty() {
            return out;
        }
        out.extend(more);
    }
}

#[cfg(unix)]
fn end_session(leader: u32) {
    if leader == 0 {
        return;
    }
    let signal = |pid: i32, sig| unsafe { libc::kill(pid, sig) == 0 };
    #[cfg(target_os = "linux")]
    let targets = session_processes(leader);
    // Elsewhere: the process group of the session leader.
    #[cfg(not(target_os = "linux"))]
    let targets = vec![-(leader as i32)];
    for sig in [libc::SIGHUP, libc::SIGTERM, libc::SIGCONT] {
        targets.iter().for_each(|p| {
            signal(*p, sig);
        });
    }
    #[cfg(target_os = "linux")]
    let alive = |p: &i32| {
        std::fs::read_to_string(format!("/proc/{p}/stat"))
            .is_ok_and(|s| s.rsplit_once(") ").is_some_and(|(_, r)| !r.starts_with('Z')))
    };
    #[cfg(not(target_os = "linux"))]
    let alive = |p: &i32| signal(*p, 0);
    if !cmd::wait_until(Duration::from_secs(4), || !targets.iter().any(alive)) {
        targets.iter().filter(|p| alive(p)).for_each(|p| {
            signal(*p, libc::SIGKILL);
        });
    }
}

#[cfg(windows)]
fn end_session(leader: u32) {
    let _ = std::process::Command::new("taskkill").args(["/T", "/F", "/PID", &leader.to_string()]).output();
}
