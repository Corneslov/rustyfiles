//! The saved views: a place and a question. A view is not a folder: it is the files of a folder
//! that answer a question the user wrote once ("everything for the release", "the documents
//! without a tag", "the pictures in no project at all"), and it answers it again every time it is
//! looked at.
//!
//! The questions are the rules' own (`rf_core::organize::Condition`), so a view can ask what a
//! rule asks: the name, the extension, the kind, the size, the age, the context the file is in,
//! how many contexts it is in, its state, whether it has any context at all, and when it was
//! changed.
//!
//! The file is `views.json` in the settings folder, written whole through a temporary file, the
//! same way the rules file is: a file that cannot be read is never replaced by an empty list, it
//! is renamed aside and the caller is told.

use std::path::PathBuf;

use gpui_kit::*;

use rf_core::views::{LoadOutcome, View, ViewsFile};

pub struct Views(pub ViewsFile);
impl Global for Views {}

fn path() -> Option<PathBuf> {
    crate::settings::app_dir().map(|d| d.join("views.json"))
}

/// Reads the views at start-up. A file that cannot be read is kept as it is (the app writes
/// nothing over it) and the views are empty.
pub fn load() -> Views {
    let file = match path().map(|p| ViewsFile::load(&p)) {
        Some(LoadOutcome::Loaded(f)) => f,
        Some(LoadOutcome::Corrupt { moved_to, reason }) => {
            log::warn!("views.json is unreadable ({reason}); kept as {moved_to:?}");
            ViewsFile::default()
        }
        Some(LoadOutcome::Unreadable { reason }) => {
            log::warn!("views.json cannot be read: {reason}");
            ViewsFile::default()
        }
        Some(LoadOutcome::Missing) | None => ViewsFile::default(),
    };
    Views(file)
}

/// The views as they are now.
pub fn views(cx: &App) -> Vec<View> {
    cx.try_global::<Views>().map(|v| v.0.views.clone()).unwrap_or_default()
}

/// The view with this id.
pub fn view(cx: &App, id: u32) -> Option<View> {
    cx.try_global::<Views>().and_then(|v| v.0.view(id).cloned())
}

/// Changes the views and writes them.
pub fn update(cx: &mut App, f: impl FnOnce(&mut ViewsFile)) {    let Some(p) = path() else { return };
    static GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    cx.update_global::<Views, _>(|v, _| f(&mut v.0));
    let snapshot = cx.global::<Views>().0.clone();
    let seq = GEN.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        if GEN.load(std::sync::atomic::Ordering::SeqCst) != seq {
            return;
        }
        if let Err(e) = snapshot.save(&p) {
            log::warn!("views save: {e}");
        }
    });
    cx.refresh_windows();
}

#[cfg(test)]
mod tests;
