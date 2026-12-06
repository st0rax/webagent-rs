//! Git / eval helpers shared by benchmark (extracted from autoresearch, T-1048).
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn eval_command(cmd: &str) -> std::process::Command {
    #[cfg(windows)]
    {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", cmd]);
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = std::process::Command::new("sh");
        c.args(["-c", cmd]);
        c
    }
}

fn kill_eval_tree(child: &mut std::process::Child) {
    let _ = child.kill();
    let _ = child.wait();
}

pub fn run_eval_with_timeout(
    cmd: &str,
    workdir: &Path,
    timeout_secs: u64,
) -> Result<(Option<i32>, String), String> {
    let mut command = eval_command(cmd);
    command
        .current_dir(workdir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("eval_cmd konnte nicht gestartet werden: {e}"))?;

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "eval_cmd: stdout-Pipe fehlt".to_string())?;
    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| "eval_cmd: stderr-Pipe fehlt".to_string())?;
    let stdout_reader = std::thread::spawn(move || {
        let mut buf = String::new();
        let _ = stdout.read_to_string(&mut buf);
        buf
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut buf = String::new();
        let _ = stderr.read_to_string(&mut buf);
        buf
    });

    let start = Instant::now();
    let limit = Duration::from_secs(timeout_secs.max(1));
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if start.elapsed() >= limit {
                    kill_eval_tree(&mut child);
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    return Err(format!("eval_cmd timeout nach {}s", limit.as_secs()));
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(e) => {
                kill_eval_tree(&mut child);
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(format!("eval_cmd wait fehlgeschlagen: {e}"));
            }
        }
    };
    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();
    let output = match (stderr.trim().is_empty(), stdout.trim().is_empty()) {
        (true, _) => stdout,
        (_, true) => stderr,
        (false, false) => format!("{stderr}\n{stdout}"),
    };
    Ok((status.code(), output))
}

fn run_git(workdir: &Path, args: &[&str]) -> Result<std::process::Output, String> {
    std::process::Command::new("git")
        .args(args)
        .current_dir(workdir)
        .output()
        .map_err(|e| format!("git {}: {e}", args.join(" ")))
}

fn git_ok(workdir: &Path, args: &[&str]) -> Result<String, String> {
    let out = run_git(workdir, args)?;
    if !out.status.success() {
        return Err(format!(
            "git {} fehlgeschlagen: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn git_status_clean(workdir: &Path) -> Result<bool, String> {
    Ok(git_ok(workdir, &["status", "--porcelain"])?.is_empty())
}

pub fn guard_clean_tree(workdir: &Path) -> Result<(), String> {
    if git_status_clean(workdir)? {
        return Ok(());
    }
    if std::env::var("WEBAGENT_ALLOW_DIRTY").ok().as_deref() == Some("1") {
        webagent_core::bench_events::eprint_line(&format!(
            "[guard] WARN: Working Tree in {} ist nicht sauber, aber WEBAGENT_ALLOW_DIRTY=1 — weiter mit uncommittetem Stand.",
            workdir.display()
        ));
        return Ok(());
    }
    Err(format!(
        "Working Tree in {} ist nicht sauber — bitte committen, stashen oder WEBAGENT_ALLOW_DIRTY=1 setzen.",
        workdir.display()
    ))
}

pub fn git_head_sha(workdir: &Path) -> Result<String, String> {
    git_ok(workdir, &["rev-parse", "HEAD"])
}

pub fn git_reset_hard(workdir: &Path, sha: &str) -> Result<(), String> {
    git_ok(workdir, &["reset", "--hard", sha]).map(|_| ())
}

pub fn git_repo_root(start: &Path) -> Result<PathBuf, String> {
    git_ok(start, &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
}
