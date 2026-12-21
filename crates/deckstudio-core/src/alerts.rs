//! Pure rules for to-do reminders and the low-battery watch (spec §5).
//!
//! Everything works in *local wall-clock minutes*: a naive civil count of
//! minutes since `1970-01-01T00:00` with no time zone and no DST. The callers
//! (agent and phone) turn their own clock into that number. The Kotlin twin
//! (`AlertRules.kt`) runs the same `protocol/fixtures/alerts.cases.json`.

use std::collections::HashSet;

use crate::dashboard::is_valid_hhmm;
use crate::protocol::{AlertSettings, Todo};

const DAY: i64 = 1440;
/// A timed to-do may still notify this long after its due time (inexact alarms drift).
const GRACE_MINUTES: i64 = 15;
const MAX_TITLE: usize = 60;
const MAX_NOTE: usize = 80;

/// Days since 1970-01-01 of a civil date (Howard Hinnant's `days_from_civil`).
fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Civil `(month, day)` of a day count (the month/day half of `civil_from_days`).
fn month_day_from_days(z: i64) -> (u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (m, d)
}

/// Minutes since `1970-01-01T00:00` local.
pub fn local_minute(y: i32, m: u32, d: u32, hh: u32, mm: u32) -> i64 {
    days_from_civil(y, m, d) * DAY + i64::from(hh) * 60 + i64::from(mm)
}

/// Parses `"YYYY-MM-DDTHH:MM"` (a real calendar date, 00:00–23:59).
pub fn parse_local(s: &str) -> Option<i64> {
    let (date, time) = s.split_once('T')?;
    if !crate::dashboard::is_valid_date(date) || !is_valid_hhmm(time) {
        return None;
    }
    let num = |t: &str| t.parse::<u32>().ok();
    Some(local_minute(
        num(&date[0..4])? as i32,
        num(&date[5..7])?,
        num(&date[8..10])?,
        num(&time[0..2])?,
        num(&time[3..5])?,
    ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReminderKind {
    Lead,
    DayBefore,
    DueDay,
}

impl ReminderKind {
    fn key_str(self) -> &'static str {
        match self {
            Self::Lead => "lead",
            Self::DayBefore => "dayBefore",
            Self::DueDay => "dueDay",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderPoint {
    /// Fired-set key: `todoId|due|dueTime|kind`.
    pub key: String,
    pub kind: ReminderKind,
    /// Local minute the reminder becomes due.
    pub at: i64,
    /// Local minute from which it is stale and never fires.
    pub deadline: i64,
}

/// The reminder points of one to-do (empty when reminders are off, done, or no `due`).
pub fn reminder_points(todo: &Todo, s: &AlertSettings) -> Vec<ReminderPoint> {
    if !s.todo_reminders || todo.done {
        return Vec::new();
    }
    schedule_points(todo, s)
}

/// Points of a to-do regardless of `done` and the reminders switch. Used to
/// keep fired keys alive (pruning) so un-ticking or re-enabling never re-fires.
fn schedule_points(todo: &Todo, s: &AlertSettings) -> Vec<ReminderPoint> {
    let Some(due) = todo.due.as_deref() else {
        return Vec::new();
    };
    let due_time = todo.due_time.as_deref();
    let key = |kind: ReminderKind| {
        format!(
            "{}|{}|{}|{}",
            todo.id,
            due,
            due_time.unwrap_or(""),
            kind.key_str()
        )
    };
    if let Some(t) = due_time {
        let Some(due_at) = parse_local(&format!("{due}T{t}")) else {
            return Vec::new();
        };
        return vec![ReminderPoint {
            key: key(ReminderKind::Lead),
            kind: ReminderKind::Lead,
            at: due_at - i64::from(s.lead_minutes),
            deadline: due_at + GRACE_MINUTES,
        }];
    }
    let (Some(midnight), Some(day_time)) = (
        parse_local(&format!("{due}T00:00")),
        parse_local(&format!("1970-01-01T{}", s.day_time)),
    ) else {
        return Vec::new();
    };
    vec![
        ReminderPoint {
            key: key(ReminderKind::DayBefore),
            kind: ReminderKind::DayBefore,
            at: midnight - DAY + day_time,
            deadline: midnight + DAY,
        },
        ReminderPoint {
            key: key(ReminderKind::DueDay),
            kind: ReminderKind::DueDay,
            at: midnight + day_time,
            deadline: midnight + DAY,
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Firing {
    pub todo_id: String,
    pub kind: ReminderKind,
    pub title: String,
    pub body: String,
    /// Keys to add to the fired set (all of the to-do's points already reached).
    pub mark: Vec<String>,
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max - 1).collect();
        out.push('…');
        out
    }
}

fn note_line(note: &str) -> String {
    clip(note.lines().next().unwrap_or("").trim(), MAX_NOTE)
}

fn hhmm(minute: i64) -> String {
    let m = minute.rem_euclid(DAY);
    format!("{:02}:{:02}", m / 60, m % 60)
}

fn lead_title(t: &str, remaining: i64) -> String {
    if remaining <= 0 {
        format!("Due now: {t}")
    } else if remaining < 60 {
        format!("Due in {remaining} min: {t}")
    } else if remaining % 60 == 0 {
        format!("Due in {} h: {t}", remaining / 60)
    } else {
        format!("Due in {} h {} min: {t}", remaining / 60, remaining % 60)
    }
}

fn lead_body(due_at: i64, now: i64, note: &str) -> String {
    let mut body = if due_at <= now {
        format!("Was due at {}", hhmm(due_at))
    } else {
        let day = match due_at.div_euclid(DAY) - now.div_euclid(DAY) {
            0 => "Today".to_string(),
            1 => "Tomorrow".to_string(),
            _ => {
                let (m, d) = month_day_from_days(due_at.div_euclid(DAY));
                format!("{d:02}/{m:02}")
            }
        };
        format!("{day} at {}", hhmm(due_at))
    };
    if !note.is_empty() {
        body.push_str(" · ");
        body.push_str(note);
    }
    body
}

/// Reminders to show at `now`: per to-do at most one, the latest pending point.
/// Ordered by the to-do's `order`.
pub fn due_firings(
    todos: &[Todo],
    s: &AlertSettings,
    fired: &HashSet<String>,
    now: i64,
) -> Vec<Firing> {
    let mut sorted: Vec<&Todo> = todos.iter().collect();
    sorted.sort_by_key(|t| t.order);
    let mut out = Vec::new();
    for todo in sorted {
        let points = reminder_points(todo, s);
        let Some(p) = points
            .iter()
            .filter(|p| p.at <= now && now < p.deadline && !fired.contains(&p.key))
            .max_by_key(|p| p.at)
        else {
            continue;
        };
        let t = clip(todo.title.trim(), MAX_TITLE);
        let note = note_line(&todo.note);
        let (title, body) = match p.kind {
            ReminderKind::Lead => {
                let due_at = p.deadline - GRACE_MINUTES;
                (lead_title(&t, due_at - now), lead_body(due_at, now, &note))
            }
            ReminderKind::DayBefore => (format!("Due tomorrow: {t}"), note),
            ReminderKind::DueDay => (format!("Due today: {t}"), note),
        };
        out.push(Firing {
            todo_id: todo.id.clone(),
            kind: p.kind,
            title,
            body,
            mark: points
                .iter()
                .filter(|p| p.at <= now)
                .map(|p| p.key.clone())
                .collect(),
        });
    }
    out
}

/// Earliest not-yet-fired point after `now` (when to wake up next).
pub fn next_point(
    todos: &[Todo],
    s: &AlertSettings,
    fired: &HashSet<String>,
    now: i64,
) -> Option<i64> {
    todos
        .iter()
        .flat_map(|t| reminder_points(t, s))
        .filter(|p| p.at > now && now < p.deadline && !fired.contains(&p.key))
        .map(|p| p.at)
        .min()
}

/// Drops keys whose to-do is gone or whose deadline has passed. Keys of done
/// to-dos (or with reminders off) stay until their deadline: un-ticking or
/// re-enabling must not re-fire a point that already fired.
pub fn prune_fired(
    fired: &HashSet<String>,
    todos: &[Todo],
    s: &AlertSettings,
    now: i64,
) -> HashSet<String> {
    todos
        .iter()
        .flat_map(|t| schedule_points(t, s))
        .filter(|p| now < p.deadline && fired.contains(&p.key))
        .map(|p| p.key)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryAlert {
    First,
    Second,
}

/// Per-phone low-battery state (spec §5.3).
#[derive(Debug, Default, Clone)]
pub struct BatteryWatch {
    warned_first: bool,
    warned_second: bool,
}

impl BatteryWatch {
    /// Feeds one reading. State is updated even when alerts are off.
    pub fn on_reading(
        &mut self,
        pct: u8,
        charging: bool,
        s: &AlertSettings,
    ) -> Option<BatteryAlert> {
        let alert = if charging {
            self.warned_first = false;
            self.warned_second = false;
            None
        } else if pct <= s.battery_second && !self.warned_second {
            self.warned_first = true;
            self.warned_second = true;
            Some(BatteryAlert::Second)
        } else if pct <= s.battery_first && !self.warned_first {
            self.warned_first = true;
            Some(BatteryAlert::First)
        } else {
            if pct > s.battery_first {
                self.warned_first = false;
                self.warned_second = false;
            }
            None
        };
        alert.filter(|_| s.battery_alerts)
    }
}

pub fn battery_text_desktop(device_name: &str, pct: u8) -> (String, String) {
    (
        format!("Phone battery low: {pct}%"),
        format!("Plug in {device_name} to keep the deck running."),
    )
}

pub fn battery_text_phone(pct: u8) -> (String, String) {
    (
        format!("Battery low: {pct}%"),
        "Plug in your phone to keep the deck running.".to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_due_day_shows_dd_mm() {
        let now = local_minute(2026, 12, 23, 9, 0);
        let due = local_minute(2027, 1, 5, 8, 0);
        assert_eq!(lead_body(due, now, ""), "05/01 at 08:00");
        assert_eq!(lead_body(due, now, "bring it"), "05/01 at 08:00 · bring it");
    }

    #[test]
    fn month_day_round_trip() {
        for (y, m, d) in [(1970, 1, 1), (2000, 2, 29), (2026, 12, 31), (2028, 2, 29)] {
            assert_eq!(month_day_from_days(days_from_civil(y, m, d)), (m, d));
        }
    }
}
