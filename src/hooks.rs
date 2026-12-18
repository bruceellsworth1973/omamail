use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const HOOK_EVENTS: &[&str] = &["calendar-changed"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HookRunRequest {
    event: String,
}

fn hooks_directory() -> Result<PathBuf, &'static str> {
    Ok(crate::platform::dirs::AppDirs::discover()?
        .config_directory()
        .join("hooks"))
}

#[cfg(unix)]
fn runnable_hook(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn runnable_hook(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
}

fn hook_paths(directory: &Path) -> Result<Vec<PathBuf>, &'static str> {
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            eprintln!("omamail: hooks: cannot read {}: {error}", directory.display());
            return Err("hooks_unreadable");
        }
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| runnable_hook(path))
        .collect();
    paths.sort();
    Ok(paths)
}

pub async fn run(params: &Value) -> Result<Value, &'static str> {
    let request: HookRunRequest =
        serde_json::from_value(params.clone()).map_err(|_| "invalid_params")?;
    if !HOOK_EVENTS.contains(&request.event.as_str()) {
        return Err("invalid_params");
    }
    let directory = hooks_directory()?;
    let paths = tokio::task::spawn_blocking(move || hook_paths(&directory))
        .await
        .map_err(|_| "worker_failed")??;
    let mut started = Vec::with_capacity(paths.len());
    for path in paths {
        let spawned = tokio::process::Command::new(&path)
            .arg(&request.event)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .kill_on_drop(false)
            .spawn();
        match spawned {
            Ok(mut child) => {
                let event = request.event.clone();
                let hook = path.clone();
                tokio::spawn(async move {
                    match child.wait().await {
                        Ok(status) if status.success() => {}
                        Ok(status) => eprintln!("omamail: hook {} {event}: {status}", hook.display()),
                        Err(error) => eprintln!("omamail: hook {} {event}: {error}", hook.display()),
                    }
                });
                started.push(path.display().to_string());
            }
            Err(error) => eprintln!("omamail: hook {} {}: {error}", path.display(), request.event),
        }
    }
    Ok(json!({"started": started}))
}
