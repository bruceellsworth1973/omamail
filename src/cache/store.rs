use super::*;
const MAX_STORE: usize = 4 * 1024 * 1024;

pub(super) fn empty() -> Value {
    json!({"version":2,"account":"","profile":null,"labels":[],"queries":{},"session":null})
}

pub(super) fn normalize_store(value: &Value) -> Value {
    if !value.is_object() || value["version"].as_u64() != Some(2) {
        return empty();
    }
    let mut out = empty();
    out["account"] = json!(js_string(&value["account"]));
    for key in ["profile", "session"] {
        if value[key].is_object() {
            out[key] = value[key].clone();
        }
    }
    if value["labels"].is_array() {
        out["labels"] = value["labels"].clone();
    }
    if let Some(queries) = value["queries"].as_object() {
        let mut entries: Vec<_> = queries.iter().collect();
        entries.sort_by(|a, b| {
            b.1["at"]
                .as_f64()
                .unwrap_or(0.0)
                .total_cmp(&a.1["at"].as_f64().unwrap_or(0.0))
        });
        for (key, entry) in entries.into_iter().take(12) {
            let summaries = entry["summaries"].as_array().cloned().unwrap_or_default();
            let token = if summaries.len() > 100 {
                String::new()
            } else {
                js_string(&entry["nextPageToken"])
            };
            out["queries"][key] = json!({"summaries":summaries.into_iter().take(100).map(|mut row| { if row.is_object() { row["subjectDirection"] = json!(crate::message::direction::resolve_subject(row["subject"].as_str().unwrap_or(""), crate::message::direction::AUTO)); } row }).collect::<Vec<_>>(),"nextPageToken":token,"estimate":entry["estimate"].as_f64().unwrap_or(0.0).floor().max(0.0),"at":entry["at"].as_f64().unwrap_or(0.0)});
        }
    }
    out
}

pub(super) fn call_at(root: &Path, method: &str, params: &Value) -> Result<Value> {
    let calendar = method.starts_with("cache.calendar");
    let normalize: fn(&Value) -> Value = if calendar {
        normalize_calendar
    } else {
        normalize_store
    };
    let empty = || normalize(&Value::Null);
    let name = if calendar {
        let name = field(params, "name")?;
        if !matches!(name, "calendar" | "calendar-bar" | "calendar-reminders") {
            return Err("cache_invalid_input");
        }
        format!("{name}.json")
    } else {
        validate_params(params, false)?;
        format!("{}.json", account_name(field(params, "accountId")?)?)
    };
    let _lock = OPERATIONS.lock().map_err(|_| "cache_unavailable")?;
    if method == "cache.calendarPut" {
        return put_calendar_range(root, &name, params);
    }
    if method == "cache.calendarRead"
        && let Some(resident) = RESIDENT_CALENDAR_STORES
            .lock()
            .map_err(|_| "cache_unavailable")?
            .get(&dir_key(root, &name))
    {
        return Ok(resident.clone());
    }
    let writing = method == "cache.storePut";
    let value = normalize(&params["store"]);
    let bytes = if writing {
        let bytes = serde_json::to_vec(&value).map_err(|_| "cache_store_invalid")?;
        if bytes.len() > MAX_STORE {
            return Err("cache_store_too_large");
        }
        bytes
    } else {
        Vec::new()
    };
    let Some(dir) = directories(root, &["omamail"], writing)? else {
        return Ok(empty());
    };
    if !writing {
        return read_normalized(&dir, &name, normalize);
    }
    atomic_replace(&dir, &name, &bytes)?;
    Ok(json!({"stored":true}))
}

static RESIDENT_CALENDAR_STORES: std::sync::LazyLock<
    Mutex<std::collections::HashMap<PathBuf, Value>>,
> = std::sync::LazyLock::new(Mutex::default);

fn dir_key(root: &Path, name: &str) -> PathBuf {
    root.join("omamail").join(name)
}

fn read_normalized(dir: &File, name: &str, normalize: fn(&Value) -> Value) -> Result<Value> {
    let empty = normalize(&Value::Null);
    let Some(mut file) = regular(dir, name, false)? else {
        return Ok(empty);
    };
    if file.metadata().map_err(|_| "cache_unavailable")?.len() > MAX_STORE as u64 {
        return Ok(empty);
    }
    let mut bytes = Vec::new();
    (&mut file)
        .take(MAX_STORE as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "cache_unavailable")?;
    if bytes.len() > MAX_STORE {
        return Ok(empty);
    }
    Ok(serde_json::from_slice(&bytes)
        .map(|v| normalize(&v))
        .unwrap_or(empty))
}

fn bounded_scope(value: &Value) -> Result<String> {
    let scope = value.as_str().ok_or("cache_invalid_input")?;
    if scope.len() > 8192 || scope.chars().any(|c| c.is_control() && c != '\n') {
        return Err("cache_invalid_input");
    }
    Ok(scope.to_owned())
}

fn put_calendar_range(root: &Path, name: &str, params: &Value) -> Result<Value> {
    let scope = bounded_scope(&params["scope"])?;
    let start_ms = params["startMs"]
        .as_f64()
        .ok_or("cache_invalid_input")?
        .floor();
    let end_ms = params["endMs"]
        .as_f64()
        .ok_or("cache_invalid_input")?
        .floor();
    let fetched_at = params["at"].as_f64().ok_or("cache_invalid_input")?;
    let events = params["events"].as_array().ok_or("cache_invalid_input")?;
    let refreshed: Option<std::collections::HashSet<&str>> = match &params["refreshedSourceIds"] {
        Value::Null => None,
        Value::Array(ids) => Some(ids.iter().filter_map(Value::as_str).collect()),
        _ => return Err("cache_invalid_input"),
    };
    let dir = directories(root, &["omamail"], true)?.ok_or("cache_unavailable")?;
    let key = dir_key(root, name);
    let mut resident = RESIDENT_CALENDAR_STORES
        .lock()
        .map_err(|_| "cache_unavailable")?;
    let mut store = match resident.get(&key) {
        Some(known) => known.clone(),
        None => read_normalized(&dir, name, normalize_calendar)?,
    };
    let range_key = format!("{scope}\n{start_ms}:{end_ms}");
    let mut kept: Vec<Value> = events.clone();
    if let Some(refreshed) = &refreshed
        && let Some(old) = store["ranges"][&range_key]["events"].as_array()
    {
        kept.extend(
            old.iter()
                .filter(|event| !refreshed.contains(event["sourceId"].as_str().unwrap_or("")))
                .cloned(),
        );
    }
    kept.truncate(2500);
    store["ranges"][&range_key] = json!({
        "startMs": start_ms, "endMs": end_ms, "at": fetched_at, "events": kept,
    });
    let store = normalize_calendar(&store);
    let bytes = serde_json::to_vec(&store).map_err(|_| "cache_store_invalid")?;
    if bytes.len() > MAX_STORE {
        return Err("cache_store_too_large");
    }
    atomic_replace(&dir, name, &bytes)?;
    resident.insert(key, store);
    Ok(json!({"stored":true}))
}

fn normalize_calendar(value: &Value) -> Value {
    let mut out = json!({"version":3,"ranges":{}});
    if value["version"].as_u64() != Some(3) {
        return out;
    }
    if let Some(ranges) = value["ranges"].as_object() {
        let mut entries: Vec<_> = ranges.iter().collect();
        entries.sort_by(|a, b| {
            b.1["at"]
                .as_f64()
                .unwrap_or(0.0)
                .total_cmp(&a.1["at"].as_f64().unwrap_or(0.0))
        });
        for (key, entry) in entries.into_iter().take(8) {
            let mut entry = entry.clone();
            if !entry.is_object() {
                continue;
            }
            entry["events"] = json!(
                entry["events"]
                    .as_array()
                    .map(|v| v.iter().take(2500).cloned().collect::<Vec<_>>())
                    .unwrap_or_default()
            );
            out["ranges"][key] = entry;
        }
    }
    out
}
