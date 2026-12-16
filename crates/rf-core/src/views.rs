//! The saved views: a place and a question. A view is not a folder: it is the files of a folder
//! that answer a question the user wrote once ("everything for the release", "the documents
//! without a tag", "the pictures in no project at all"), and it answers it again every time it
//! is looked at.
//!
//! The conditions are the rules' own ([`crate::organize::rule::Condition`]), so a view can ask
//! what a rule asks: the name, the extension, the kind, the size, the age, the context the file
//! is in, how many contexts it is in, its state, whether it has any context at all, and when it
//! was changed.
//!
//! The file is `views.json` in the settings folder, written whole through a temporary file, the
//! same way the rules file is: a file that cannot be read is never replaced by an empty list, it
//! is renamed aside and the caller is told.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::organize::rule::{Condition, FileFact, Join};

/// The format this build writes. A file with a higher number was written by a newer build.
pub const VERSION: u32 = 1;

/// One saved view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    pub id: u32,
    pub name: String,
    /// The folder the view is about.
    pub folder: PathBuf,
    /// The files in the folders below it too.
    pub subfolders: bool,
    /// All the conditions (or any, see `join`).
    pub join: Join,
    pub conditions: Vec<Condition>,
}

impl Default for View {
    fn default() -> Self {
        Self { id: 0, name: String::new(), folder: PathBuf::new(), subfolders: true, join: Join::All, conditions: Vec::new() }
    }
}

impl View {
    /// Does the file answer the question? All the conditions (or any, see `join`); a view
    /// without conditions answers everything.
    pub fn matches(&self, f: &FileFact, now_ms: i64) -> bool {
        if self.conditions.is_empty() {
            return true;
        }
        match self.join {
            Join::All => self.conditions.iter().all(|c| c.matches(f, now_ms)),
            Join::Any => self.conditions.iter().any(|c| c.matches(f, now_ms)),
        }
    }

    /// The first moment of the day the view was asked in (Unix milliseconds): the "changed
    /// today" condition is written with it.
    pub fn start_of_today(now_ms: i64) -> i64 {
        let day = 86_400_000;
        now_ms - (now_ms.rem_euclid(day))
    }
}

/// The views file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewsFile {
    pub version: u32,
    /// The id the next new view gets.
    pub next_id: u32,
    pub views: Vec<View>,
}

impl Default for ViewsFile {
    fn default() -> Self {
        Self { version: VERSION, next_id: 1, views: Vec::new() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum LoadOutcome {
    /// There is no file yet.
    Missing,
    Loaded(ViewsFile),
    /// The file is broken (or from a newer build): it was renamed to `moved_to` (None when the
    /// rename failed too) and nothing was loaded.
    Corrupt { moved_to: Option<PathBuf>, reason: String },
    /// The file could not be read at all (locked, no access): left where it is.
    Unreadable { reason: String },
}

impl ViewsFile {
    pub fn load(path: &Path) -> LoadOutcome {
        let text = match crate::read_config(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return LoadOutcome::Missing,
            // not valid UTF-8 text: a broken file, not a locked one
            Err(e) if e.kind() == std::io::ErrorKind::InvalidData => return corrupt(path, e.to_string()),
            Err(e) => return LoadOutcome::Unreadable { reason: e.to_string() },
        };
        let text = text.trim_start_matches('\u{feff}');
        let value: serde_json::Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => return corrupt(path, e.to_string()),
        };
        // (serde would take a bare list for the struct's fields in order)
        if !value.is_object() {
            return corrupt(path, "the file is not a JSON object".into());
        }
        let version = value.get("version").and_then(serde_json::Value::as_u64).unwrap_or(1);
        if version > VERSION as u64 {
            return corrupt(path, format!("version {version}, this build reads up to {VERSION}"));
        }
        match serde_json::from_value::<ViewsFile>(value) {
            Ok(mut f) => {
                f.version = VERSION;
                // ids must be unique and below next_id, whatever the file says
                let mut seen = std::collections::HashSet::new();
                let mut next = f.next_id.max(1);
                for v in &mut f.views {
                    if v.id == 0 || !seen.insert(v.id) {
                        v.id = next;
                        next += 1;
                        seen.insert(v.id);
                    }
                    next = next.max(v.id + 1);
                }
                f.next_id = next;
                LoadOutcome::Loaded(f)
            }
            Err(e) => corrupt(path, e.to_string()),
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        static LOCK: parking_lot::Mutex<u64> = parking_lot::Mutex::new(0);
        let mut n = LOCK.lock();
        *n += 1;
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension(format!("json.{}.{}.tmp", std::process::id(), *n));
        // never replace the real file with an empty one if serialization fails
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, path).inspect_err(|_| {
            let _ = std::fs::remove_file(&tmp);
        })
    }

    pub fn view(&self, id: u32) -> Option<&View> {
        self.views.iter().find(|v| v.id == id)
    }

    /// Adds a view with a fresh id; returns the id.
    pub fn add(&mut self, mut view: View) -> u32 {
        let id = self.next_id.max(self.views.iter().map(|v| v.id + 1).max().unwrap_or(1));
        self.next_id = id + 1;
        view.id = id;
        self.views.push(view);
        id
    }

    /// Replaces the view with the same id, or adds it (with a new id) when `id` is 0.
    pub fn put(&mut self, view: View) -> u32 {
        if view.id != 0
            && let Some(slot) = self.views.iter_mut().find(|v| v.id == view.id)
        {
            let id = view.id;
            *slot = view;
            return id;
        }
        self.add(view)
    }

    pub fn remove(&mut self, id: u32) {
        self.views.retain(|v| v.id != id);
    }
}

/// Renames the broken file to `<name>.bozuk-<ms>`; the user can mend and put it back.
fn corrupt(path: &Path, reason: String) -> LoadOutcome {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(format!(".bozuk-{ms}"));
    let aside = path.with_file_name(name);
    let moved_to = std::fs::rename(path, &aside).ok().map(|_| aside);
    LoadOutcome::Corrupt { moved_to, reason }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::organize::rule::{Cmp, ContextFact, FileKind};
    use crate::tags::ContextKind;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rf-views-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn fact(name: &str, contexts: Vec<ContextFact>) -> FileFact {
        let mut f = FileFact::new(PathBuf::from(r"C:\Work").join(name), 1000, 1_700_000_000_000, 0, FileKind::Other);
        f.contexts = contexts;
        f
    }

    #[test]
    fn a_view_answers_its_question() {
        let mut v = View { name: "for the release".into(), folder: PathBuf::from(r"C:\Work"), ..View::default() };
        v.conditions = vec![Condition::Context { name: "Release".into(), op: Cmp::Greater }];
        let atlas = fact("a.png", vec![ContextFact::new(1, "Release", ContextKind::Project)]);
        let other = fact("b.png", vec![ContextFact::new(2, "Draft", ContextKind::State)]);
        assert!(v.matches(&atlas, 0));
        assert!(!v.matches(&other, 0));

        // "not in it"
        v.conditions = vec![Condition::Context { name: "Release".into(), op: Cmp::Less }];
        assert!(!v.matches(&atlas, 0));
        assert!(v.matches(&other, 0));

        // any of them
        v.join = Join::Any;
        v.conditions = vec![
            Condition::Context { name: "Release".into(), op: Cmp::Greater },
            Condition::State { name: "Draft".into() },
        ];
        assert!(v.matches(&atlas, 0));
        assert!(v.matches(&other, 0), "the state is one of them");
    }

    #[test]
    fn the_questions_about_contexts() {
        // in three contexts or more
        let three = fact("a.png", vec![
            ContextFact::new(1, "A", ContextKind::Project),
            ContextFact::new(2, "B", ContextKind::Client),
            ContextFact::new(3, "C", ContextKind::Language),
        ]);
        let one = fact("b.png", vec![ContextFact::new(1, "A", ContextKind::Project)]);
        let v = View { conditions: vec![Condition::ContextCount { cmp: Cmp::Greater, n: 3 }], ..View::default() };
        assert!(v.matches(&three, 0));
        assert!(!v.matches(&one, 0));

        // in no context at all
        let v = View { conditions: vec![Condition::Orphan], ..View::default() };
        assert!(!v.matches(&one, 0));
        assert!(v.matches(&fact("c.png", vec![]), 0));

        // in a state
        let v = View { conditions: vec![Condition::State { name: "Approved".into() }], ..View::default() };
        assert!(v.matches(&fact("d.png", vec![ContextFact::new(1, "Approved", ContextKind::State)]), 0));
        assert!(!v.matches(&fact("e.png", vec![ContextFact::new(1, "Approved", ContextKind::Project)]), 0), "a project is not a state");
    }

    #[test]
    fn changed_today() {
        let now = 1_700_000_000_000;
        let start = View::start_of_today(now);
        let mut f = fact("a.png", vec![]);
        f.modified_ms = now - 1000;
        let v = View { conditions: vec![Condition::Changed { since: start }], ..View::default() };
        assert!(v.matches(&f, now));
        f.modified_ms = start - 1;
        assert!(!v.matches(&f, now), "yesterday");
        // a file whose date is unknown is not "changed today"
        f.modified_ms = 0;
        assert!(!v.matches(&f, now));
    }

    #[test]
    fn the_file_round_trips_and_is_repaired() {
        let dir = temp("round");
        let path = dir.join("views.json");
        assert_eq!(ViewsFile::load(&path), LoadOutcome::Missing);
        let mut f = ViewsFile::default();
        let a = f.add(View { name: "release".into(), folder: PathBuf::from(r"C:\Work"), ..View::default() });
        assert_eq!(a, 1);
        f.save(&path).unwrap();
        let LoadOutcome::Loaded(back) = ViewsFile::load(&path) else { panic!("not loaded") };
        assert_eq!(back, f);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"version\": 1") && text.contains("release"), "{text}");

        // ids that clash are given new ones
        std::fs::write(&path, "{\"version\": 1, \"next_id\": 1, \"views\": [{\"id\": 5, \"name\": \"a\"}, {\"id\": 5, \"name\": \"b\"}]}").unwrap();
        let LoadOutcome::Loaded(f) = ViewsFile::load(&path) else { panic!() };
        assert_eq!(f.views.iter().map(|v| v.id).collect::<Vec<_>>(), [5, 6]);
        assert_eq!(f.next_id, 7);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_broken_file_is_moved_aside_and_reported() {
        let dir = temp("corrupt");
        let path = dir.join("views.json");
        std::fs::write(&path, "{ \"views\": [ {oops").unwrap();
        let LoadOutcome::Corrupt { moved_to, reason } = ViewsFile::load(&path) else { panic!("not corrupt") };
        assert!(!reason.is_empty());
        assert!(moved_to.expect("renamed").exists());
        assert!(!path.exists());
        assert_eq!(ViewsFile::load(&path), LoadOutcome::Missing);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn editing_the_list() {
        let mut f = ViewsFile::default();
        let a = f.add(View { name: "a".into(), ..View::default() });
        let b = f.add(View { name: "b".into(), ..View::default() });
        assert_eq!([a, b], [1, 2]);
        assert_eq!(f.put(View { id: b, name: "B".into(), ..View::default() }), b);
        assert_eq!(f.view(b).unwrap().name, "B");
        f.remove(b);
        assert!(f.view(b).is_none());
        assert_eq!(f.add(View::default()), 3);
    }
}
