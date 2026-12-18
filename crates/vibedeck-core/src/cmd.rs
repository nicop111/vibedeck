//! Running other programs and resolving paths safely inside a project.

use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

/// The PATH of the user's login shell. Apps started from a desktop launcher get a shorter one,
/// without ~/.cargo/bin, nvm and the like.
pub fn login_path() -> &'static str {
    static PATH: OnceLock<String> = OnceLock::new();
    PATH.get_or_init(|| {
        let own = std::env::var("PATH").unwrap_or_default();
        match shell_path() {
            Some(p) if p.contains('/') => {
                let mut dirs: Vec<PathBuf> = std::env::split_paths(&p).collect();
                for d in std::env::split_paths(&own) {
                    if !dirs.contains(&d) {
                        dirs.push(d);
                    }
                }
                std::env::join_paths(dirs).ok().and_then(|p| p.into_string().ok()).unwrap_or(own)
            }
            _ => own,
        }
    })
}

#[cfg(unix)]
fn shell_path() -> Option<String> {
    use std::io::Read;
    use std::os::unix::process::CommandExt;
    const MARK: &str = "__vibedeck_path__";
    let mut child = Command::new(default_shell())
        .args(["-ilc", &format!("printf '\\n{MARK}%s\\n' \"$PATH\"")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        // Own session: an interactive shell must not grab the terminal vibedeck runs in.
        .process_group(0)
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = stdout.read_to_end(&mut s);
        let _ = tx.send(String::from_utf8_lossy(&s).into_owned());
    });
    let out = rx.recv_timeout(Duration::from_secs(5)).ok();
    if out.is_none() {
        let _ = child.kill();
    }
    let _ = child.wait();
    out?.lines().find_map(|l| l.strip_prefix(MARK).map(str::to_string))
}

#[cfg(not(unix))]
fn shell_path() -> Option<String> {
    None
}

pub fn default_shell() -> String {
    #[cfg(windows)]
    return "powershell.exe".into();
    #[cfg(not(windows))]
    std::env::var("SHELL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/bin/sh".into())
}

/// Find an executable on the login PATH.
pub fn which(name: &str) -> Option<PathBuf> {
    let is_exec = |p: &Path| {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        }
        #[cfg(not(unix))]
        p.is_file()
    };
    if name.contains('/') {
        let p = expand_home(name);
        return is_exec(&p).then_some(p);
    }
    for dir in std::env::split_paths(login_path()) {
        for ext in if cfg!(windows) { &[".exe", ".cmd", ""][..] } else { &[""][..] } {
            let p = dir.join(format!("{name}{ext}"));
            if is_exec(&p) {
                return Some(p);
            }
        }
    }
    None
}

pub fn command(program: &str, dir: &Path) -> Command {
    let mut c = Command::new(which(program).unwrap_or_else(|| program.into()));
    c.current_dir(dir).env("PATH", login_path()).stdin(Stdio::null());
    c
}

pub struct Output {
    pub code: i32,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

/// Run to completion and capture the output, whatever the exit code.
pub fn capture(mut c: Command, input: Option<&[u8]>) -> Result<Output> {
    let name = c.get_program().to_string_lossy().into_owned();
    c.stdout(Stdio::piped()).stderr(Stdio::piped());
    if input.is_some() {
        c.stdin(Stdio::piped());
    }
    let mut child = c.spawn().with_context(|| format!("could not start {name}"))?;
    let writer = input.map(|data| {
        let (mut stdin, data) = (child.stdin.take().expect("piped"), data.to_vec());
        std::thread::spawn(move || {
            let _ = stdin.write_all(&data);
        })
    });
    let out = child.wait_with_output()?;
    if let Some(w) = writer {
        let _ = w.join();
    }
    Ok(Output {
        code: out.status.code().unwrap_or(-1),
        stdout: out.stdout,
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

/// Run and return stdout; a failure becomes an error with the program's own message.
pub fn run(c: Command) -> Result<String> {
    let name = c.get_program().to_string_lossy().into_owned();
    let out = capture(c, None)?;
    if out.code != 0 {
        let name = Path::new(&name).file_name().unwrap_or_default().to_string_lossy().into_owned();
        bail!("{name} failed ({}): {}", out.code, out.stderr.trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default()
}

pub fn expand_home(p: &str) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None if p == "~" => home(),
        None => p.into(),
    }
}

/// Write the home directory as `~`, so that project files never contain the user name.
pub fn collapse_home(p: &str) -> String {
    let h = home().to_string_lossy().into_owned();
    match p.strip_prefix(&h) {
        Some("") if !h.is_empty() => "~".into(),
        Some(rest) if rest.starts_with('/') && !h.is_empty() => format!("~{rest}"),
        _ => p.into(),
    }
}

/// `root/rel`, refused when it would leave the project or pass through a symlink.
/// The path itself does not have to exist.
pub fn inside(root: &Path, rel: &str) -> Result<PathBuf> {
    let mut p = root.to_path_buf();
    let mut any = false;
    for c in Path::new(rel).components() {
        match c {
            Component::CurDir => continue,
            Component::Normal(n) => p.push(n),
            _ => bail!("{rel}: path leaves the project"),
        }
        any = true;
        if p.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
            bail!("{rel}: path goes through a symbolic link");
        }
    }
    if !any {
        bail!("empty path");
    }
    Ok(p)
}

/// Replace a file atomically, keeping its permissions.
pub fn write_atomic(path: &Path, content: &str) -> Result<()> {
    let dir = path.parent().context("no parent directory")?;
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, content)?;
    if let Ok(m) = path.metadata() {
        let _ = std::fs::set_permissions(&tmp, m.permissions());
    }
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(())
}

pub fn wait_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while !done() {
        if start.elapsed() > limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    true
}

pub fn now() -> i64 {
    jiff::Timestamp::now().as_second()
}

pub fn today() -> String {
    jiff::ZonedDateTime::now().date().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_inside() {
        let d = tempfile::tempdir().unwrap();
        assert!(inside(d.path(), "a/b").is_ok());
        for bad in ["../x", "/etc/passwd", "a/../../x", "", "."] {
            assert!(inside(d.path(), bad).is_err(), "{bad}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc", d.path().join("l")).unwrap();
            assert!(inside(d.path(), "l/passwd").is_err());
            assert!(inside(d.path(), "l").is_err());
        }
    }
}
