//! The list of the phone's Notes screen: the start of each note, enough for its row. Whole notes would weigh
//! megabytes, more than the Relay lets through at once; the phone asks for a note's text when it opens it.

use serde::Serialize;

use crate::{domain::SessionNote, state::AppState};

/// The most notes a list carries; searching finds the ones past it.
const MAX_NOTES: usize = 300;
const PREVIEW_CHARS: usize = 240;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteList {
    pub notes: Vec<NotePreview>,
    /// How many notes match, listed or not.
    pub total: usize,
    /// Every project with a note, whatever the filters.
    pub projects: Vec<String>,
}

/// A note with only the start of its body, and how much of its checklist is done.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotePreview {
    #[serde(flatten)]
    pub note: SessionNote,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tasks: Option<TaskProgress>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct TaskProgress {
    pub done: usize,
    pub total: usize,
}

pub fn browse(state: &AppState, project: Option<&str>, kind: Option<&str>, query: &str) -> Result<NoteList, String> {
    let given = |value: Option<&str>| value.map(str::trim).filter(|value| !value.is_empty()).map(str::to_string);
    let (project, kind, query) = (given(project), given(kind), given(Some(query)));
    let all = state.list_notes(None, None, None)?;
    let mut projects: Vec<String> = Vec::new();
    for note in &all {
        if let Some(project) = note.project.as_ref().filter(|project| !projects.contains(project)) {
            projects.push(project.clone());
        }
    }
    let notes = if project.is_none() && kind.is_none() && query.is_none() {
        all
    } else {
        state.list_notes(project.as_deref(), query.as_deref(), kind.as_deref())?
    };
    let total = notes.len();
    Ok(NoteList { notes: notes.into_iter().take(MAX_NOTES).map(preview).collect(), total, projects })
}

fn preview(mut note: SessionNote) -> NotePreview {
    let tasks = task_progress(&note.body);
    if let Some((end, _)) = note.body.char_indices().nth(PREVIEW_CHARS) {
        note.body.truncate(end);
    }
    NotePreview { note, tasks }
}

/// The checklist items (`- [ ] text`) of a note, as `noteTaskProgress` counts them in the desktop's list.
fn task_progress(body: &str) -> Option<TaskProgress> {
    let mut progress = TaskProgress { done: 0, total: 0 };
    for line in body.lines() {
        let Some(item) = line.trim_start().strip_prefix(['-', '*', '+']).filter(|rest| rest.starts_with(char::is_whitespace)) else {
            continue;
        };
        match item.trim_start().get(..3) {
            Some("[ ]") => progress.total += 1,
            Some("[x]" | "[X]") => {
                progress.total += 1;
                progress.done += 1;
            }
            _ => {}
        }
    }
    (progress.total > 0).then_some(progress)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::domain::SessionNoteLinks;

    #[test]
    fn a_list_carries_the_start_of_each_note_and_its_progress() {
        let state = AppState::new(Path::new(":memory:")).unwrap();
        let save = |title: &str, body: &str, kind: &str, project: &str| {
            let links = SessionNoteLinks { project: Some(project.into()), tags: Some(vec!["casa".into()]), ..Default::default() };
            state.save_session_note(None, None, title, body, kind, false, links, None).unwrap()
        };
        let long = format!("- [x] feito\n- [ ] falta\n  * [X] dentro\n{}", "ação ".repeat(400));
        let saved = save("Longa", &long, "note", "/p/um");
        std::thread::sleep(std::time::Duration::from_millis(2));
        save("Plano", "Só texto [x]", "plan", "/p/dois");

        let list = browse(&state, None, Some(""), "").unwrap();
        assert_eq!((list.total, list.projects.len()), (2, 2));
        let listed = list.notes.iter().find(|item| item.note.id == saved.id).unwrap();
        assert_eq!(listed.note.body.chars().count(), PREVIEW_CHARS);
        assert_eq!(listed.tasks, Some(TaskProgress { done: 2, total: 3 }));
        assert_eq!(state.note(&saved.id).unwrap().body, long.trim(), "the note itself comes whole");

        // The search reads the whole note, and every project stays on offer.
        let found = browse(&state, Some("/p/um"), Some("note"), "ação").unwrap();
        assert_eq!((found.total, found.projects.len()), (1, 2));
        let plans = browse(&state, None, Some("plan"), "").unwrap();
        assert_eq!((plans.total, plans.notes[0].tasks.is_none()), (1, true));

        let row = serde_json::to_value(listed).unwrap();
        assert_eq!((row["title"].as_str(), row["tasks"]["total"].as_u64()), (Some("Longa"), Some(3)));
    }
}
