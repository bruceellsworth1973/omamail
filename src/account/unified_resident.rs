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
            let id = source["id"]
                .as_str()
                .ok_or("model_account_invalid")?
                .to_owned();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: &str, date: i64) -> Value {
        json!({"id":id,"threadId":"","date":date,"subject":id,"labelIds":["INBOX"]})
    }

    fn merged_ids(result: &Value) -> Vec<String> {
        result["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn unchanged_lists_stay_resident_and_an_unchanged_merge_sends_no_rows() {
        let first = apply(&json!({"sources":[
            {"id":"a@example.org","messagesRevision":1,"messages":[message("1",30),message("2",10)]},
            {"id":"b@example.org","messagesRevision":4,"messages":[message("1",20)]}
        ]}))
        .unwrap();
        let ids = merged_ids(&first);
        assert_eq!(ids.len(), 3);
        assert!(ids[0].starts_with("a@example.org") && ids[0].ends_with('1'));
        assert!(ids[1].starts_with("b@example.org"));
        assert!(ids[2].starts_with("a@example.org") && ids[2].ends_with('2'));
        let revision = first["mergeRevision"].as_u64().unwrap();

        let resent = apply(&json!({"mergeRevision":revision,"sources":[
            {"id":"a@example.org","messagesRevision":1},
            {"id":"b@example.org","messagesRevision":4}
        ]}))
        .unwrap();
        assert_eq!(resent["mergeRevision"], revision);
        assert!(resent.get("messages").is_none());

        let changed = apply(&json!({"mergeRevision":revision,"sources":[
            {"id":"a@example.org","messagesRevision":1},
            {"id":"b@example.org","messagesRevision":5,"messages":[message("1",20),message("3",40)]}
        ]}))
        .unwrap();
        assert_eq!(changed["mergeRevision"], revision + 1);
        let changed_ids = merged_ids(&changed);
        assert_eq!(changed_ids.len(), 4);
        assert!(changed_ids[0].starts_with("b@example.org") && changed_ids[0].ends_with('3'));

        assert_eq!(
            apply(&json!({"sources":[{"id":"b@example.org","messagesRevision":4}]})),
            Err("model_source_unknown")
        );
        assert_eq!(
            apply(&json!({"sources":[{"id":"c@example.org","messagesRevision":1}]})),
            Err("model_source_unknown")
        );

        let dropped = apply(&json!({"sources":[
            {"id":"a@example.org","messagesRevision":1}
        ]}))
        .unwrap();
        assert_eq!(merged_ids(&dropped).len(), 2);
        assert_eq!(
            apply(&json!({"sources":[{"id":"b@example.org","messagesRevision":5}]})),
            Err("model_source_unknown")
        );
    }
}
