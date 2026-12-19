//! Days, and what happened on them (`event`), as counts.

use super::notes::{Bond, Day};
use super::{cfg, on, with, MILESTONES};
use serde::Serialize;
use serde_json::Value;

// ---------------------------------------------------------------- dates

/// Days since 1970-01-01 for "YYYY-MM-DD" (Howard Hinnant's days_from_civil).
pub fn day_number(day: &str) -> Option<i64> {
    let mut it = day.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146097 + doe - 719468)
}

/// Which day of knowing each other `day` is, counting the first as 1.
pub(super) fn known(bond: &Bond, day: &str) -> i64 {
    match (day_number(&bond.first_met), day_number(day)) {
        (Some(a), Some(b)) => (b - a + 1).max(1),
        _ => 1,
    }
}

// ---------------------------------------------------------------- events

/// What an event leaves the front end to do.
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reply {
    /// Milestones just reached, as what the pet says about them.
    pub celebrate: Vec<String>,
    /// A new day began with the notes to put in order (the pet didn't sleep on them).
    #[serde(skip)]
    pub catch_up: bool,
}

/// Counts something that happened on `day`. Kinds: "day" (just seen), "task" ({ project,
/// minutes }), "rough", "git" (the command's name), "late" ("HH:MM"), "petted",
/// "grumpy", "chat", "holiday" (its name); "answered" when what it brought up got the user
/// to talk.
pub fn event(kind: &str, detail: &Value, day: &str) -> Reply {
    let mut reply = Reply::default();
    if !on(&cfg()) || !day_number(day).is_some_and(crate::clock::not_ahead) {
        return reply;
    }
    with(|s| {
        let st = &mut s.state;
        if st.bond.first_met.is_empty() {
            st.bond.first_met = day.to_owned();
            s.dirty = true;
        }
        if day > st.bond.last_day.as_str() {
            st.bond.last_day = day.to_owned();
            st.bond.days += 1;
            let n = known(&st.bond, day);
            for (at, id, say) in MILESTONES {
                if n >= *at && !st.bond.milestones.contains_key(*id) {
                    st.bond.milestones.insert(id.to_string(), day.to_owned());
                    st.pending.entry(day.to_owned()).or_default().milestones.push(format!("认识满 {at} 天"));
                    reply.celebrate.push(say.to_string());
                }
            }
            s.dirty = true;
            s.expire(day);
            reply.catch_up = s.untidy(day);
        }
        let st = &mut s.state;
        if kind == "answered" {
            let asked = if st.wondered { &mut st.wonder } else { &mut st.follow_up };
            asked.ignored = 0;
            s.dirty = true;
            return;
        }
        // "day" is only the pet starting: nothing to count.
        if !matches!(kind, "task" | "rough" | "git" | "late" | "petted" | "grumpy" | "chat" | "holiday") {
            return;
        }
        st.fresh = true;
        let d = st.pending.entry(day.to_owned()).or_default();
        match kind {
            "task" => {
                let project = detail["project"].as_str().unwrap_or("").trim();
                let minutes = detail["minutes"].as_u64().unwrap_or(0) as u32;
                let e = d.projects.entry(if project.is_empty() { "?".into() } else { project.chars().take(40).collect() }).or_default();
                e[0] += 1;
                e[1] += minutes;
                if minutes >= 5 {
                    d.big += 1;
                }
                st.bond.tasks += 1;
            }
            "rough" => d.rough += 1,
            "git" => *d.git.entry(detail.as_str().unwrap_or("?").chars().take(20).collect()).or_default() += 1,
            "late" => {
                let at = detail.as_str().unwrap_or("");
                if at.len() == 5 && at < "05:00" && at > d.late.as_str() {
                    d.late = at.to_owned();
                }
            }
            "petted" => d.petted += 1,
            "grumpy" => d.grumpy += 1,
            "chat" => {
                d.chats += 1;
                st.bond.chats += 1;
                if st.bond.chats == 1 {
                    st.bond.milestones.insert("first-chat".into(), day.to_owned());
                    d.milestones.push("第一次聊天".into());
                }
            }
            "holiday" => {
                let name = detail.as_str().unwrap_or("").to_owned();
                if !name.is_empty() && !d.holidays.contains(&name) {
                    d.holidays.push(name);
                }
            }
            _ => {}
        }
        s.dirty = true;
    });
    reply
}

/// One day in plain words, for the model; empty for nothing.
pub(super) fn describe(d: &Day) -> String {
    let mut parts: Vec<String> = Vec::new();
    let turns: u32 = d.projects.values().map(|p| p[0]).sum();
    if turns > 0 {
        let minutes: u32 = d.projects.values().map(|p| p[1]).sum();
        let mut by: Vec<(&String, &[u32; 2])> = d.projects.iter().collect();
        by.sort_by(|a, b| b.1[1].cmp(&a.1[1]).then(b.1[0].cmp(&a.1[0])));
        // "?": not in a project folder of its own (a scratch session, say).
        let names: Vec<String> =
            by.iter().take(4).map(|(k, v)| format!("{} {} 个", if *k == "?" { "零散的" } else { k.as_str() }, v[0])).collect();
        let mut s = format!("用户用 Claude Code 完成了 {turns} 个任务（{}，共约 {minutes} 分钟）", names.join("、"));
        if d.big > 0 {
            s += &format!("，其中 {} 个跑了 5 分钟以上", d.big);
        }
        parts.push(s);
    }
    if d.rough > 0 {
        parts.push(format!("有 {} 个任务不太顺利（报错多或出错中断）", d.rough));
    }
    if !d.git.is_empty() {
        let git: Vec<String> = d.git.iter().map(|(k, n)| format!("{k} {n} 次")).collect();
        parts.push(format!("git {}", git.join("、")));
    }
    if !d.late.is_empty() {
        parts.push(format!("忙到凌晨 {}", d.late));
    }
    if d.chats > 0 {
        parts.push(format!("和你聊了 {} 次天", d.chats));
    }
    if d.petted > 0 {
        parts.push(format!("摸了摸你 {} 次", d.petted));
    }
    if d.grumpy > 0 {
        parts.push(format!("连点惹你生气 {} 次", d.grumpy));
    }
    if !d.holidays.is_empty() {
        parts.push(format!("过了{}", d.holidays.join("、")));
    }
    if !d.milestones.is_empty() {
        parts.push(format!("你们的里程碑：{}", d.milestones.join("、")));
    }
    parts.join("；")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::testing::TODAY;

    #[test]
    fn days_are_counted() {
        assert_eq!(day_number("1970-01-01"), Some(0));
        assert_eq!(day_number("2026-12-04").zip(day_number("2026-11-30")).map(|(a, b)| a - b), Some(4));
        let bond = Bond { first_met: "2026-12-01".into(), ..Bond::default() };
        assert_eq!((known(&bond, "2026-12-01"), known(&bond, TODAY)), (1, 4));
    }
}
