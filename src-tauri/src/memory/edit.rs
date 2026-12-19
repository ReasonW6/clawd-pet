//! What the settings page shows and changes, and what the pet brings up (`topic`).

use super::*;

// ---------------------------------------------------------------- topics and settings

/// Something to bring up by itself on `day`: what it picked to ask about the last time it put
/// the notes in order, or, with `wonder`, a question about the user while it knows little.
pub fn topic(day: &str, wonder: bool) -> Option<String> {
    let config = cfg();
    if !on(&config) || !config.memory.proactive {
        return None;
    }
    with(|s| s.topic(day, wonder)).flatten()
}

/// Everything the settings page shows.
pub fn snapshot(day: &str) -> Value {
    with(|s| {
        let st = &s.state;
        let mut milestones: Vec<(&String, &String)> = st.bond.milestones.iter().collect();
        milestones.sort_by(|a, b| a.1.cmp(b.1));
        let names: Vec<Value> = milestones
            .iter()
            .map(|(id, day)| {
                let name = match id.as_str() {
                    "first-chat" => "第一次聊天".to_string(),
                    id => MILESTONES.iter().find(|m| m.1 == id).map_or(id.to_string(), |m| format!("认识满 {} 天", m.0)),
                };
                json!({ "name": name, "day": day })
            })
            .collect();
        json!({
            "notes": st.notes,
            "met": !st.bond.first_met.is_empty(),
            "known": known(&st.bond, day),
            "days": st.bond.days,
            "chats": st.bond.chats,
            "tasks": st.bond.tasks,
            "milestones": names,
            "lastDream": st.last_dream,
            "lastTidied": st.last_tidied,
            "lastError": st.last_error,
            "portrait": st.portrait.text,
            "portraitDay": st.portrait.day,
            "portraitMine": st.portrait.mine,
            "dreaming": MANUAL.load(Ordering::SeqCst),
            // What was deleted in the settings that "undo" brings back.
            "undo": s.dropped.as_ref().map(Dropped::path),
            // The last change asked for in words can still be undone.
            "unchange": s.unchange.as_ref().is_some_and(|(_, after)| after.notes == st.notes),
        })
    })
    .unwrap_or(Value::Null)
}

/// What the settings page does to the notes.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Edit {
    /// The note at `path` written over, a thing a line, by the user who saw it say `was`:
    /// lines as they were keep their day, the rest get `day`; lines noted since stay.
    Write {
        path: String,
        lines: Vec<String>,
        #[serde(default)]
        was: Vec<String>,
        day: String,
    },
    /// The note at `path` deleted.
    Drop { path: String },
    /// What the note at `path` said before (以前) forgotten.
    Clear { path: String },
    /// What the pet makes of the user, written by the user on `day`: theirs from then on. Empty,
    /// it is deleted, for the pet to write the next time it puts the notes in order.
    Portrait { text: String, day: String },
    /// Brings back the last one deleted.
    Undo,
    /// Forgets everything: the notes, the bond, the days.
    Forget,
}

pub fn edit(app: &AppHandle, edit: Edit) {
    let forget = matches!(edit, Edit::Forget);
    // Forgetting goes with memory off, too.
    if !on(&cfg()) && !forget {
        return;
    }
    with(|s| {
        if forget {
            FORGETS.fetch_add(1, Ordering::SeqCst);
        }
        s.edit(edit);
    });
    // A change goes to the next chat: the one open goes on with what it was told, and what the
    // provider has cached of it stays good. Forgetting everything is for now, though.
    if forget {
        OPEN.locked().told = None;
    }
    changed(app);
}

impl Store {
    pub(super) fn edit(&mut self, edit: Edit) {
        match edit {
            Edit::Write { path, lines, was, day } => {
                // One not there yet is started, if it is one of the kinds: one with nothing
                // in it, written in the settings or under a name of the user's.
                if self.note(&path).is_none() {
                    let Some(path) = note_path(&path) else { return };
                    // Not lines there when the user began and gone since (forgotten in a chat
                    // meanwhile, and the note with them): left as the chat left them.
                    let texts: Vec<String> = lines.iter().map(|l| one_line(l)).filter(|l| !l.is_empty() && !was.contains(l)).collect();
                    // Named as one that is there (with spaces or marks around the name): what
                    // was written goes after what it has.
                    if let Some(note) = self.note(&path) {
                        let mut all: Vec<String> = note.lines.iter().map(|l| l.text.clone()).collect();
                        let had = all.len();
                        for text in texts {
                            if !all.contains(&text) {
                                all.push(text);
                            }
                        }
                        if all.len() == had {
                            return;
                        }
                        return self.edit(Edit::Write { path, lines: all, was, day });
                    }
                    let lines: Vec<Line> = texts.iter().map(|l| Line { mine: true, ..Line::new(l, &day) }).collect();
                    if lines.is_empty() {
                        return;
                    }
                    let about = default_about(&path).to_owned();
                    self.state.notes.push(Note { path, about, lines, before: Vec::new(), updated: day });
                    self.state.changes += 1;
                    return self.save();
                }
                let Some(note) = self.note_mut(&path) else { return };
                let mut kept = std::mem::take(&mut note.lines);
                let mut written: Vec<Line> = Vec::new();
                for text in lines.iter().map(|l| one_line(l)).filter(|l| !l.is_empty()) {
                    match kept.iter().position(|k| k.text == text) {
                        Some(i) => written.push(kept.remove(i)),
                        // There when the user began and gone since (changed or forgotten in a
                        // chat meanwhile): left as the chat left it.
                        None if was.contains(&text) => {}
                        None => written.push(Line { mine: true, ..Line::new(&text, &day) }),
                    }
                }
                // Noted while the user was writing: not theirs to have left out.
                let (came, gone): (Vec<Line>, Vec<Line>) = kept.into_iter().partition(|l| !was.contains(&l.text));
                written.extend(came);
                // Written empty, it is deleted, and can be brought back.
                if written.is_empty() {
                    note.lines = gone;
                    return self.edit(Edit::Drop { path });
                }
                note.lines = written;
                note.updated = day;
                self.state.changes += 1;
                // Left out: forgotten, with all that is kept of it.
                for line in &gone {
                    self.forget_line(&line.text);
                }
            }
            Edit::Drop { path } => {
                let Some(i) = self.state.notes.iter().position(|n| n.path == path) else { return };
                let note = self.state.notes.remove(i);
                // As forgotten, but for the note itself, which "undo" brings back.
                for line in &note.lines {
                    self.forget_line(&line.text);
                }
                self.dropped = Some(Dropped::Note(note));
            }
            Edit::Clear { path } => {
                let Some(note) = self.note_mut(&path) else { return };
                // Forgotten, as each line would be: what was made of the user or is to be asked
                // may tell of them.
                for line in std::mem::take(&mut note.before) {
                    self.forget_line(&line.text);
                }
            }
            Edit::Portrait { text, day } => {
                let text: String = text.trim().chars().take(PORTRAIT_MINE_MAX).collect();
                let text = text.trim_end();
                let st = &mut self.state;
                // Saved as it was: still whose it was.
                if text == st.portrait.text {
                    return;
                }
                if text.is_empty() {
                    self.dropped = Some(Dropped::Portrait(std::mem::take(&mut st.portrait)));
                    st.changes += 1;
                } else {
                    st.portrait = Portrait { text: text.to_owned(), day, mine: true };
                    // One deleted before isn't brought back over it.
                    self.dropped.take_if(|d| matches!(d, Dropped::Portrait(_)));
                }
            }
            Edit::Undo => match self.dropped.take() {
                Some(Dropped::Note(note)) => self.bring_back(note),
                Some(Dropped::Portrait(was)) => self.state.portrait = was,
                None => return,
            },
            Edit::Forget => return self.forget(),
        }
        // A note left with nothing in it: one that had only 以前 (cleared, or forgotten with a
        // line it became). Looking back at a chat leaves this to `changed`, after all its
        // steps: a line taken out and one added to the same note there keep its note.
        self.state.notes.retain(|n| !n.is_empty());
        self.save();
    }

    /// Puts a deleted note back.
    pub(super) fn bring_back(&mut self, note: Note) {
        let Some(now) = self.note_mut(&note.path) else { return self.state.notes.push(note) };
        // Started again meanwhile: what it had goes back into it, before what is new, and as
        // much of 以前 as is kept.
        let mut lines: Vec<Line> = note.lines.into_iter().filter(|l| !now.lines.iter().any(|n| plain(&n.text) == plain(&l.text))).collect();
        lines.append(&mut now.lines);
        now.lines = lines;
        let new = std::mem::take(&mut now.before);
        now.before = note.before.into_iter().filter(|l| !new.iter().any(|n| n.text == l.text)).collect();
        for line in new {
            put_before(now, line);
        }
        if now.about.is_empty() || now.about == default_about(&now.path) {
            now.about = note.about;
        }
    }
}
