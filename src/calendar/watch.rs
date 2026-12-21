use super::{client, discovery, execute, prepare, request_password};
use futures_util::future::join_all;
use quick_xml::{Reader, events::Event};
use reqwest::{Method, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{sync::broadcast, task::JoinHandle};

const CHANGE_PAGE_LIMIT: usize = 100;
const CHANGE_CHECK_DEADLINE: Duration = Duration::from_secs(60);
const GRAPH_DELTA_PAST_DAYS: i64 = 365;
const GRAPH_DELTA_FUTURE_DAYS: i64 = 730;
const SYNC_TOKEN_PROPFIND: &str = r#"<?xml version="1.0" encoding="utf-8"?><d:propfind xmlns:d="DAV:"><d:prop><d:sync-token/></d:prop></d:propfind>"#;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct WatchRequest {
    sources: Vec<Value>,
    #[serde(default)]
    accounts: Vec<String>,
    interval_sec: u64,
}

struct ChangeMarker {
    marker: String,
    changed: bool,
}

impl ChangeMarker {
    fn compared(previous: Option<String>, marker: String) -> Self {
        Self {
            changed: previous.is_some_and(|known| known != marker),
            marker,
        }
    }
}

pub struct CalendarWatch {
    gmail: Arc<crate::providers::gmail::Session>,
    notifications: broadcast::Sender<Value>,
    watcher: Mutex<Option<JoinHandle<()>>>,
}

impl CalendarWatch {
    pub fn new(gmail: Arc<crate::providers::gmail::Session>) -> Self {
        let (notifications, _) = broadcast::channel(64);
        Self {
            gmail,
            notifications,
            watcher: Mutex::new(None),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Value> {
        self.notifications.subscribe()
    }

    pub async fn call(&self, method: &str, params: &Value) -> Result<Value, &'static str> {
        match method {
            "calendar.watch" => {
                let request: WatchRequest =
                    serde_json::from_value(params.clone()).map_err(|_| "invalid_params")?;
                if !(5..=3600).contains(&request.interval_sec)
                    || request.sources.len() > 256
                    || request.accounts.len() > 64
                    || request.accounts.iter().any(|account| {
                        account.is_empty()
                            || account.len() > 1024
                            || account.chars().any(|c| c.is_control() || c.is_whitespace())
                    })
                {
                    return Err("invalid_params");
                }
                for source in &request.sources {
                    watched_source_id(source)?;
                    prepare(&listing_params(source))?;
                }
                let watching = request.sources.len();
                let watcher = tokio::spawn(watch_sources(
                    self.gmail.clone(),
                    request.sources,
                    request.accounts,
                    Duration::from_secs(request.interval_sec),
                    self.notifications.clone(),
                ));
                self.replace_watcher(Some(watcher)).await;
                Ok(json!({"watching": watching}))
            }
            "calendar.unwatch" => {
                if params.as_object().is_none_or(|fields| !fields.is_empty()) {
                    return Err("invalid_params");
                }
                self.replace_watcher(None).await;
                Ok(json!({"unwatched": true}))
            }
            _ => Err("unknown_method"),
        }
    }

    async fn replace_watcher(&self, next: Option<JoinHandle<()>>) {
        let previous = std::mem::replace(
            &mut *self.watcher.lock().unwrap_or_else(|e| e.into_inner()),
            next,
        );
        if let Some(task) = previous {
            task.abort();
            let _ = task.await;
        }
    }

    pub async fn shutdown(&self) {
        self.replace_watcher(None).await;
    }
}

impl Drop for CalendarWatch {
    fn drop(&mut self) {
        if let Ok(mut watcher) = self.watcher.lock()
            && let Some(task) = watcher.take()
        {
            task.abort();
        }
    }
}

fn watched_source_id(source: &Value) -> Result<&str, &'static str> {
    let id = source["id"].as_str().ok_or("invalid_params")?;
    if id.is_empty() || id.len() > 8192 || id.chars().any(char::is_control) {
        return Err("invalid_params");
    }
    if !matches!(
        source["kind"].as_str(),
        Some("google" | "microsoft" | "caldav" | "icloud")
    ) {
        return Err("calendar_provider_unsupported");
    }
    Ok(id)
}

fn listing_params(source: &Value) -> Value {
    json!({
        "source": source,
        "operation": "list",
        "start": "1970-01-01T00:00:00Z",
        "end": "1970-01-02T00:00:00Z",
    })
}

async fn watch_sources(
    gmail: Arc<crate::providers::gmail::Session>,
    sources: Vec<Value>,
    accounts: Vec<String>,
    interval: Duration,
    notifications: broadcast::Sender<Value>,
) {
    let mut markers: HashMap<String, String> = HashMap::with_capacity(sources.len());
    let mut reported_failures: HashMap<String, &'static str> = HashMap::new();
    let mut calendar_sets: HashMap<String, String> = HashMap::with_capacity(accounts.len());
    let mut reported_list_failures: HashMap<String, &'static str> = HashMap::new();
    loop {
        let listings = join_all(accounts.iter().map(|account| {
            let gmail = gmail.clone();
            async move {
                let outcome = tokio::time::timeout(
                    CHANGE_CHECK_DEADLINE,
                    account_calendar_set(&gmail, account),
                )
                .await
                .unwrap_or(Err("calendar_timeout"));
                (account.clone(), outcome)
            }
        }))
        .await;
        let mut changed_accounts = Vec::new();
        for (account, outcome) in listings {
            match outcome {
                Ok(set) => {
                    reported_list_failures.remove(&account);
                    if calendar_sets
                        .insert(account.clone(), set.clone())
                        .is_some_and(|known| known != set)
                    {
                        changed_accounts.push(account);
                    }
                }
                Err(code) => {
                    if reported_list_failures.insert(account.clone(), code) != Some(code) {
                        eprintln!("omamail: calendar list check for {account} failed: {code}");
                    }
                }
            }
        }
        if !changed_accounts.is_empty() {
            let _ = notifications.send(json!({
                "jsonrpc": "2.0",
                "method": "calendar.listChanged",
                "params": {"accountIds": changed_accounts},
            }));
        }
        let outcomes = join_all(sources.iter().map(|source| {
            let source_id = source["id"].as_str().unwrap_or("").to_owned();
            let previous = markers.get(&source_id).cloned();
            let gmail = gmail.clone();
            async move {
                let outcome = tokio::time::timeout(
                    CHANGE_CHECK_DEADLINE,
                    source_changes(&gmail, source, previous),
                )
                .await
                .unwrap_or(Err("calendar_timeout"));
                (source_id, outcome)
            }
        }))
        .await;
        let (changed_sources, new_failures) =
            record_source_outcomes(&mut markers, &mut reported_failures, outcomes);
        if !changed_sources.is_empty() {
            let _ = notifications.send(json!({
                "jsonrpc": "2.0",
                "method": "calendar.changed",
                "params": {"sources": changed_sources},
            }));
        }
        if !new_failures.is_empty() {
            let _ = notifications.send(json!({
                "jsonrpc": "2.0",
                "method": "calendar.watchFailed",
                "params": {"failures": new_failures},
            }));
        }
        tokio::time::sleep(interval).await;
    }
}

fn record_source_outcomes(
    markers: &mut HashMap<String, String>,
    reported_failures: &mut HashMap<String, &'static str>,
    outcomes: Vec<(String, Result<ChangeMarker, &'static str>)>,
) -> (Vec<String>, Vec<Value>) {
    let mut changed_sources = Vec::new();
    let mut new_failures = Vec::new();
    for (source_id, outcome) in outcomes {
        match outcome {
            Ok(found) => {
                if found.changed {
                    changed_sources.push(source_id.clone());
                }
                reported_failures.remove(&source_id);
                markers.insert(source_id, found.marker);
            }
            Err("calendar_sync_expired") => {
                reported_failures.remove(&source_id);
                markers.remove(&source_id);
                changed_sources.push(source_id);
            }
            Err(code) => {
                if reported_failures.insert(source_id.clone(), code) != Some(code) {
                    new_failures.push(json!({"sourceId": source_id, "error": code}));
                }
            }
        }
    }
    (changed_sources, new_failures)
}

async fn account_calendar_set(
    gmail: &crate::providers::gmail::Session,
    account: &str,
) -> Result<String, &'static str> {
    let listing = if account.contains('@') && !account.contains(':') {
        super::discover_google(account, &gmail.access_token(account).await?).await?
    } else {
        super::discover(&json!({"accountId": account})).await?
    };
    let mut ids: Vec<&str> = listing["calendars"]
        .as_array()
        .ok_or("calendar_invalid_response")?
        .iter()
        .filter_map(|calendar| calendar["sourceId"].as_str())
        .collect();
    ids.sort_unstable();
    Ok(ids.join("\n"))
}

async fn source_changes(
    gmail: &crate::providers::gmail::Session,
    source: &Value,
    previous: Option<String>,
) -> Result<ChangeMarker, &'static str> {
    let account = source["accountId"].as_str().unwrap_or("");
    match source["kind"].as_str() {
        Some("google") => {
            google_changes(source, &gmail.access_token(account).await?, previous).await
        }
        Some("microsoft") => {
            graph_changes(source, &crate::auth::graph_token(account).await?, previous).await
        }
        _ => dav_changes(source, previous).await,
    }
}

fn bounded_marker(value: &Value) -> Option<String> {
    value
        .as_str()
        .filter(|text| {
            !text.is_empty() && text.len() <= 8192 && !text.chars().any(char::is_control)
        })
        .map(str::to_owned)
}

fn response_document(answer: &Value) -> Result<Value, &'static str> {
    serde_json::from_str(answer["body"].as_str().unwrap_or(""))
        .map_err(|_| "calendar_invalid_response")
}

async fn google_changes(
    source: &Value,
    token: &str,
    previous: Option<String>,
) -> Result<ChangeMarker, &'static str> {
    let mut request = prepare(&listing_params(source))?;
    request.operation = "changes".into();
    request.url.set_query(None);
    request.url.query_pairs_mut().extend_pairs([
        ("maxResults", "1"),
        ("showDeleted", "true"),
        ("fields", "updated"),
    ]);
    let collection = response_document(&execute(client()?, request, Some(token), None).await?)?;
    let marker = bounded_marker(&collection["updated"]).ok_or("calendar_invalid_response")?;
    Ok(ChangeMarker::compared(previous, marker))
}

fn graph_delta_link(raw: &str) -> Result<Url, &'static str> {
    let url = Url::parse(raw).map_err(|_| "calendar_invalid_response")?;
    if url.scheme() != "https" || url.host_str() != Some("graph.microsoft.com") {
        return Err("calendar_origin_refused");
    }
    Ok(url)
}

async fn graph_changes(
    source: &Value,
    token: &str,
    previous: Option<String>,
) -> Result<ChangeMarker, &'static str> {
    let listing = prepare(&listing_params(source))?;
    let mut url = match &previous {
        Some(link) => graph_delta_link(link)?,
        None => {
            let now = chrono::Utc::now();
            let mut url = listing.url.clone();
            url.set_query(None);
            url.path_segments_mut()
                .map_err(|_| "calendar_invalid_url")?
                .push("delta");
            url.query_pairs_mut().extend_pairs([
                (
                    "startDateTime",
                    (now - chrono::Duration::days(GRAPH_DELTA_PAST_DAYS))
                        .format("%Y-%m-%dT00:00:00Z")
                        .to_string(),
                ),
                (
                    "endDateTime",
                    (now + chrono::Duration::days(GRAPH_DELTA_FUTURE_DAYS))
                        .format("%Y-%m-%dT00:00:00Z")
                        .to_string(),
                ),
            ]);
            url
        }
    };
    let mut changed = false;
    for _ in 0..CHANGE_PAGE_LIMIT {
        let mut request = listing.clone();
        request.operation = "changes".into();
        request.url = url;
        let page = response_document(&execute(client()?, request, Some(token), None).await?)?;
        if previous.is_some()
            && page["value"]
                .as_array()
                .is_some_and(|items| !items.is_empty())
        {
            changed = true;
        }
        if let Some(next) = bounded_marker(&page["@odata.nextLink"]) {
            url = graph_delta_link(&next)?;
            continue;
        }
        let marker =
            bounded_marker(&page["@odata.deltaLink"]).ok_or("calendar_invalid_response")?;
        graph_delta_link(&marker)?;
        return Ok(ChangeMarker { marker, changed });
    }
    Err("calendar_too_many_pages")
}

async fn dav_changes(
    source: &Value,
    previous: Option<String>,
) -> Result<ChangeMarker, &'static str> {
    let mut request = prepare(&listing_params(source))?;
    let password = request_password(&mut request, crate::credentials::get).await?;
    request.operation = "changes".into();
    request.method = Method::from_bytes(b"PROPFIND").map_err(|_| "calendar_invalid_operation")?;
    request.body = SYNC_TOKEN_PROPFIND.into();
    let password_text = password
        .as_ref()
        .map(|secret| secret.text())
        .transpose()
        .map_err(|_| "calendar_password_invalid")?;
    let answer = execute(client()?, request, None, password_text).await?;
    let marker = collection_sync_token(answer["body"].as_str().unwrap_or(""))?;
    Ok(ChangeMarker::compared(previous, marker))
}

fn collection_sync_token(xml: &str) -> Result<String, &'static str> {
    let mut reader = Reader::from_str(xml);
    let mut inside_sync_token = false;
    let mut token = String::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) => {
                inside_sync_token = discovery::local_name(element.name().as_ref()) == b"sync-token";
                token.clear();
            }
            Ok(Event::Text(text)) if inside_sync_token => {
                token.push_str(&text.decode().map_err(|_| "calendar_invalid_response")?);
            }
            Ok(Event::CData(text)) if inside_sync_token => {
                token.push_str(&text.decode().map_err(|_| "calendar_invalid_response")?);
            }
            Ok(Event::GeneralRef(reference)) if inside_sync_token => {
                discovery::append_reference(&mut token, &reference)?;
            }
            Ok(Event::End(_)) if inside_sync_token => {
                let trimmed = token.trim();
                if trimmed.is_empty() || trimmed.len() > 8192 {
                    return Err("calendar_sync_token_missing");
                }
                return Ok(trimmed.to_owned());
            }
            Ok(Event::Eof) => return Err("calendar_sync_token_missing"),
            Err(_) => return Err("calendar_invalid_response"),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dav_marker_is_the_collection_sync_token() {
        let multistatus = r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:"><d:response><d:href>/cal/</d:href><d:propstat><d:prop><d:sync-token>
            http://example.org/ns/sync/12&amp;34</d:sync-token></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response></d:multistatus>"#;
        assert_eq!(
            collection_sync_token(multistatus).unwrap(),
            "http://example.org/ns/sync/12&34"
        );
        let cdata = r#"<multistatus xmlns="DAV:"><response><propstat><prop><sync-token><![CDATA[token-7]]></sync-token></prop></propstat></response></multistatus>"#;
        assert_eq!(collection_sync_token(cdata).unwrap(), "token-7");
        for missing in [
            r#"<d:multistatus xmlns:d="DAV:"><d:response><d:propstat><d:prop/></d:propstat></d:response></d:multistatus>"#,
            r#"<d:multistatus xmlns:d="DAV:"><d:sync-token>   </d:sync-token></d:multistatus>"#,
        ] {
            assert_eq!(
                collection_sync_token(missing),
                Err("calendar_sync_token_missing")
            );
        }
        assert_eq!(
            collection_sync_token("<d:sync-token>open"),
            Err("calendar_sync_token_missing")
        );
    }

    #[test]
    fn graph_delta_links_are_followed_only_on_graph() {
        assert!(
            graph_delta_link(
                "https://graph.microsoft.com/v1.0/me/calendars/a/events/delta?$deltatoken=x"
            )
            .is_ok()
        );
        for refused in [
            "http://graph.microsoft.com/v1.0/me/events/delta",
            "https://graph.microsoft.com.example.org/delta",
            "https://evil.example/v1.0/me/events/delta",
        ] {
            assert_eq!(
                graph_delta_link(refused),
                Err("calendar_origin_refused"),
                "{refused}"
            );
        }
        assert_eq!(
            graph_delta_link("not a url"),
            Err("calendar_invalid_response")
        );
    }

    #[test]
    fn markers_are_bounded_text() {
        assert_eq!(
            bounded_marker(&json!("2026-12-21T10:00:00.000Z")).as_deref(),
            Some("2026-12-21T10:00:00.000Z")
        );
        for refused in [
            json!(""),
            json!("a\nb"),
            json!("x".repeat(8193)),
            json!(7),
            Value::Null,
        ] {
            assert_eq!(bounded_marker(&refused), None);
        }
    }

    #[test]
    fn a_moved_marker_or_expired_sync_is_a_change_and_failures_are_reported_once() {
        let mut markers = HashMap::new();
        let mut reported = HashMap::new();
        let first = ChangeMarker::compared(None, "m1".into());
        assert!(!first.changed);
        let (changed, failures) = record_source_outcomes(
            &mut markers,
            &mut reported,
            vec![
                ("google".into(), Ok(first)),
                ("dav".into(), Ok(ChangeMarker::compared(None, "t1".into()))),
            ],
        );
        assert!(changed.is_empty() && failures.is_empty());
        assert_eq!(markers["google"], "m1");

        let same = ChangeMarker::compared(markers.get("google").cloned(), "m1".into());
        let moved = ChangeMarker::compared(markers.get("dav").cloned(), "t2".into());
        let (changed, failures) = record_source_outcomes(
            &mut markers,
            &mut reported,
            vec![
                ("google".into(), Ok(same)),
                ("dav".into(), Ok(moved)),
                ("graph".into(), Err("calendar_auth_refused")),
            ],
        );
        assert_eq!(changed, ["dav"]);
        assert_eq!(
            failures,
            [json!({"sourceId":"graph","error":"calendar_auth_refused"})]
        );
        assert_eq!(markers["dav"], "t2");

        let (changed, failures) = record_source_outcomes(
            &mut markers,
            &mut reported,
            vec![
                ("graph".into(), Err("calendar_auth_refused")),
                ("dav".into(), Err("calendar_sync_expired")),
            ],
        );
        assert_eq!(changed, ["dav"]);
        assert!(failures.is_empty());
        assert!(!markers.contains_key("dav"));

        let (_, failures) = record_source_outcomes(
            &mut markers,
            &mut reported,
            vec![("graph".into(), Err("calendar_timeout"))],
        );
        assert_eq!(
            failures,
            [json!({"sourceId":"graph","error":"calendar_timeout"})]
        );
        let (_, failures) = record_source_outcomes(
            &mut markers,
            &mut reported,
            vec![(
                "graph".into(),
                Ok(ChangeMarker::compared(None, "d1".into())),
            )],
        );
        assert!(failures.is_empty());
        let (_, failures) = record_source_outcomes(
            &mut markers,
            &mut reported,
            vec![("graph".into(), Err("calendar_timeout"))],
        );
        assert_eq!(
            failures.len(),
            1,
            "a failure after a recovery is reported again"
        );
    }

    #[tokio::test]
    async fn watch_requests_are_validated_and_unwatch_stops_the_watcher() {
        let watch = CalendarWatch::new(Arc::new(crate::providers::gmail::Session::default()));
        for invalid in [
            json!({"sources":[],"intervalSec":4}),
            json!({"sources":[],"intervalSec":3601}),
            json!({"sources":[],"intervalSec":10,"accounts":[""]}),
            json!({"sources":[],"intervalSec":10,"accounts":["a b@example.org"]}),
            json!({"sources":[],"intervalSec":10,"extra":true}),
            json!({"sources":[{"kind":"google"}],"intervalSec":10}),
        ] {
            assert_eq!(
                watch.call("calendar.watch", &invalid).await,
                Err("invalid_params"),
                "{invalid}"
            );
        }
        assert_eq!(
            watch
                .call(
                    "calendar.watch",
                    &json!({"sources":[{"id":"feed","kind":"ics"}],"intervalSec":10})
                )
                .await,
            Err("calendar_provider_unsupported")
        );
        assert!(watch.watcher.lock().unwrap().is_none());
        assert_eq!(
            watch
                .call("calendar.watch", &json!({"sources":[],"intervalSec":10}))
                .await,
            Ok(json!({"watching":0}))
        );
        assert!(
            watch
                .watcher
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|task| !task.is_finished())
        );
        assert_eq!(
            watch.call("calendar.unwatch", &json!({"now":true})).await,
            Err("invalid_params")
        );
        assert_eq!(
            watch.call("calendar.unwatch", &json!({})).await,
            Ok(json!({"unwatched":true}))
        );
        assert!(watch.watcher.lock().unwrap().is_none());
    }
}
