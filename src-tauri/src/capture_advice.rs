//! Notices a game whose game capture keeps dropping back to monitor capture, such as an engine editor or a game that
//! swaps its window, and offers to capture it by window instead. Asked once per game each time Afterclip runs, and
//! never again for a game someone said not to ask about.
use super::*;
use std::collections::{HashSet, VecDeque};

/// This many fallbacks for one game within `REPEATS_WITHIN` is more than a loading screen or two.
const FALLBACKS_BEFORE_ADVICE: usize = 3;
const REPEATS_WITHIN: Duration = Duration::from_secs(20 * 60);

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureAdvice {
    /// The game's program name, in lower case, as game profiles name it.
    pub exe: String,
    pub name: String,
}

#[derive(Default)]
pub(crate) struct Advice {
    recent: Mutex<VecDeque<(String, Instant)>>,
    offered: Mutex<HashSet<String>>,
    current: Mutex<Option<CaptureAdvice>>,
}

impl Advice {
    /// Notes a fallback for `exe` at `now`. True the first time it has happened often enough to offer advice.
    fn fell_back_at(&self, exe: &str, now: Instant) -> bool {
        let mut recent = self.recent.lock().unwrap();
        while recent.front().is_some_and(|(_, at)| now.duration_since(*at) > REPEATS_WITHIN) {
            recent.pop_front();
        }
        recent.push_back((exe.to_string(), now));
        recent.iter().filter(|(seen, _)| seen == exe).count() >= FALLBACKS_BEFORE_ADVICE
            && self.offered.lock().unwrap().insert(exe.to_string())
    }

    pub(crate) fn current(&self) -> Option<CaptureAdvice> {
        self.current.lock().unwrap().clone()
    }
}

/// Called each time capture falls back to a game's monitor after it was hooked or had been trying to hook.
pub(crate) fn fell_back(core: &Core, exe: &str, title: &str) {
    let exe = exe.to_lowercase();
    // A method already chosen, or Capture privacy, which needs the hook, means there's nothing to suggest.
    if core.engine.capture_method_for(&exe).is_some() || core.engine.privacy_for(&exe) {
        return;
    }
    let (quiet, toasts) = {
        let settings = core.settings.lock().unwrap();
        (settings.quiet_capture_advice.iter().any(|quiet| quiet.eq_ignore_ascii_case(&exe)), settings.toast_enabled)
    };
    if quiet || !core.capture_advice.fell_back_at(&exe, Instant::now()) {
        return;
    }
    let name = engine::game_label(title);
    core.log_ui(&format!("{exe} keeps falling back to monitor capture, so window capture was suggested"));
    let advice = CaptureAdvice { exe, name: name.clone() };
    *core.capture_advice.current.lock().unwrap() = Some(advice.clone());
    let _ = core.app.emit("capture-advice", Some(advice));
    // The panel is usually closed while playing.
    if toasts {
        win32::show_toast(&format!("{name} keeps switching to monitor capture. Open Afterclip to capture it by window."));
    }
}

#[derive(Deserialize)]
pub struct Dismissal {
    exe: String,
    /// Don't suggest it for this game again.
    #[serde(default)]
    quiet: bool,
}

/// Answers the suggestion. Choosing window capture is saved by the panel, as any game profile change is.
#[tauri::command]
pub fn dismiss_capture_advice(core: tauri::State<Shared>, payload: Dismissal) -> Result<(), String> {
    let exe = payload.exe.trim().to_lowercase();
    {
        let mut current = core.capture_advice.current.lock().unwrap();
        if current.as_ref().is_some_and(|advice| advice.exe == exe) {
            *current = None;
        }
    }
    let _ = core.app.emit("capture-advice", None::<CaptureAdvice>);
    if !payload.quiet || exe.is_empty() {
        return Ok(());
    }
    let saved = {
        let mut settings = core.settings.lock().unwrap();
        if !settings.quiet_capture_advice.contains(&exe) {
            settings.quiet_capture_advice.push(exe);
        }
        settings.clone()
    };
    saved.save(&core.settings_file).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn advice_comes_once_after_a_game_falls_back_three_times_in_twenty_minutes() {
        let advice = Advice::default();
        let start = Instant::now();
        let minute = Duration::from_secs(60);
        assert!(!advice.fell_back_at("house.exe", start));
        assert!(!advice.fell_back_at("other.exe", start + minute), "another game's fallbacks don't count");
        assert!(!advice.fell_back_at("house.exe", start + minute * 2));
        assert!(advice.fell_back_at("house.exe", start + minute * 3));
        assert!(!advice.fell_back_at("house.exe", start + minute * 4), "asked once per game");

        let spread = Advice::default();
        assert!(!spread.fell_back_at("slow.exe", start));
        assert!(!spread.fell_back_at("slow.exe", start + minute * 15));
        assert!(!spread.fell_back_at("slow.exe", start + minute * 30), "the first fell out of the window");
        assert!(spread.fell_back_at("slow.exe", start + minute * 31));
    }
}
