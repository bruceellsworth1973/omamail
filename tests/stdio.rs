use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

struct Sandbox(std::path::PathBuf);
impl Sandbox {
    fn new() -> Self {
        static SERIAL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "omamail-stdio-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).unwrap();
        for scratch in ["state", "data", "runtime"] {
            std::fs::create_dir(path.join(scratch)).unwrap();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path.join("runtime"), std::fs::Permissions::from_mode(0o700))
                .unwrap();
        }
        Self(path)
    }
    fn spawn(&self) -> Child {
        // Darwin creates pipes and sets FD_CLOEXEC in separate syscalls. A
        // concurrent spawn can inherit another test's still-unmarked pipe,
        // keeping its output readable after that test closes the reader.
        // Serialize only creation; the backend processes still run in parallel.
        #[cfg(target_os = "macos")]
        static SPAWN: std::sync::Mutex<()> = std::sync::Mutex::new(());
        #[cfg(target_os = "macos")]
        let _spawn = SPAWN.lock().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_omamail"));
        command
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_CACHE_HOME", self.0.join("cache"))
            .env("XDG_STATE_HOME", self.0.join("state"))
            .env("XDG_DATA_HOME", self.0.join("data"))
            .env("XDG_RUNTIME_DIR", self.0.join("runtime"))
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn fragmented_input_and_bytes_before_eof_are_preserved() {
    let sandbox = Sandbox::new();
    let mut child = sandbox.spawn();
    let mut input = child.stdin.take().unwrap();
    input.write_all(b"{\"jsonrpc\":\"2.0\",").unwrap();
    std::thread::sleep(Duration::from_millis(20));
    input
        .write_all(b"\"id\":\"fragment\",\"method\":\"system.info\"}\n")
        .unwrap();
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let reply: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reply["id"], "fragment");
    assert_eq!(reply["result"]["name"], "omamail");
}

#[test]
fn broken_output_stops_backend_while_input_remains_open() {
    broken_output_stops_backend(1);
}

#[test]
fn broken_output_stops_backend_with_queued_requests() {
    // Exceed both bounded channels while keeping stdin open. The writer must
    // release its response receiver so dispatch and input backpressure unwind.
    broken_output_stops_backend(64);
}

fn broken_output_stops_backend(requests: usize) {
    let sandbox = Sandbox::new();
    let mut child = sandbox.spawn();
    let mut input = child.stdin.take().unwrap();
    drop(child.stdout.take().unwrap());
    input
        .write_all(
            b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"system.info\"}\n"
                .repeat(requests)
                .as_slice(),
        )
        .unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(!status.success());
            break;
        }
        if std::time::Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("backend must stop after output fails without waiting for stdin EOF");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(input);
}

#[test]
fn backend_replies_before_eof_and_drains_requests_before_quit() {
    let sandbox = Sandbox::new();
    let mut child = sandbox.spawn();
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let (sender, receiver) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(output).lines() {
            if sender.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    writeln!(
        input,
        "{{\"jsonrpc\":\"2.0\",\"id\":\"first\",\"method\":\"system.info\"}}"
    )
    .unwrap();
    let response = receiver.recv_timeout(Duration::from_secs(5));
    if response.is_err() {
        let _ = child.kill();
        let _ = child.wait();
        panic!("backend must flush a response while stdin remains open");
    }
    let response: serde_json::Value = serde_json::from_str(&response.unwrap()).unwrap();
    assert_eq!(response["id"], "first");
    for id in 0..40 {
        writeln!(
            input,
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"system.info\"}}"
        )
        .unwrap();
    }
    writeln!(
        input,
        "{{\"jsonrpc\":\"2.0\",\"id\":\"quit\",\"method\":\"system.quit\"}}"
    )
    .unwrap();
    let mut ids = std::collections::HashSet::new();
    for _ in 0..40 {
        let line = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        let response: serde_json::Value = serde_json::from_str(&line).unwrap();
        assert!(ids.insert(response["id"].as_u64().unwrap()));
    }
    let line = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
    let response: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["id"], "quit");
    drop(input);
    assert!(child.wait().unwrap().success());
    reader.join().unwrap();
}

#[cfg(unix)]
#[test]
fn hooks_run_starts_every_executable_hook_with_the_event_name() {
    use std::os::unix::fs::PermissionsExt;
    let sandbox = Sandbox::new();
    let hooks = sandbox.0.join("config/omamail/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    for name in ["10-first", "20-second"] {
        let hook = hooks.join(name);
        std::fs::write(
            &hook,
            format!(
                "#!/bin/sh\nprintf '%s' \"$1\" > \"{marker}.part\" && mv \"{marker}.part\" \"{marker}.ran\"\n",
                marker = sandbox.0.join(name).display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    std::fs::write(hooks.join("30-not-executable"), "#!/bin/sh\n").unwrap();
    let mut child = sandbox.spawn();
    let mut input = child.stdin.take().unwrap();
    writeln!(
        input,
        "{{\"jsonrpc\":\"2.0\",\"id\":\"hooks\",\"method\":\"hooks.run\",\"params\":{{\"event\":\"calendar-changed\"}}}}"
    )
    .unwrap();
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let reply: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        reply["result"]["started"],
        serde_json::json!([
            hooks.join("10-first").display().to_string(),
            hooks.join("20-second").display().to_string()
        ])
    );
    for name in ["10-first", "20-second"] {
        let marker = sandbox.0.join(format!("{name}.ran"));
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !marker.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            std::fs::read_to_string(&marker).unwrap(),
            "calendar-changed"
        );
    }
}
