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
    std::fs::metadata(path)
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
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
            eprintln!(
                "omamail: hooks: cannot read {}: {error}",
                directory.display()
            );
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
                        Ok(status) => {
                            eprintln!("omamail: hook {} {event}: {status}", hook.display())
                        }
                        Err(error) => {
                            eprintln!("omamail: hook {} {event}: {error}", hook.display())
                        }
                    }
                });
                started.push(path.display().to_string());
            }
            Err(error) => eprintln!(
                "omamail: hook {} {}: {error}",
                path.display(),
                request.event
            ),
        }
    }
    Ok(json!({"started": started}))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn hooks_are_the_executable_files_in_name_order() {
        let directory = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("omamail-hooks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        assert_eq!(hook_paths(&directory), Ok(Vec::new()));
        std::fs::create_dir(&directory).unwrap();
        for (name, mode) in [("20-bar", 0o755), ("10-sync", 0o700), ("notes.txt", 0o644)] {
            let path = directory.join(name);
            std::fs::write(&path, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        std::fs::create_dir(directory.join("30-folder")).unwrap();
        std::fs::set_permissions(
            directory.join("30-folder"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        assert_eq!(
            hook_paths(&directory).unwrap(),
            [directory.join("10-sync"), directory.join("20-bar")]
        );
        std::fs::remove_dir_all(&directory).unwrap();
    }

    #[tokio::test]
    async fn only_known_events_run_hooks() {
        for refused in [
            json!({"event":"mail-changed"}),
            json!({"event":"calendar-changed","extra":1}),
            json!({}),
        ] {
            assert_eq!(run(&refused).await, Err("invalid_params"), "{refused}");
        }
    }
}
