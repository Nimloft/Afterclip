use super::*;
use std::collections::VecDeque;

const HISTORY_LIMIT: usize = 100;
/// A capture that keeps switching, such as a game hook that falls back and recovers every minute, repeats the same
/// few events. Within this long of the last one, a repeat adds to its count instead of taking another place in the
/// history, so rarer events such as a card losing its signal aren't pushed out.
const REPEAT_WINDOW_MS: f64 = 30.0 * 60.0 * 1000.0;
/// How many of the newest events a repeat is looked for in: a back-and-forth pair alternates.
const REPEAT_LOOKBACK: usize = 2;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Session {
    pub name: String,
    pub start_ms: f64,
    pub end_ms: f64,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Incident {
    /// When it first happened.
    at: f64,
    message: String,
    /// How many times it happened in a row, and when it last did.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_at: Option<f64>,
}

fn one() -> u32 { 1 }
fn is_one(count: &u32) -> bool { *count == 1 }

fn add_incident(incidents: &mut VecDeque<Incident>, message: String, at: f64) {
    let repeat = incidents.iter_mut().take(REPEAT_LOOKBACK)
        .find(|incident| incident.message == message && at - incident.last_at.unwrap_or(incident.at) <= REPEAT_WINDOW_MS);
    if let Some(incident) = repeat {
        incident.count = incident.count.saturating_add(1);
        incident.last_at = Some(at);
        return;
    }
    incidents.push_front(Incident { at, message, count: 1, last_at: None });
    incidents.truncate(HISTORY_LIMIT);
}

#[derive(Default, Deserialize, Serialize)]
struct History {
    sessions: VecDeque<Session>,
    incidents: VecDeque<Incident>,
}

pub(crate) struct Activity {
    path: PathBuf,
    history: Mutex<History>,
}

impl Activity {
    pub(crate) fn load(path: PathBuf) -> Self {
        let history = json_file::read(&path, |bytes| serde_json::from_slice(bytes).ok()).unwrap_or_default();
        Self { path, history: Mutex::new(history) }
    }

    fn update(&self, edit: impl FnOnce(&mut History)) {
        let mut history = self.history.lock().unwrap();
        edit(&mut history);
        let _ = json_file::write(&self.path, &*history, |bytes| serde_json::from_slice::<History>(bytes).is_ok());
    }

    pub(crate) fn incident(&self, message: String) {
        self.update(|history| {
            add_incident(&mut history.incidents, message, now_ms());
        });
    }

    pub(crate) fn session(&self, name: String, start_ms: f64, end_ms: f64) {
        self.update(|history| {
            history.sessions.push_front(Session { name, start_ms, end_ms });
            history.sessions.truncate(HISTORY_LIMIT);
        });
    }
}

#[tauri::command]
pub fn capture_incidents(core: tauri::State<Shared>) -> Value {
    json!(core.activity.history.lock().unwrap().incidents)
}

/// Past sessions, newest first, each with how many clips are still in the library from it.
#[tauri::command(async)]
pub fn session_history(core: tauri::State<Shared>) -> Value {
    let sessions = core.activity.history.lock().unwrap().sessions.clone();
    let settings = core.settings.lock().unwrap().clone();
    let library = core.library.lock().unwrap().clone();
    let mut media = media::list_media(&core);
    media.sort_by(|a, b| a.mtime.total_cmp(&b.mtime));
    sessions.iter().map(|session| {
        let start = media.partition_point(|item| item.mtime < session.start_ms);
        let end = media.partition_point(|item| item.mtime <= session.end_ms).max(start);
        let items = &media[start..end];
        let groups: std::collections::BTreeSet<_> = items.iter().map(media::Media::game_name).collect();
        let name = if groups.len() == 1 { groups.first().unwrap().to_string() } else { media::source_group(&settings, &library, &session.name) };
        json!({ "name": name, "startMs": session.start_ms, "endMs": session.end_ms,
            "clips": items.iter().filter(|item| item.kind == "clip").count() })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capture_that_keeps_switching_takes_two_places_with_counts() {
        let mut incidents = VecDeque::new();
        add_incident(&mut incidents, "card signal lost".into(), 0.0);
        let minute = 60_000.0;
        for n in 0..40 {
            add_incident(&mut incidents, "game hook fell back to monitor capture".into(), minute * (2 * n + 1) as f64);
            add_incident(&mut incidents, "Capture recovered after game hook fell back to monitor capture".into(), minute * (2 * n + 2) as f64);
        }
        assert_eq!(incidents.len(), 3, "the card event is still there");
        assert_eq!((incidents[0].count, incidents[1].count), (40, 40));
        assert_eq!(incidents[1].at, minute);
        assert_eq!(incidents[0].last_at, Some(minute * 80.0));

        add_incident(&mut incidents, "game hook fell back to monitor capture".into(), minute * 200.0);
        assert_eq!((incidents.len(), incidents[0].count), (4, 1), "a repeat long after starts a new entry");
        let saved: VecDeque<Incident> = serde_json::from_str(r#"[{"at":1,"message":"older entry"}]"#).unwrap();
        assert_eq!((saved[0].count, saved[0].last_at), (1, None), "history saved by 1.9.3 still loads");
    }
}
