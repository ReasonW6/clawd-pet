//! How many tokens Claude Code used and when, for the settings page's recap: counted from its
//! transcripts (`~/.claude/projects`), which have them by message. Only when the page asks, and
//! once it has, every day: there may be gigabytes of them, so after the first time only what was
//! added since is read, the pet started anew too.
//!
//! Nothing but numbers is kept, in `~/.clawd-pet/tokens.json`: Claude Code deletes old
//! transcripts (after 30 days unless told otherwise), and what was counted of them stays. By
//! quarters of an hour since 1970, which the page puts into the user's own days (ui/tokens.js):
//! every time zone is whole quarters off. With them, how far each transcript was read, by the
//! hash of its path, and the messages of the last days, by the hashes of their ids.

use crate::lock::Locked;
use crate::memory::day_number;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

/// As long as the recap keeps its days (recap.rs).
const KEEP_DAYS: u32 = 190;
const QUARTERS_A_DAY: u32 = 96;
/// How long a message is kept by its id. Its blocks come within seconds, and one from longer ago
/// that comes again (in a session branched off another) can't make its quarter count more.
const RECENT_DAYS: u32 = 2;

/// Tokens sent as new, written to the cache, read from it, and what came back.
type Count = [u64; 4];

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    slots: BTreeMap<u32, Count>,
    seen: Seen,
}

/// What was read of the transcripts.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Seen {
    /// How far each was read, by the hash of its path (`key`): which folders the user works in
    /// isn't written down.
    #[serde(rename = "read")]
    files: HashMap<u64, u64>,
    /// Each message of the last days by the hash of its id, with when it came and what it took.
    /// A message is several records in a transcript, one for each of its blocks, and a session
    /// branched off another has its messages over again in its own.
    messages: HashMap<u64, (u32, [u32; 4])>,
}

/// What a transcript goes by in `Seen::files`.
fn key(path: &Path) -> u64 {
    crate::recap::hash(&path.to_string_lossy())
}

struct Store {
    path: PathBuf,
    kept: Kept,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);
static SAVER: crate::store::Saver = crate::store::Saver::new();

/// As the pet quits: waits for a write under way.
pub fn settle() {
    SAVER.settle();
}

pub fn load(path: PathBuf) {
    let kept = crate::store::load(&path);
    *STORE.locked() = Some(Store { path, kept });
}

/// Everything there is, up to now: `slots`, `[quarter, new, written, read, back]` each, oldest
/// first. The first time may take some seconds.
pub fn snapshot() -> Value {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() / 900) as u32;
    let from = now.saturating_sub(KEEP_DAYS * QUARTERS_A_DAY);
    let (slots, job) = {
        let mut store = STORE.locked();
        let Some(s) = store.as_mut() else { return json!({ "slots": [] }) };
        let read = s.kept.seen.read_all(&crate::hooks::claude_dir().join("projects"), from);
        let counted = s.kept.take(from);
        let forgot = s.kept.seen.forget(now.saturating_sub(RECENT_DAYS * QUARTERS_A_DAY));
        let job = (read || counted || forgot)
            .then(|| serde_json::to_string(&s.kept).ok())
            .flatten()
            .map(|text| (s.path.clone(), SAVER.number(), text));
        let slots: Vec<Value> = s.kept.slots.iter().map(|(q, [new, written, read, back])| json!([q, new, written, read, back])).collect();
        (slots, job)
    };
    // Not written, it goes along with the next (logged in `store::write`).
    if let Some((path, n, text)) = job {
        SAVER.write(n, &path, &text, || {});
    }
    json!({ "slots": slots })
}

/// On the first thing the recap counts in a day: whoever looked at them once has them counted
/// on, so none go with the transcripts Claude Code deletes before they look again.
pub fn new_day() {
    // All of it in a thread of its own: a count under way holds the lock for as long as it takes.
    std::thread::spawn(|| {
        let wanted = STORE.locked().as_ref().is_some_and(|s| !s.kept.slots.is_empty());
        if wanted {
            snapshot();
        }
    });
}

impl Kept {
    /// Takes over what was counted, and lets go of what is older than `from`. Where a transcript
    /// is gone by now there is less to count than there was: what was counted then stays. Whether
    /// anything changed.
    fn take(&mut self, from: u32) -> bool {
        let mut fresh: BTreeMap<u32, Count> = BTreeMap::new();
        for (at, count) in self.seen.messages.values() {
            let slot = fresh.entry(*at).or_default();
            for (sum, n) in slot.iter_mut().zip(count) {
                *sum += u64::from(*n);
            }
        }
        let all = |c: &Count| c.iter().sum::<u64>();
        let had = self.slots.len();
        self.slots.retain(|at, _| *at >= from);
        let mut changed = self.slots.len() != had;
        for (at, count) in fresh.into_iter().filter(|(at, count)| *at >= from && all(count) > 0) {
            let slot = self.slots.entry(at).or_default();
            if all(&count) > all(slot) {
                *slot = count;
                changed = true;
            }
        }
        changed
    }
}

impl Seen {
    /// Reads on in every transcript under `dir`, those of subagents in folders of their own
    /// included. Links aren't followed. One not written to since `from` has nothing to count.
    /// Lets go of where those that are gone were read to. Whether anything changed.
    fn read_all(&mut self, dir: &Path, from: u32) -> bool {
        let had = std::mem::take(&mut self.files);
        let mut read = false;
        self.read_in(dir, from, &had, &mut read);
        read || self.files.len() != had.len()
    }

    fn read_in(&mut self, dir: &Path, from: u32, had: &HashMap<u64, u64>, read: &mut bool) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let (path, Ok(kind)) = (entry.path(), entry.file_type()) else { continue };
            if kind.is_dir() {
                self.read_in(&path, from, had, read);
            } else if kind.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("jsonl")) {
                let Ok(meta) = entry.metadata() else { continue };
                let written = meta.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok());
                if written.is_some_and(|t| t.as_secs() / 900 < u64::from(from)) {
                    continue;
                }
                let was = had.get(&key(&path)).copied();
                // Shorter than it was, it is another one by now.
                let at = was.filter(|at| *at <= meta.len()).unwrap_or(0);
                let end = if meta.len() > at { self.read(&path, at).unwrap_or(at) } else { at };
                *read |= was != Some(end);
                self.files.insert(key(&path), end);
            }
        }
    }

    /// Lets go of the messages that came before `before`. Whether there were any.
    fn forget(&mut self, before: u32) -> bool {
        let had = self.messages.len();
        self.messages.retain(|_, (when, _)| *when >= before);
        // All of 190 days, read the first time, may have taken megabytes: they go back.
        if self.messages.len() < self.messages.capacity() / 2 {
            self.messages.shrink_to_fit();
        }
        self.messages.len() != had
    }

    /// Reads the whole lines of `path` from `at` on; how far that went.
    fn read(&mut self, path: &Path, mut at: u64) -> std::io::Result<u64> {
        let mut file = std::fs::File::open(path)?;
        file.seek(SeekFrom::Start(at))?;
        let mut file = BufReader::with_capacity(1 << 18, file);
        let mut line = Vec::new();
        loop {
            line.clear();
            let n = file.read_until(b'\n', &mut line)?;
            // Still being written.
            if line.last() != Some(&b'\n') {
                return Ok(at);
            }
            at += n as u64;
            if let Some((id, when, count)) = std::str::from_utf8(&line).ok().and_then(used) {
                let m = self.messages.entry(id).or_insert((when, [0; 4]));
                m.0 = m.0.min(when);
                // The records of its first blocks may come before all of it is counted.
                for (had, n) in m.1.iter_mut().zip(count) {
                    *had = (*had).max(n);
                }
            }
        }
    }
}

#[derive(Deserialize)]
struct Record {
    #[serde(rename = "type")]
    kind: String,
    timestamp: String,
    message: Message,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    usage: Usage,
}

#[derive(Deserialize)]
struct Usage {
    input_tokens: Option<u32>,
    cache_creation_input_tokens: Option<u32>,
    cache_read_input_tokens: Option<u32>,
    output_tokens: Option<u32>,
}

/// Of a line with a message of Claude's: the hash of its id, when it came and what it took.
fn used(line: &str) -> Option<(u64, u32, [u32; 4])> {
    // Unescaped, so the record's own, and not text quoting one. Most lines are let go by this,
    // without their JSON being read.
    if !line.contains(r#""type":"assistant""#) || !line.contains(r#""output_tokens""#) {
        return None;
    }
    let r: Record = serde_json::from_str(line).ok().filter(|r: &Record| r.kind == "assistant")?;
    let u = r.message.usage;
    let count = [u.input_tokens, u.cache_creation_input_tokens, u.cache_read_input_tokens, u.output_tokens].map(|n| n.unwrap_or(0));
    // Each block of a message is a record of its own, so without the message's id there is no
    // telling which go together: such a record isn't counted.
    let id = r.message.id.filter(|id| !id.is_empty())?;
    Some((crate::recap::hash(&id), quarter(&r.timestamp)?, count))
}

/// The quarter of an hour since 1970 of "2026-12-14T03:21:45.123Z".
fn quarter(stamp: &str) -> Option<u32> {
    let (day, time) = stamp.strip_suffix('Z')?.split_once('T')?;
    let mut time = time.split(':').map(|n| n.parse::<u32>().ok());
    let (h, m) = (time.next()??, time.next()??);
    let day = u32::try_from(day_number(day)?).ok()?;
    (h < 24 && m < 60).then_some(day * QUARTERS_A_DAY + (h * 60 + m) / 15)
}

// ---------- commands ----------

/// The tokens Claude Code used (`snapshot`). Off the main thread: it may read for a while.
#[tauri::command(async)]
pub fn tokens_get() -> serde_json::Value {
    snapshot()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(id: &str, at: &str, count: [u32; 4]) -> String {
        let [new, written, read, back] = count;
        format!(
            r#"{{"parentUuid":null,"type":"assistant","uuid":"u","timestamp":"{at}","message":{{"id":"{id}","role":"assistant","content":[{{"type":"text","text":"嗯"}}],"usage":{{"input_tokens":{new},"cache_creation_input_tokens":{written},"cache_read_input_tokens":{read},"output_tokens":{back},"service_tier":null}}}}}}"#
        ) + "\n"
    }

    #[test]
    fn times_go_by_quarters_of_an_hour() {
        assert_eq!(quarter("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(quarter("1970-01-02T00:14:59Z"), Some(96));
        assert_eq!(quarter("1970-01-02T01:15:00.5Z"), Some(96 + 5));
        for bad in ["", "1970-01-01", "1970-01-01T25:00:00Z", "1970-01-01T01:00:00+08:00"] {
            assert_eq!(quarter(bad), None, "{bad}");
        }
    }

    #[test]
    fn every_message_counts_once() {
        let dir = std::env::temp_dir().join(format!("clawd-pet-tokens-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let agents = dir.join("C--code-pet").join("s1").join("subagents");
        std::fs::create_dir_all(&agents).unwrap();
        let main = dir.join("C--code-pet").join("s1.jsonl");
        // Two blocks of one message, the second counted in full; a user's line quoting one; half a line.
        let quoted =
            r#"{"type":"user","timestamp":"2026-12-14T03:00:00Z","message":{"content":"{\"type\":\"assistant\",\"output_tokens\":9}"}}"#
                .to_owned()
                + "\n";
        let first = said("a", "2026-12-14T03:01:00.000Z", [3, 100, 1000, 1]) + &said("a", "2026-12-14T03:16:00.000Z", [3, 100, 1000, 50]);
        let half = said("b", "2026-12-14T03:20:00.000Z", [1, 1, 1, 1]);
        std::fs::write(&main, first.clone() + &quoted + &half[..half.len() - 9]).unwrap();
        std::fs::write(agents.join("agent-1.jsonl"), said("c", "2026-12-14T03:02:00.000Z", [5, 0, 0, 5])).unwrap();
        // Branched off: what was said before is there again.
        std::fs::write(dir.join("C--code-pet").join("s2.jsonl"), &first).unwrap();

        let at = |s: &str| quarter(s).unwrap();
        let three = at("2026-12-14T03:00:00Z");
        let mut kept = Kept::default();
        assert!(kept.seen.read_all(&dir, 0));
        assert!(kept.take(0));
        assert_eq!(kept.slots, BTreeMap::from([(three, [8, 100, 1000, 55])]));
        // Nothing new: nothing to write.
        assert!(!kept.seen.read_all(&dir, 0));
        assert!(!kept.take(0));

        // The rest of the line came.
        std::fs::write(&main, first + &quoted + &half).unwrap();
        assert!(kept.seen.read_all(&dir, 0));
        assert!(kept.take(0));
        assert_eq!(kept.slots[&(three + 1)], [1, 1, 1, 1]);

        // The transcripts gone: what was counted stays, until it is old.
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(kept.seen.read_all(&dir, 0));
        assert!(kept.seen.files.is_empty());
        assert!(!kept.take(0));
        assert!(kept.seen.forget(u32::MAX));
        assert!(!kept.take(0));
        assert_eq!(kept.slots.len(), 2);
        assert!(kept.take(three + 1));
        assert_eq!(kept.slots.len(), 1);
    }

    #[test]
    fn a_pet_started_anew_reads_on_from_where_it_was() {
        let dir = std::env::temp_dir().join(format!("clawd-pet-tokens-anew-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let main = dir.join("s1.jsonl");
        let before = said("a", "2026-12-14T03:01:00Z", [1, 2, 3, 4]);
        std::fs::write(&main, &before).unwrap();
        let mut kept = Kept::default();
        kept.seen.read_all(&dir, 0);
        kept.take(0);
        // Long ago by now: only the count of it stays.
        kept.seen.forget(u32::MAX);
        let text = serde_json::to_string(&kept).unwrap();

        let mut kept: Kept = serde_json::from_str(&text).unwrap();
        assert_eq!(kept.seen.files[&key(&main)], before.len() as u64);
        assert!(!text.contains("clawd-pet-tokens-anew"), "{text}");
        std::fs::write(&main, before + &said("b", "2026-12-14T05:01:00Z", [5, 0, 0, 5])).unwrap();
        assert!(kept.seen.read_all(&dir, 0));
        // Only what came after was read: the message from before isn't there again.
        assert_eq!(kept.seen.messages.len(), 1);
        assert!(kept.take(0));
        let at = |s: &str| quarter(s).unwrap();
        assert_eq!(kept.slots, BTreeMap::from([(at("2026-12-14T03:00:00Z"), [1, 2, 3, 4]), (at("2026-12-14T05:00:00Z"), [5, 0, 0, 5])]));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_recent_messages_are_kept() {
        let mut seen = Seen::default();
        seen.messages.insert(1, (10, [1; 4]));
        seen.messages.insert(2, (20, [1; 4]));
        assert!(seen.forget(15));
        assert_eq!(seen.messages.keys().collect::<Vec<_>>(), [&2]);
        assert!(!seen.forget(15));
        // What the many took goes back once they are gone.
        seen.messages.extend((100..10_000).map(|id| (id, (0, [1; 4]))));
        let big = seen.messages.capacity();
        assert!(seen.forget(15));
        assert!(seen.messages.capacity() < big / 10, "{}", seen.messages.capacity());
    }

    #[test]
    fn a_record_without_its_messages_id_counts_for_nothing() {
        let line = said("a", "2026-12-14T03:01:00Z", [1, 2, 3, 4]);
        assert!(used(&line).is_some());
        assert_eq!(used(&line.replace(r#""id":"a","#, "")), None);
        assert_eq!(used(&line.replace(r#""id":"a""#, r#""id":"""#)), None);
    }
}
