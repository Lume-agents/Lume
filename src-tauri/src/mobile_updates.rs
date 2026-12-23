//! What a phone already has, so each update carries only what changed since the one before.
//!
//! A snapshot holds every conversation and weighs hundreds of kilobytes. Sent whole at each step of an agent it
//! fills the phone's connection, and through the Relay it goes past what the Relay accepts, which closes it.
//! A phone that asks for patches gets one snapshot when its stream opens and patches from then on.

use std::{
    collections::{hash_map::DefaultHasher, HashMap, HashSet},
    hash::{Hash, Hasher},
};

use serde::Serialize;
use serde_json::{Map, Value};

use crate::{
    domain::{AgentSession, SessionResult},
    protocol::{HubEvent, HubEventEnvelope, HubSnapshot, HubStreamMessage},
};

/// The lists of a session that are sent item by item.
const LISTS: [&str; 2] = ["activities", "results"];
/// A result is saved close to its message, not at the same instant.
const RESULT_MARGIN_MS: i64 = 60_000;

/// The changes that turn the snapshot of the stream message `base` into the current one.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotPatch {
    pub base: u64,
    pub fields: Map<String, Value>,
    /// Every session, in order. One that is not here is gone.
    pub session_ids: Vec<String>,
    pub sessions: Vec<SessionPatch>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionPatch {
    pub id: String,
    pub fields: Map<String, Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub lists: HashMap<&'static str, ListPatch>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct ListPatch {
    /// Every item, in order; absent when the same items are in the same order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ids: Option<Vec<String>>,
    pub items: Vec<Value>,
}

/// A stream's side of the conversation: whether the phone takes patches, and what it has.
#[derive(Default)]
pub(crate) struct PhoneFeed {
    patches: bool,
    view: SnapshotView,
}

/// Fingerprints of the last snapshot a phone was sent.
#[derive(Default)]
pub(crate) struct SnapshotView {
    sequence: u64,
    fields: HashMap<String, u64>,
    session_ids: Vec<String>,
    sessions: HashMap<String, SessionView>,
}

#[derive(Default)]
struct SessionView {
    fields: HashMap<String, u64>,
    lists: HashMap<&'static str, ListView>,
}

struct ListView {
    ids: Vec<String>,
    items: HashMap<String, u64>,
}

impl PhoneFeed {
    pub(crate) fn new(patches: bool) -> Self {
        Self { patches, view: SnapshotView::default() }
    }

    /// Notes the snapshot sent as the stream message `sequence`.
    pub(crate) fn start(&mut self, snapshot: &HubSnapshot, sequence: u64) -> Result<(), String> {
        if self.patches {
            self.view = SnapshotView::new(&to_value(snapshot)?, sequence);
        }
        Ok(())
    }

    /// The message that brings the phone up to `snapshot`, sent as the stream message `sequence`, and what the phone
    /// has once it arrives (for [`PhoneFeed::sent`]). None when the phone has it all.
    pub(crate) fn update(
        &self,
        events: Vec<HubEventEnvelope>,
        snapshot: &HubSnapshot,
        sequence: u64,
    ) -> Result<Option<(HubStreamMessage, SnapshotView)>, String> {
        if !self.patches {
            let snapshot = snapshot.clone();
            return Ok(Some((HubStreamMessage::Update { events, snapshot }, SnapshotView::default())));
        }
        let next = to_value(snapshot)?;
        let patch = self.view.patch(&next);
        let only_changes = events
            .iter()
            .all(|event| matches!(event.event, HubEvent::SessionsChanged | HubEvent::WorkflowsChanged));
        let same = patch.sessions.is_empty()
            && patch.session_ids == self.view.session_ids
            && patch.fields.keys().all(|field| field == "generatedAt");
        if only_changes && same {
            return Ok(None);
        }
        Ok(Some((HubStreamMessage::Patch { events, patch }, SnapshotView::new(&next, sequence))))
    }

    /// Notes that the message of [`PhoneFeed::update`] was sent.
    pub(crate) fn sent(&mut self, view: SnapshotView) {
        self.view = view;
    }
}

impl SnapshotView {
    fn new(snapshot: &Value, sequence: u64) -> Self {
        let sessions = sessions_of(snapshot);
        Self {
            sequence,
            fields: fingerprints(snapshot, &["sessions"]),
            session_ids: sessions.iter().map(|(id, _)| id.to_string()).collect(),
            sessions: sessions
                .into_iter()
                .map(|(id, session)| (id.to_string(), SessionView::new(session)))
                .collect(),
        }
    }

    fn patch(&self, next: &Value) -> SnapshotPatch {
        let sessions = sessions_of(next);
        SnapshotPatch {
            base: self.sequence,
            fields: changed_fields(next, &self.fields, &["sessions"]),
            session_ids: sessions.iter().map(|(id, _)| id.to_string()).collect(),
            sessions: sessions
                .into_iter()
                .filter_map(|(id, session)| match self.sessions.get(id) {
                    Some(view) => view.patch(id, session),
                    None => Some(SessionPatch {
                        id: id.to_string(),
                        fields: session.as_object().cloned().unwrap_or_default(),
                        ..SessionPatch::default()
                    }),
                })
                .collect(),
        }
    }
}

impl SessionView {
    fn new(session: &Value) -> Self {
        let lists = LISTS
            .into_iter()
            .filter_map(|name| {
                let items = keyed(&session[name])?;
                Some((
                    name,
                    ListView {
                        ids: items.iter().map(|(id, _)| id.to_string()).collect(),
                        items: items.into_iter().map(|(id, item)| (id.to_string(), fingerprint(item))).collect(),
                    },
                ))
            })
            .collect::<HashMap<_, _>>();
        let by_item = lists.keys().copied().collect::<Vec<_>>();
        Self { fields: fingerprints(session, &by_item), lists }
    }

    fn patch(&self, id: &str, next: &Value) -> Option<SessionPatch> {
        let mut lists = HashMap::new();
        let mut by_item = Vec::new();
        for name in LISTS {
            let (Some(view), Some(items)) = (self.lists.get(name), keyed(&next[name])) else {
                continue;
            };
            by_item.push(name);
            let changed = items
                .iter()
                .filter(|(id, item)| view.items.get(*id) != Some(&fingerprint(item)))
                .map(|(_, item)| (*item).clone())
                .collect::<Vec<_>>();
            let same_order = view.ids.len() == items.len()
                && view.ids.iter().zip(&items).all(|(before, (now, _))| before == now);
            if !changed.is_empty() || !same_order {
                let ids = (!same_order).then(|| items.iter().map(|(id, _)| id.to_string()).collect());
                lists.insert(name, ListPatch { ids, items: changed });
            }
        }
        let fields = changed_fields(next, &self.fields, &by_item);
        let removed = self
            .fields
            .keys()
            .filter(|field| next.get(field.as_str()).is_none())
            .cloned()
            .collect::<Vec<_>>();
        (!fields.is_empty() || !removed.is_empty() || !lists.is_empty())
            .then(|| SessionPatch { id: id.to_string(), fields, removed, lists })
    }
}

fn to_value(snapshot: &HubSnapshot) -> Result<Value, String> {
    serde_json::to_value(snapshot).map_err(|error| error.to_string())
}

fn sessions_of(snapshot: &Value) -> Vec<(&str, &Value)> {
    snapshot["sessions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|session| Some((session["id"].as_str()?, session)))
        .collect()
}

/// The items by id. None when the list cannot be sent item by item: an item has no id, or two share one.
fn keyed(list: &Value) -> Option<Vec<(&str, &Value)>> {
    let mut seen = HashSet::new();
    list.as_array()?
        .iter()
        .map(|item| {
            let id = item["id"].as_str()?;
            seen.insert(id).then_some((id, item))
        })
        .collect()
}

fn fingerprint(value: &Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.to_string().hash(&mut hasher);
    hasher.finish()
}

fn fingerprints(object: &Value, except: &[&str]) -> HashMap<String, u64> {
    object
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(field, _)| !except.contains(&field.as_str()))
        .map(|(field, value)| (field.clone(), fingerprint(value)))
        .collect()
}

fn changed_fields(object: &Value, before: &HashMap<String, u64>, except: &[&str]) -> Map<String, Value> {
    object
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(field, value)| {
            !except.contains(&field.as_str()) && before.get(*field) != Some(&fingerprint(value))
        })
        .map(|(field, value)| (field.clone(), value.clone()))
        .collect()
}

/// Leaves out the results of turns older than the oldest message the phone gets: it shows none of them, and in a long
/// conversation they weigh more than everything else. The last response is kept, and so is the newest of the others,
/// without its text: the phone tells an interrupted turn from a finished one by whether older results exist.
pub(crate) fn drop_unseen_results(session: &mut AgentSession) {
    let Some(oldest) = session
        .activities
        .iter()
        .filter(|activity| matches!(activity.kind.as_str(), "prompt" | "message"))
        .map(|activity| activity.created_at)
        .min()
    else {
        return;
    };
    let last = session.last_response.as_deref().unwrap_or_default().trim();
    let last = session
        .results
        .iter()
        .rfind(|result| !last.is_empty() && result.response.trim() == last)
        .map(|result| result.id.clone());
    let unseen = |result: &SessionResult| {
        result.created_at < oldest - RESULT_MARGIN_MS && Some(&result.id) != last.as_ref()
    };
    let marker = session
        .results
        .iter()
        .filter(|result| unseen(result))
        .max_by_key(|result| result.created_at)
        .map(|result| result.id.clone());
    session
        .results
        .retain(|result| !unseen(result) || Some(&result.id) == marker.as_ref());
    for result in &mut session.results {
        if Some(&result.id) == marker.as_ref() {
            result.response.clear();
            result.files.clear();
            result.tests.clear();
            result.file_changes.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn patches_carry_only_what_changed() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../tests/fixtures/mobile-patches.json")).unwrap();
        for case in fixture["cases"].as_array().unwrap() {
            let patch = SnapshotView::new(&case["base"], 7).patch(&case["next"]);
            assert_eq!(serde_json::to_value(patch).unwrap(), case["patch"], "{}", case["name"]);
        }
    }

    fn snapshot(activities: usize, status: &str) -> HubSnapshot {
        let session: AgentSession = serde_json::from_value(json!({
            "id": "claude:1", "agent": "claude_code", "agentLabel": "Claude Code", "sessionName": "s", "project": "p",
            "source": "desktop", "controlOrigin": "lume", "status": status, "statusLabel": "", "startedAt": "",
            "updatedAt": 0,
            "permissionProfile": { "mode": "custom", "label": "", "approvalPolicy": "", "canRespondFromLume": false, "availableActions": [] },
            "results": [],
            "activities": (0..activities).map(|index| json!({
                "id": index.to_string(), "kind": "command", "title": "ls", "detail": "x".repeat(2_000), "status": "completed",
                "createdAt": index, "files": [],
            })).collect::<Vec<_>>(),
        }))
        .unwrap();
        HubSnapshot::new(vec![session])
    }

    fn changed() -> Vec<HubEventEnvelope> {
        vec![HubEventEnvelope {
            protocol_version: 1,
            event_id: "e".into(),
            sequence: 1,
            occurred_at: 0,
            event: HubEvent::SessionsChanged,
        }]
    }

    #[test]
    fn a_new_step_does_not_resend_the_conversation() {
        let mut feed = PhoneFeed::new(true);
        let before = snapshot(100, "running");
        feed.start(&before, 2).unwrap();
        assert!(feed.update(changed(), &before, 3).unwrap().is_none(), "nothing changed, nothing is sent");

        let (message, view) = feed.update(changed(), &snapshot(101, "running"), 3).unwrap().unwrap();
        let sent = serde_json::to_value(&message).unwrap();
        assert_eq!(sent["type"], "patch");
        assert_eq!(sent["patch"]["base"], 2);
        assert_eq!(sent["patch"]["sessions"][0]["lists"]["activities"]["items"].as_array().unwrap().len(), 1);
        assert!(sent.to_string().len() < 6_000, "{}", sent.to_string().len());

        // A message that could not be sent leaves the phone where it was.
        let (retry, _) = feed.update(changed(), &snapshot(102, "running"), 3).unwrap().unwrap();
        let retry = serde_json::to_value(&retry).unwrap();
        assert_eq!(retry["patch"]["sessions"][0]["lists"]["activities"]["items"].as_array().unwrap().len(), 2);

        feed.sent(view);
        let (next, _) = feed.update(changed(), &snapshot(101, "completed"), 4).unwrap().unwrap();
        let next = serde_json::to_value(&next).unwrap();
        assert_eq!(next["patch"]["base"], 3);
        assert!(next["patch"]["sessions"][0].get("lists").is_none());
    }

    #[test]
    fn a_phone_that_does_not_take_patches_gets_the_whole_snapshot() {
        let mut feed = PhoneFeed::new(false);
        let before = snapshot(3, "running");
        feed.start(&before, 2).unwrap();
        let (message, _) = feed.update(changed(), &before, 3).unwrap().unwrap();
        let sent = serde_json::to_value(&message).unwrap();
        assert_eq!(sent["type"], "update");
        assert_eq!(sent["snapshot"]["sessions"][0]["activities"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn results_older_than_the_visible_conversation_are_left_out() {
        let result = |id: &str, response: &str, created_at: i64| {
            json!({ "id": id, "response": response, "createdAt": created_at, "files": ["a.rs"], "tests": [] })
        };
        let mut session: AgentSession = serde_json::to_value(&snapshot(0, "running").sessions[0])
            .and_then(serde_json::from_value)
            .unwrap();
        session.activities = serde_json::from_value(json!([
            { "id": "p", "kind": "prompt", "title": "", "detail": "hi", "status": "completed", "createdAt": 1_000_000, "files": [] }
        ]))
        .unwrap();
        session.results = serde_json::from_value(json!([
            result("1", "first", 100), result("2", "last answer", 200), result("3", "third", 300),
            result("4", "just before", 990_000), result("5", "visible", 1_100_000)
        ]))
        .unwrap();
        session.last_response = Some("last answer".into());
        drop_unseen_results(&mut session);
        let kept = session
            .results
            .iter()
            .map(|result| (result.id.as_str(), result.response.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(kept, [("2", "last answer"), ("3", ""), ("4", "just before"), ("5", "visible")]);

        // Without a message to compare with, the results are all the phone can show.
        session.activities.clear();
        drop_unseen_results(&mut session);
        assert_eq!(session.results.len(), 4);
    }
}
