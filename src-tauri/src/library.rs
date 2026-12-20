//! What Afterclip remembers about clips beyond the files themselves: favourites, tags, where a webcam sat, and
//! the game a renamed clip came from. Kept beside the settings, so clips stay ordinary files you can move around.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const MAX_NAME_CHARS: usize = 120;
const MAX_TAG_CHARS: usize = 30;
const MAX_TAGS: usize = 10;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct LibraryData {
    #[serde(default)]
    pub favourites: BTreeSet<String>,
    #[serde(default)]
    pub games: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tags: BTreeMap<String, Vec<String>>,
    /// Where the webcam sat, as fractions of the picture: x, y, width, height.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cameras: BTreeMap<String, [f64; 4]>,
    /// Seconds from the start of the saved replay to the clip press.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub moment_pins: BTreeMap<String, f64>,
    /// Pairs of overlapping clips someone chose to keep both of, so they aren't suggested again.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub kept_overlaps: BTreeSet<String>,
    /// The window titles seen for each game program, keyed by its lower-case program file, so clips named after
    /// different titles of one game can be grouped together.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub programs: BTreeMap<String, Program>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Program {
    /// The group and folder name: the first title seen, without its version or frame rate.
    pub name: String,
    /// Every title seen for it, in lower case, the same way.
    #[serde(default)]
    pub titles: BTreeSet<String>,
}

const MAX_PROGRAMS: usize = 500;
const MAX_PROGRAM_TITLES: usize = 100;

/// Programs that run many different games, such as game engine editors, emulators and runtimes. Grouping by program
/// would put every game they run in one group, so their clips are grouped by window title instead.
const GAME_HOSTS: &[&str] = &[
    "unrealeditor", "ue4editor", "unity", "godot", "javaw", "java", "python", "pythonw", "love", "nw",
    "retroarch", "dolphin", "pcsx2", "rpcs3", "duckstation", "ppsspp", "cemu", "ryujinx", "yuzu", "citra",
    "xemu", "xenia", "mame", "melonds", "mgba", "dosbox", "scummvm", "vita3k", "shadps4",
];

/// Whether this program file runs many different games. Names such as godot_v4.3-stable_win64.exe or
/// pcsx2-qt.exe count by how they start.
pub fn hosts_many_games(exe: &str) -> bool {
    let exe = exe.trim().to_lowercase();
    let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
    GAME_HOSTS.iter().any(|host| stem == *host
        || stem.strip_prefix(host).is_some_and(|rest| rest.starts_with(['_', '-', '.', ' ']) || rest.starts_with(|c: char| c.is_ascii_digit())))
}

impl LibraryData {
    pub fn load(file: &Path) -> Self {
        crate::json_file::read(file, |bytes| serde_json::from_slice(bytes).ok()).unwrap_or_default()
    }

    pub fn save(&self, file: &Path) -> Result<(), String> {
        crate::json_file::write(file, self, |bytes| serde_json::from_slice::<Self>(bytes).is_ok())
            .map_err(|e| e.to_string())
    }

    pub fn forget(&mut self, name: &str) {
        self.favourites.remove(name);
        self.games.remove(name);
        self.tags.remove(name);
        self.cameras.remove(name);
        self.moment_pins.remove(name);
    }

    /// Replaces a clip's tags. Empty removes them.
    pub fn set_tags(&mut self, name: &str, typed: &[String]) {
        let tags = clean_tags(typed);
        if tags.is_empty() {
            self.tags.remove(name);
        } else {
            self.tags.insert(name.to_string(), tags);
        }
    }

    /// Gives `to` the star and tags `from` has, keeping any it already has, for a clip that replaces another.
    pub fn carry_over(&mut self, from: &str, to: &str) {
        if self.favourites.contains(from) {
            self.favourites.insert(to.to_string());
        }
        if let Some(earlier) = self.tags.get(from).cloned() {
            let mut tags = self.tags.get(to).cloned().unwrap_or_default();
            tags.extend(earlier);
            self.set_tags(to, &tags);
        }
    }

    /// Notes that the program `exe` showed a window titled `title`, already without its version or frame rate.
    /// True when that's new.
    pub fn learn_program(&mut self, exe: &str, title: &str) -> bool {
        let exe = exe.trim().to_lowercase();
        let title = title.trim();
        if exe.is_empty() || title.is_empty() || hosts_many_games(&exe)
            || (self.programs.len() >= MAX_PROGRAMS && !self.programs.contains_key(&exe)) {
            return false;
        }
        let program = self.programs.entry(exe).or_insert_with(|| Program { name: title.to_string(), titles: BTreeSet::new() });
        program.titles.len() < MAX_PROGRAM_TITLES && program.titles.insert(title.to_lowercase())
    }

    /// Adds programs from a backup. A program this PC already knows keeps its name, so a restore renames no group.
    pub fn merge_programs(&mut self, programs: BTreeMap<String, Program>) {
        for (exe, program) in programs {
            let exe = exe.to_lowercase();
            if let Some(known) = self.programs.get_mut(&exe) {
                let room = MAX_PROGRAM_TITLES.saturating_sub(known.titles.len());
                let new: Vec<_> = program.titles.into_iter().filter(|title| !known.titles.contains(title)).take(room).collect();
                known.titles.extend(new);
            } else if self.programs.len() < MAX_PROGRAMS && !program.name.trim().is_empty() && !hosts_many_games(&exe) {
                self.programs.insert(exe, program);
            }
        }
    }

    /// The name of the program known to have shown this title, without its version or frame rate. When more than one
    /// program has shown it, the one named after it wins, and if none is, the title isn't put in any of their groups.
    pub fn program_name(&self, title: &str) -> Option<&str> {
        let title = title.trim().to_lowercase();
        let mut shown = self.programs.values().filter(|program| program.titles.contains(&title));
        let first = shown.next()?;
        let others: Vec<&Program> = shown.collect();
        if others.is_empty() {
            return Some(first.name.as_str());
        }
        std::iter::once(first).chain(others).find(|program| program.name.to_lowercase() == title).map(|program| program.name.as_str())
    }

    /// Brings programs learned by an older version in line with what this one would learn: forgets programs that
    /// aren't games or that run many games, and names each one and its titles with `label`. Hands back each group
    /// name that changed, old then new, so a name someone gave that group can follow it.
    pub fn tidy_programs(&mut self, label: impl Fn(&str) -> String, not_game: impl Fn(&str) -> bool) -> Vec<(String, String)> {
        self.programs.retain(|exe, _| !hosts_many_games(exe) && !not_game(exe));
        let mut renamed = Vec::new();
        for program in self.programs.values_mut() {
            let name = label(&program.name);
            if !name.is_empty() && name != program.name {
                renamed.push((std::mem::replace(&mut program.name, name), program.name.clone()));
            }
            let titles = std::mem::take(&mut program.titles);
            program.titles = titles.iter().map(|title| label(title).to_lowercase()).filter(|title| !title.is_empty()).collect();
        }
        renamed
    }

    /// Each known program's name, by its lower-case program file.
    pub fn program_names(&self) -> BTreeMap<String, String> {
        self.programs.iter().map(|(exe, program)| (exe.clone(), program.name.clone())).collect()
    }

    pub fn rename(&mut self, from: &str, to: &str, game: Option<String>) {
        if self.favourites.remove(from) {
            self.favourites.insert(to.to_string());
        }
        let known = self.games.remove(from).or(game);
        if let Some(game) = known {
            self.games.insert(to.to_string(), game);
        }
        if let Some(tags) = self.tags.remove(from) {
            self.tags.insert(to.to_string(), tags);
        }
        if let Some(pin) = self.moment_pins.remove(from) {
            self.moment_pins.insert(to.to_string(), pin);
        }
        if let Some(camera) = self.cameras.remove(from) {
            self.cameras.insert(to.to_string(), camera);
        }
    }
}

/// Tags as someone typed them, without blanks, repeats or anything too long. Case is kept, but Funny and funny are one tag.
pub fn clean_tags(typed: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for tag in typed {
        let tag: String = tag.trim().trim_start_matches('#').chars().filter(|c| !c.is_control()).take(MAX_TAG_CHARS).collect();
        let tag = tag.trim().to_string();
        if !tag.is_empty() && !kept.iter().any(|k| k.eq_ignore_ascii_case(&tag)) && kept.len() < MAX_TAGS {
            kept.push(tag);
        }
    }
    kept
}

/// Turns what someone typed into a safe file name, or says why it can't be one.
pub fn clean_file_stem(typed: &str) -> Result<String, String> {
    let kept: String = typed.chars().filter(|c| !r#"<>:"/\|?*%"#.contains(*c) && !c.is_control()).take(MAX_NAME_CHARS).collect();
    let stem = kept.trim_start().trim_end_matches(|c: char| c == '.' || c.is_whitespace()).to_string();
    if stem.is_empty() {
        return Err("Type a name for this clip".into());
    }
    let upper = stem.to_uppercase();
    let base = upper.split('.').next().unwrap_or("");
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&base)
        || (base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")) && base.ends_with(|c: char| c.is_ascii_digit()));
    if reserved {
        return Err(format!("Windows doesn't allow the name {stem}"));
    }
    Ok(stem)
}

#[derive(Clone)]
pub struct StoredClip {
    pub path: PathBuf,
    pub size: u64,
    pub modified: f64,
    pub favourite: bool,
}

/// The oldest clips to remove to get under the limit. Favourites are never chosen, even if that leaves it over.
pub fn over_limit(clips: Vec<StoredClip>, limit_bytes: u64) -> Vec<PathBuf> {
    let mut total: u64 = clips.iter().map(|c| c.size).sum();
    let mut removable: Vec<StoredClip> = clips.into_iter().filter(|c| !c.favourite).collect();
    removable.sort_by(|a, b| a.modified.total_cmp(&b.modified));
    let mut chosen = Vec::new();
    for clip in removable {
        if total <= limit_bytes {
            break;
        }
        total -= clip.size;
        chosen.push(clip.path);
    }
    chosen
}

/// Clips older than this many days. Favourites are never chosen.
pub fn older_than(clips: &[StoredClip], days: i64, now_ms: f64) -> Vec<PathBuf> {
    let cutoff = now_ms - days as f64 * 86_400_000.0;
    clips.iter().filter(|c| !c.favourite && c.modified < cutoff).map(|c| c.path.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(name: &str, size: u64, modified: f64, favourite: bool) -> StoredClip {
        StoredClip { path: PathBuf::from(name), size, modified, favourite }
    }

    #[test]
    fn removes_the_oldest_first_and_stops_at_the_limit() {
        let chosen = over_limit(vec![clip("new", 40, 3.0, false), clip("old", 40, 1.0, false), clip("mid", 40, 2.0, false)], 80);
        assert_eq!(chosen, vec![PathBuf::from("old")]);
    }

    #[test]
    fn never_removes_favourites() {
        let chosen = over_limit(vec![clip("best", 100, 1.0, true), clip("other", 10, 2.0, false)], 5);
        assert_eq!(chosen, vec![PathBuf::from("other")]);
    }

    #[test]
    fn removes_nothing_under_the_limit() {
        assert!(over_limit(vec![clip("a", 10, 1.0, false)], 10).is_empty());
    }

    #[test]
    fn cleans_up_only_old_clips_that_are_not_favourites() {
        const DAY: f64 = 86_400_000.0;
        let now = 100.0 * DAY;
        let clips = vec![clip("new", 1, 90.0 * DAY, false), clip("old", 1, 50.0 * DAY, false), clip("kept", 1, 10.0 * DAY, true)];
        assert_eq!(older_than(&clips, 30, now), vec![PathBuf::from("old")]);
    }

    #[test]
    fn names_lose_what_windows_refuses() {
        assert_eq!(clean_file_stem(" Big: clutch? ").unwrap(), "Big clutch");
        assert_eq!(clean_file_stem("ace...").unwrap(), "ace");
        assert!(clean_file_stem("..\\..").is_err());
        assert!(clean_file_stem("   ").is_err());
        assert!(clean_file_stem("con").is_err());
        assert!(clean_file_stem("COM1").is_err());
        assert_eq!(clean_file_stem("Console").unwrap(), "Console");
        assert_eq!(clean_file_stem(&"x".repeat(500)).unwrap().len(), MAX_NAME_CHARS);
    }

    #[test]
    fn tags_are_tidied() {
        let typed: Vec<String> = [" #Funny ", "funny", "", "clutch", &"x".repeat(50)].iter().map(|s| s.to_string()).collect();
        assert_eq!(clean_tags(&typed), vec!["Funny".to_string(), "clutch".into(), "x".repeat(MAX_TAG_CHARS)]);
        let many: Vec<String> = (0..20).map(|n| n.to_string()).collect();
        assert_eq!(clean_tags(&many).len(), MAX_TAGS);
        let mut data = LibraryData::default();
        data.set_tags("a.mp4", &["win".into()]);
        data.cameras.insert("a.mp4".into(), [0.7, 0.7, 0.25, 0.25]);
        data.moment_pins.insert("a.mp4".into(), 12.5);
        data.rename("a.mp4", "b.mp4", None);
        assert_eq!(data.tags.get("b.mp4"), Some(&vec!["win".to_string()]));
        assert!(data.cameras.contains_key("b.mp4"));
        assert_eq!(data.moment_pins.get("b.mp4"), Some(&12.5));
        data.set_tags("b.mp4", &[]);
        data.forget("b.mp4");
        assert!(data.moment_pins.is_empty());
        assert!(data.tags.is_empty() && data.cameras.is_empty());
    }

    #[test]
    fn a_replacing_clip_gets_the_star_and_tags() {
        let mut library = LibraryData::default();
        library.favourites.insert("a.mp4".into());
        library.set_tags("a.mp4", &["funny".into(), "clutch".into()]);
        library.set_tags("b.mp4", &["Funny".into(), "auto".into()]);
        library.carry_over("a.mp4", "b.mp4");
        assert!(library.favourites.contains("b.mp4"));
        assert_eq!(library.tags["b.mp4"], ["Funny", "auto", "clutch"]);
        library.carry_over("none.mp4", "c.mp4");
        assert!(!library.favourites.contains("c.mp4") && !library.tags.contains_key("c.mp4"));
    }

    #[test]
    fn programs_remember_their_titles_and_keep_their_first_name() {
        let mut data = LibraryData::default();
        assert!(data.learn_program("LarpCity.exe", "Americas LarpCity"));
        assert!(data.learn_program("larpcity.exe", "Americas larp"));
        assert!(!data.learn_program("larpcity.exe", "AMERICAS LARP"), "titles match whatever their case");
        assert!(!data.learn_program("", "Nameless"));
        assert_eq!(data.program_name("americas larp"), Some("Americas LarpCity"));
        assert_eq!(data.program_name("Veyra"), None);

        let mut restored = LibraryData::default();
        restored.learn_program("larpcity.exe", "Larp backup name");
        restored.learn_program("veyra.exe", "Veyra");
        data.merge_programs(restored.programs);
        assert_eq!(data.program_name("larp backup name"), Some("Americas LarpCity"), "a known program keeps its name");
        assert_eq!(data.program_name("veyra"), Some("Veyra"));
        let saved: LibraryData = serde_json::from_value(serde_json::to_value(&data).unwrap()).unwrap();
        assert_eq!(saved.programs, data.programs);
    }

    #[test]
    fn a_title_two_programs_showed_goes_to_the_one_named_after_it() {
        let mut data = LibraryData::default();
        data.learn_program("furrow-silo-dev.exe", "Furrow Dev Silo");
        data.learn_program("furrow-silo-dev.exe", "Furrow Dev");
        data.learn_program("smoke.exe", "Furrow Dev");
        assert_eq!(data.program_name("furrow dev"), Some("Furrow Dev"), "not whichever program sorts first");
        assert_eq!(data.program_name("furrow dev silo"), Some("Furrow Dev Silo"));
        data.learn_program("other.exe", "Shared Title");
        data.learn_program("another.exe", "Another");
        data.learn_program("another.exe", "Shared Title");
        data.programs.get_mut("other.exe").unwrap().name = "Other".into();
        assert_eq!(data.program_name("shared title"), None, "no program is named after it, so it stays in its own group");
    }

    #[test]
    fn programs_that_run_many_games_are_not_learned() {
        let mut data = LibraryData::default();
        for exe in ["UnrealEditor.exe", "javaw.exe", "godot_v4.3-stable_win64.exe", "pcsx2-qt.exe", "python3.12.exe", "RetroArch.exe"] {
            assert!(hosts_many_games(exe), "{exe}");
            assert!(!data.learn_program(exe, "Some game"), "{exe}");
        }
        for exe in ["House-Win64-Shipping.exe", "lovers.exe", "javelin.exe", "vodka.exe"] {
            assert!(!hosts_many_games(exe), "{exe}");
        }
    }

    #[test]
    fn tidying_renames_and_forgets_programs_learned_by_older_versions() {
        let mut data = LibraryData::default();
        data.programs.insert("unrealeditor.exe".into(), Program { name: "House (64-bit Development PCD3D_SM6)".into(), titles: ["house (64-bit development pcd3d_sm6)".to_string()].into() });
        data.programs.insert("greenshot.exe".into(), Program { name: "Greenshot capture form".into(), titles: ["greenshot capture form".to_string()].into() });
        data.programs.insert("furrow-silo-dev.exe".into(), Program {
            name: "Furrow Dev Silo • F2 for Furrow tools Ctrl+L to change server".into(),
            titles: ["furrow dev silo • f2 for furrow tools ctrl+l to change server".to_string(), "furrow dev".to_string()].into(),
        });
        data.programs.insert("vodka.exe".into(), Program { name: "Americas larp".into(), titles: ["americas larp".to_string()].into() });
        let renamed = data.tidy_programs(crate::engine::game_label, |exe| exe == "greenshot.exe");
        assert_eq!(renamed, [("Furrow Dev Silo • F2 for Furrow tools Ctrl+L to change server".to_string(), "Furrow Dev Silo".to_string())]);
        assert_eq!(data.programs.keys().collect::<Vec<_>>(), ["furrow-silo-dev.exe", "vodka.exe"]);
        assert_eq!(data.programs["furrow-silo-dev.exe"].titles, ["furrow dev".to_string(), "furrow dev silo".to_string()].into());
        assert_eq!(data.programs["vodka.exe"].name, "Americas larp", "a name that was already clean stays");
    }

    #[test]
    fn renaming_carries_favourite_and_game() {

        let mut data = LibraryData::default();
        data.favourites.insert("a.mp4".into());
        data.rename("a.mp4", "b.mp4", Some("Game".into()));
        assert!(data.favourites.contains("b.mp4") && !data.favourites.contains("a.mp4"));
        assert_eq!(data.games.get("b.mp4").map(String::as_str), Some("Game"));
    }
}
