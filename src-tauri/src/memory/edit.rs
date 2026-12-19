//! What the settings page shows and changes, and what the pet brings up (`topic`).

use super::events::known;
use super::notes::{default_about, put_before, Dropped, Line, Note, Portrait, Store};
use super::parse::{note_path, one_line, plain};
use super::{cfg, changed, on, with, DREAMING, FORGETS, MANUAL, MILESTONES, OPEN, PORTRAIT_MINE_MAX};
use crate::lock::Locked;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use tauri::AppHandle;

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
            // The night's too: a click meanwhile is turned away, and the page shows it under way.
            "dreaming": MANUAL.load(Ordering::SeqCst) || DREAMING.load(Ordering::SeqCst),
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
    fn bring_back(&mut self, note: Note) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::chat::read;
    use crate::memory::notes::{Ask, State};
    use crate::memory::testing::*;
    use crate::memory::{BEFORE_MAX, PORTRAIT};
    use crate::store;

    #[test]
    fn what_the_user_writes_of_themselves_is_theirs() {
        let mut s = store_in("portrait");
        look_back(&mut s, "加 关于用户：在做独立游戏\n加 习惯/作息：常熬夜\n加 习惯/作息：午睡", "2026-12-01");
        let (_, seen) = s.numbered(true);
        s.tidy("== 画像\n做游戏的人。", &seen, "2026-12-02").unwrap();
        let write = |text: &str| Edit::Portrait { text: text.into(), day: TODAY.into() };
        // Saved as it was, it is still the pet's.
        s.edit(write(" 做游戏的人。\n"));
        assert_eq!(s.state.portrait, Portrait { text: "做游戏的人。".into(), day: "2026-12-02".into(), mine: false });
        // Written by them, all of it: neither putting the notes in order nor forgetting a line
        // changes it, nor undoing what was done to the notes before.
        let mine = "我做游戏。\n".repeat(200);
        let (_, seen) = s.numbered(false);
        s.make_change("删 3", &seen, TODAY);
        s.edit(write(&mine));
        assert!(s.unchange());
        let (_, seen) = s.numbered(true);
        s.tidy("== 画像\n熬夜的人。", &seen, TODAY).unwrap();
        look_back(&mut s, "删 2", TODAY);
        assert_eq!(s.state.portrait, Portrait { text: mine.trim().into(), day: TODAY.into(), mine: true });
        // Deleted, the pet writes it again the next time, unless it is brought back.
        s.state.changes = 0;
        s.edit(write(""));
        assert!(s.state.portrait == Portrait::default() && s.state.changes > 0);
        assert_eq!(s.dropped.as_ref().map(Dropped::path), Some(PORTRAIT));
        s.edit(Edit::Undo);
        assert!(s.state.portrait.mine && s.dropped.is_none());
        // Not over one they wrote since.
        s.edit(write(""));
        s.edit(write("只做游戏。"));
        s.edit(Edit::Undo);
        assert_eq!(s.state.portrait.text, "只做游戏。");
        // Nor one of the pet's that may tell of what is forgotten since.
        s.state.portrait.mine = false;
        s.edit(write(""));
        look_back(&mut s, "删 1", TODAY);
        s.edit(Edit::Undo);
        assert_eq!(s.state.portrait, Portrait::default());
        // Nor over one the pet wrote since, putting the notes in order.
        s.state.portrait = Portrait { text: "旧的。".into(), day: TODAY.into(), mine: false };
        s.edit(write(""));
        let (_, seen) = s.numbered(true);
        s.tidy("== 画像\n新的。", &seen, TODAY).unwrap();
        s.edit(Edit::Undo);
        assert_eq!(s.state.portrait.text, "新的。");
        // As long as they like, up to a point.
        s.edit(write(&"长".repeat(PORTRAIT_MINE_MAX + 50)));
        assert_eq!(s.state.portrait.text.chars().count(), PORTRAIT_MINE_MAX);
        // Read back as it was kept, and as versions before kept it.
        s.edit(write("只做游戏。"));
        written(&mut s);
        assert_eq!(store::load::<State>(&s.dir.join("state.json")).portrait, s.state.portrait);
        let old: State =
            serde_json::from_str(r#"{"portrait":"做游戏的人。","portraitDay":"2026-12-02","lastTidied":1765000000000}"#).unwrap();
        assert_eq!(old.portrait, Portrait { text: "做游戏的人。".into(), day: "2026-12-02".into(), mine: false });
        assert_eq!(old.last_tidied, 1765000000000);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn the_user_starts_a_note() {
        let mut s = store_in("start");
        let write = |path: &str, lines: &[&str]| Edit::Write {
            path: path.into(),
            lines: lines.iter().map(|t| t.to_string()).collect(),
            was: Vec::new(),
            day: TODAY.into(),
        };
        // One of the kinds with nothing in it yet; one under a name of theirs, as it is kept.
        s.edit(write("偏好", &["回答短一点", " "]));
        s.edit(write("人/ 妈妈 ", &["住在老家"]));
        // Not one of the kinds, or with nothing in it: no note.
        s.edit(write("杂事", &["什么都记"]));
        s.edit(write("习惯/作息", &["  "]));
        assert_eq!(notes(&s), ["偏好: 回答短一点", "人/妈妈: 住在老家"]);
        let first = &s.state.notes[0];
        assert!(first.about == default_about("偏好") && first.updated == TODAY && first.lines[0].mine);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn a_note_the_user_names_is_the_one_written_to() {
        let mut s = store_in("named");
        let write = |path: &str, lines: &[&str], was: &[&str]| Edit::Write {
            path: path.into(),
            lines: lines.iter().map(|t| t.to_string()).collect(),
            was: was.iter().map(|t| t.to_string()).collect(),
            day: TODAY.into(),
        };
        // A name with a colon is kept without it: what a model writes about the note after
        // that colon still goes into it, not into a note named up to the colon.
        s.edit(write("在忙/考研：数学", &["每天两套题"], &[]));
        assert_eq!(notes(&s), ["在忙/考研数学: 每天两套题"]);
        assert_eq!(look_back(&mut s, "加 在忙/考研数学：周末模考\n说明 在忙/考研数学：数学怎么复习", TODAY), 2);
        assert_eq!(notes(&s), ["在忙/考研数学: 每天两套题 | 周末模考"]);
        assert_eq!(s.state.notes[0].about, "数学怎么复习");
        // Named as one that is there, with spaces around the name: what was written goes after
        // what it has, once.
        s.edit(write("人/妈妈", &["住在老家"], &[]));
        s.edit(write("人/ 妈妈 ", &["爱打电话", "住在老家"], &[]));
        s.edit(write("人/妈妈* ", &["  "], &[]));
        assert_eq!(notes(&s)[1], "人/妈妈: 住在老家 | 爱打电话");
        // Started from lines there when the user began, gone since with their note (forgotten
        // in a chat meanwhile): only what the user added.
        s.edit(write("习惯/作息", &["早睡", "晚起"], &["早睡"]));
        s.edit(write("习惯/吃", &["不吃辣"], &["不吃辣"]));
        assert_eq!(notes(&s)[2..], ["习惯/作息: 晚起"]);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn the_user_edits_and_deletes_notes() {
        let mut s = store_in("edit");
        look_back(&mut s, "加 习惯/吃：不吃香菜\n加 习惯/吃：爱喝茶", "2026-12-01");
        let texts = |l: &[&str]| l.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let write =
            |lines: &[&str], was: &[&str]| Edit::Write {
                path: "习惯/吃".into(), lines: texts(lines), was: texts(was), day: TODAY.into()
            };
        // Noted while the user was writing: it stays.
        look_back(&mut s, "加 习惯/吃：爱吃甜", "2026-12-02");
        s.edit(write(&["爱喝茶", "  ", "爱吃辣"], &["不吃香菜", "爱喝茶"]));
        let lines: Vec<(&str, &str, bool)> = s.state.notes[0].lines.iter().map(|l| (l.text.as_str(), l.day.as_str(), l.mine)).collect();
        assert_eq!(lines, [("爱喝茶", "2026-12-01", false), ("爱吃辣", TODAY, true), ("爱吃甜", "2026-12-02", false)]);
        // Deleted, and brought back.
        s.edit(Edit::Drop { path: "习惯/吃".into() });
        assert!(s.state.notes.is_empty());
        s.edit(Edit::Undo);
        assert_eq!(notes(&s), ["习惯/吃: 爱喝茶 | 爱吃辣 | 爱吃甜"]);
        // Changed in a chat while the user was writing: as the chat left it, not written back
        // as the user's.
        look_back(&mut s, "改 1：爱喝绿茶", TODAY);
        s.edit(write(&["爱喝茶", "爱吃辣", "爱吃甜", "爱吃酸"], &["爱喝茶", "爱吃辣", "爱吃甜"]));
        assert_eq!(notes(&s), ["习惯/吃: 爱吃辣 | 爱吃甜 | 爱吃酸 | 爱喝绿茶"]);
        assert!(!s.state.notes[0].lines[3].mine);
        // Written empty is deleted too, all of it to bring back.
        s.edit(write(&[], &["爱吃辣", "爱吃甜", "爱吃酸", "爱喝绿茶"]));
        assert!(s.state.notes.is_empty() && matches!(&s.dropped, Some(Dropped::Note(n)) if n.lines.len() == 4));
        // Started again before it was brought back: what it had goes back into it.
        look_back(&mut s, "加 习惯/吃：爱吃苦\n加 习惯/吃：爱吃甜。", TODAY);
        s.edit(Edit::Undo);
        assert_eq!(notes(&s), ["习惯/吃: 爱吃辣 | 爱吃酸 | 爱喝绿茶 | 爱吃苦 | 爱吃甜。"]);
        // As much of 以前 as is kept, the latest last; what it was about, over the default.
        let old = |i: usize| Line::new(&format!("旧事{i}"), TODAY);
        let lines = vec![Line::new("一起熬过夜", TODAY)];
        let before = (0..BEFORE_MAX).map(old).collect();
        s.dropped = Some(Dropped::Note(Note { path: "我们".into(), about: "熬夜的事".into(), lines, before, ..Note::default() }));
        look_back(&mut s, "加 我们：一起看过海", TODAY);
        s.note_mut("我们").unwrap().before.push(Line::new("新的旧事", TODAY));
        s.edit(Edit::Undo);
        let us = s.note("我们").unwrap();
        assert_eq!((us.about.as_str(), us.lines.len(), us.before.len()), ("熬夜的事", 2, BEFORE_MAX));
        assert_eq!((us.before[0].text.as_str(), us.before[BEFORE_MAX - 1].text.as_str()), ("旧事1", "新的旧事"));
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn what_the_user_wrote_stays_as_they_wrote_it() {
        let mut s = store_in("mine");
        look_back(&mut s, "加 偏好：回答短一点\n加 偏好：多用表情", TODAY);
        let texts = |l: &[&str]| l.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let lines = texts(&["别叫我宝宝", "回答短一点", "多用表情"]);
        s.edit(Edit::Write { path: "偏好".into(), lines, was: texts(&["回答短一点", "多用表情"]), day: TODAY.into() });
        // Changed only by what they say in a chat, and theirs still; not put in order.
        assert_eq!(look_back(&mut s, "改 1：叫我老板\n改 2：回答要短", TODAY), 2);
        assert!(s.state.notes[0].lines[0].mine && !s.state.notes[0].lines[1].mine);
        let (_, seen) = s.numbered(true);
        s.tidy("并 1 3：叫老板，多用表情\n旧 1\n移 1 → 我们", &seen, TODAY).unwrap();
        assert_eq!(notes(&s), ["偏好: 叫我老板 | 回答要短 | 多用表情"]);
        // Forgetting it is the user's to ask, in a chat too.
        assert_eq!(look_back(&mut s, "删 1", TODAY), 1);
        assert_eq!(notes(&s), ["偏好: 回答要短 | 多用表情"]);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn a_note_with_only_before_goes_when_that_is_forgotten() {
        let mut s = store_in("only-before");
        let was = Line { became: "午睡".into(), ..Line::new("早睡", TODAY) };
        let note = |path: &str, lines: Vec<Line>, before: Vec<Line>| Note { path: path.into(), lines, before, ..Note::default() };
        s.state.notes = vec![note("习惯/作息", vec![], vec![was]), note("习惯/吃", vec![Line::new("午睡", TODAY)], vec![])];
        // The line it said before is forgotten along with what it became, in another note.
        s.edit(Edit::Write {
            path: "习惯/吃".into(), lines: vec!["不吃香菜".into()], was: vec!["午睡".into()], day: TODAY.into()
        });
        assert_eq!(notes(&s), ["习惯/吃: 不吃香菜"]);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }

    #[test]
    fn what_was_before_is_kept_for_a_while() {
        let mut s = store_in("before");
        look_back(&mut s, "加 习惯/作息：0", TODAY);
        for i in 1..=25 {
            look_back(&mut s, &format!("改 1：{i}"), TODAY);
        }
        let n = &s.state.notes[0];
        assert_eq!((n.lines[0].text.as_str(), n.before.len(), n.before[0].text.as_str()), ("25", BEFORE_MAX, "5"));
        assert!(read(&["习惯/作息"]).contains("记忆已经关掉了"));
        // Forgotten, with all it said before; what was put away for being over stays.
        look_back(&mut s, "加 习惯/作息：早睡\n加 习惯/作息：午睡", TODAY);
        s.put_away("习惯/作息", "早睡", TODAY);
        assert_eq!(look_back(&mut s, "删 1", TODAY), 1);
        let n = &s.state.notes[0];
        let before: Vec<&str> = n.before.iter().map(|l| l.text.as_str()).collect();
        assert_eq!((notes(&s)[0].as_str(), before), ("习惯/作息: 午睡", vec!["早睡"]));
        // What is under 以前 is shown when looking back at a chat, to be forgotten if asked, and
        // not changed.
        assert!(s.numbered(false).0.contains("2. 早睡（以前）") && !s.numbered(true).0.contains("早睡"));
        assert_eq!(look_back(&mut s, "改 2：早起", TODAY), 0);
        assert_eq!(look_back(&mut s, "删 2", TODAY), 1);
        assert!(s.state.notes[0].before.is_empty());
        // And 以前 can be cleared: forgotten, as when each line is.
        look_back(&mut s, "改 1：午睡一小时", TODAY);
        assert_eq!(s.state.notes[0].before.len(), 1);
        let ask = |about: &str| Ask { text: "还午睡吗？".into(), day: TODAY.into(), about: about.into() };
        (s.state.asks, s.state.portrait.text) = (vec![ask("午睡"), ask("午睡一小时")], "爱午睡的人。".into());
        let forgot = s.forgot;
        s.edit(Edit::Clear { path: "习惯/作息".into() });
        let st = &s.state;
        assert!(st.notes[0].before.is_empty() && st.portrait.text.is_empty() && s.forgot > forgot);
        assert_eq!(st.asks.iter().map(|a| a.about.as_str()).collect::<Vec<_>>(), ["午睡一小时"]);
        std::fs::remove_dir_all(&s.dir).unwrap();
    }
}
