use serde_json::{Value, json};
use std::{collections::HashMap, sync::Mutex};

struct ResidentMerge {
    sources: HashMap<String, (u64, Value)>,
    merged: Value,
    merge_revision: u64,
}

static RESIDENT_MERGE: Mutex<Option<ResidentMerge>> = Mutex::new(None);

pub fn apply(p: &Value) -> Result<Value, &'static str> {
    let mut guard = RESIDENT_MERGE.lock().map_err(|_| "model_invalid")?;
    let resident = guard.get_or_insert_with(|| ResidentMerge {
        sources: HashMap::new(),
        merged: Value::Null,
        merge_revision: 0,
    });
    let mut params = p.clone();
    let mut seen = Vec::new();
    if let Some(sources) = params["sources"].as_array_mut() {
        for source in sources.iter_mut() {
            let id = source["id"].as_str().ok_or("model_account_invalid")?.to_owned();
            let revision = source["messagesRevision"].as_u64().ok_or("model_invalid")?;
            if source["messages"].is_array() {
                resident
                    .sources
                    .insert(id.clone(), (revision, source["messages"].clone()));
            } else {
                let (known, messages) = resident.sources.get(&id).ok_or("model_source_unknown")?;
                if *known != revision {
                    return Err("model_source_unknown");
                }
                source["messages"] = messages.clone();
            }
            seen.push(id);
        }
    }
    resident.sources.retain(|id, _| seen.contains(id));
    let mut result = super::unified::apply(&params)?;
    if result["messages"] != resident.merged {
        resident.merged = result["messages"].clone();
        resident.merge_revision += 1;
    }
    result["mergeRevision"] = json!(resident.merge_revision);
    if p["mergeRevision"].as_u64() == Some(resident.merge_revision) {
        result
            .as_object_mut()
            .ok_or("model_invalid")?
            .remove("messages");
    }
    Ok(result)
}
