//! Manual emulator probe of Agent's stdin/stdout/stderr, try_wait and join pattern.
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
fn collect(mut r: impl Read, limit: usize) -> Vec<u8> {
    let mut out = vec![];
    let mut b = [0u8; 4096];
    while let Ok(n) = r.read(&mut b) {
        if n == 0 {
            break;
        }
        let keep = n.min(limit.saturating_sub(out.len()));
        out.extend_from_slice(&b[..keep]);
    }
    out
}
fn main() {
    let mut data = vec![];
    std::io::stdin()
        .take((violet_native_build::MAX_REQUEST + 1) as u64)
        .read_to_end(&mut data)
        .unwrap();
    let mut c = Command::new("/apps/native-tools/bin/native-build")
        .env_clear()
        .env("PATH", "/apps/native-tools/bin")
        .current_dir("/apps/native-tools")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let out = c.stdout.take().unwrap();
    let err = c.stderr.take().unwrap();
    let stdout = thread::spawn(move || collect(out, violet_native_build::MAX_ELF + 1026));
    let stderr = thread::spawn(move || collect(err, 32768));
    let sent = c.stdin.take().unwrap().write_all(&data);
    if sent.is_err() {
        let _ = c.kill();
    }
    let started = Instant::now();
    let status = loop {
        match c.try_wait() {
            Ok(Some(s)) => break Ok(s),
            Err(e) => break Err(e.to_string()),
            _ => {}
        }
        if started.elapsed() > Duration::from_secs(240) {
            let _ = c.kill();
            let _ = c.wait();
            break Err("timeout".into());
        }
        thread::sleep(Duration::from_millis(50));
    };
    if status.is_err() {
        let _ = c.kill();
        let _ = c.wait();
    }
    eprintln!("PIPE-CLIENT WAIT {:?} {:?}", status, started.elapsed());
    let out = stdout.join().unwrap_or_default();
    eprintln!("PIPE-CLIENT OUT JOIN {}", out.len());
    let errors = stderr.join().unwrap_or_default();
    eprintln!("PIPE-CLIENT ERR JOIN {}", errors.len());
    std::io::stderr().write_all(&errors).unwrap();
    std::io::stdout().write_all(&out).unwrap();
    std::process::exit(if status.is_ok_and(|s| s.success()) {
        0
    } else {
        1
    });
}
