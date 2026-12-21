//! Dashboard store: saved weather place, slide order/visibility and to-dos,
//! persisted atomically to `dashboard.json`.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

use crate::crypto::{b64e, random_bytes};
use crate::devices::StoreError;
use crate::persist::write_atomic;
use crate::protocol::{AlertSettings, LEAD_CHOICES, SlideId, Todo};

const FILE_VERSION: u32 = 1;
const MAX_TITLE_CHARS: usize = 200;
const MAX_NOTE_CHARS: usize = 1000;
const EVENT_CAPACITY: usize = 32;
const ALL_SLIDES: [SlideId; 3] = [SlideId::Details, SlideId::Deck, SlideId::Agenda];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPlace {
    pub name: String,
    pub country: String,
    pub lat: f64,
    pub lon: f64,
    pub timezone: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlideSetting {
    pub id: SlideId,
    pub enabled: bool,
}

#[derive(thiserror::Error, Debug)]
pub enum DashboardError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("{0}")]
    Invalid(String),
    #[error("not found")]
    NotFound,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DashboardEvent {
    Agenda,
    Slides,
    Place,
    Alerts,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Data {
    version: u32,
    place: Option<SavedPlace>,
    slides: Vec<SlideSetting>,
    todos: Vec<Todo>,
    #[serde(default)]
    alerts: AlertSettings,
}

impl Data {
    fn default_data() -> Self {
        Self {
            version: FILE_VERSION,
            place: None,
            slides: ALL_SLIDES
                .iter()
                .map(|&id| SlideSetting { id, enabled: true })
                .collect(),
            todos: Vec::new(),
            alerts: AlertSettings::default(),
        }
    }
}

pub struct DashboardStore {
    path: Option<PathBuf>,
    inner: Mutex<Data>,
    events: broadcast::Sender<DashboardEvent>,
}

/// On-disk shape tolerant of slide ids that no longer exist.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawData {
    version: u32,
    place: Option<SavedPlace>,
    slides: Vec<RawSlide>,
    todos: Vec<Todo>,
    #[serde(default)]
    alerts: AlertSettings,
}

#[derive(Deserialize)]
struct RawSlide {
    id: String,
    enabled: bool,
}

/// Migrates a slide list that may still contain the retired `overview` slide
/// (folded into `details` on 2026-12-21): drops it, keeps the others' order and
/// flags, appends missing ids enabled, and enables `details` if nothing is
/// enabled. Returns the new list and whether anything changed.
fn migrate_slides(raw: Vec<RawSlide>) -> Result<(Vec<SlideSetting>, bool), String> {
    let mut changed = false;
    let mut out: Vec<SlideSetting> = Vec::new();
    for r in raw {
        let id = match r.id.as_str() {
            "overview" => {
                changed = true;
                continue;
            }
            "details" => SlideId::Details,
            "deck" => SlideId::Deck,
            "agenda" => SlideId::Agenda,
            other => return Err(format!("unknown slide id {other:?}")),
        };
        out.push(SlideSetting {
            id,
            enabled: r.enabled,
        });
    }
    for id in ALL_SLIDES {
        if !out.iter().any(|s| s.id == id) && changed {
            out.push(SlideSetting { id, enabled: true });
        }
    }
    if changed
        && !out.iter().any(|s| s.enabled)
        && let Some(d) = out.iter_mut().find(|s| s.id == SlideId::Details)
    {
        d.enabled = true;
    }
    Ok((out, changed))
}

fn validate_slides(slides: &[SlideSetting]) -> Result<(), String> {
    let ids: HashSet<SlideId> = slides.iter().map(|s| s.id).collect();
    if slides.len() != ALL_SLIDES.len() || ids.len() != ALL_SLIDES.len() {
        return Err("slides must list each of the 3 slide ids exactly once".into());
    }
    if !slides.iter().any(|s| s.enabled) {
        return Err("at least one slide must stay enabled".into());
    }
    Ok(())
}

fn validate_todo(
    title: &str,
    note: &str,
    due: &Option<String>,
    due_time: &Option<String>,
) -> Result<String, DashboardError> {
    let title = title.trim();
    if title.is_empty() {
        return Err(DashboardError::Invalid("title must not be empty".into()));
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(DashboardError::Invalid(format!(
            "title must be at most {MAX_TITLE_CHARS} characters"
        )));
    }
    if note.chars().count() > MAX_NOTE_CHARS {
        return Err(DashboardError::Invalid(format!(
            "note must be at most {MAX_NOTE_CHARS} characters"
        )));
    }
    if let Some(d) = due
        && !is_valid_date(d)
    {
        return Err(DashboardError::Invalid(
            "due must be a real date as YYYY-MM-DD".into(),
        ));
    }
    if let Some(t) = due_time {
        if due.is_none() {
            return Err(DashboardError::Invalid("dueTime needs a due date".into()));
        }
        if !is_valid_hhmm(t) {
            return Err(DashboardError::Invalid(
                "dueTime must be HH:MM (00:00–23:59)".into(),
            ));
        }
    }
    Ok(title.to_string())
}

/// Strict zero-padded `HH:MM`, 00:00–23:59.
pub fn is_valid_hhmm(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 5 || b[2] != b':' {
        return false;
    }
    let two = |i: usize| -> Option<u8> {
        (b[i].is_ascii_digit() && b[i + 1].is_ascii_digit())
            .then(|| (b[i] - b'0') * 10 + (b[i + 1] - b'0'))
    };
    matches!((two(0), two(3)), (Some(h), Some(m)) if h < 24 && m < 60)
}

fn validate_alerts(a: &AlertSettings) -> Result<(), DashboardError> {
    let bad = |m: &str| Err(DashboardError::Invalid(m.into()));
    if !LEAD_CHOICES.contains(&a.lead_minutes) {
        return bad("leadMinutes must be one of 5, 15, 30, 60, 120");
    }
    if !is_valid_hhmm(&a.day_time) {
        return bad("dayTime must be HH:MM");
    }
    if !(5..a.battery_first).contains(&a.battery_second) || a.battery_first > 50 {
        return bad("battery levels must satisfy 5 ≤ warn again < warn at ≤ 50");
    }
    Ok(())
}

/// Strict `YYYY-MM-DD` that is a real calendar date.
pub fn is_valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let digits = |r: std::ops::Range<usize>| -> Option<u32> {
        let part = &b[r];
        if part.iter().all(u8::is_ascii_digit) {
            part.iter()
                .try_fold(0u32, |a, d| Some(a * 10 + u32::from(d - b'0')))
        } else {
            None
        }
    };
    let (Some(y), Some(m), Some(d)) = (digits(0..4), digits(5..7), digits(8..10)) else {
        return false;
    };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&d)
}

fn new_todo_id() -> String {
    b64e(&random_bytes::<8>())
}

impl DashboardStore {
    /// Loads the store, creating it with defaults if the file is missing.
    /// A corrupt file is reported and never overwritten.
    pub fn load_or_create(path: PathBuf) -> Result<Self, StoreError> {
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                let corrupt = |reason: String| StoreError::Corrupt {
                    path: path.clone(),
                    reason,
                };
                let raw: RawData =
                    serde_json::from_str(&text).map_err(|e| corrupt(e.to_string()))?;
                if raw.version != FILE_VERSION {
                    return Err(corrupt(format!("unsupported version {}", raw.version)));
                }
                let (slides, migrated) = migrate_slides(raw.slides).map_err(corrupt)?;
                validate_slides(&slides).map_err(corrupt)?;
                let mut alerts = raw.alerts;
                if let Err(e) = validate_alerts(&alerts) {
                    // A hand-edited file must not feed bad settings to the agent or the phone.
                    tracing::warn!("invalid alerts in dashboard.json, using defaults: {e}");
                    alerts = AlertSettings::default();
                }
                let data = Data {
                    version: raw.version,
                    place: raw.place,
                    slides,
                    todos: raw.todos,
                    alerts,
                };
                if migrated {
                    // Persist the migrated form right away so the retired id is gone.
                    // A failed write-back (read-only dir, full disk) must not stop the
                    // agent: keep the migrated data in memory; the next mutation retries.
                    if let Err(e) = write_atomic(&path, &data) {
                        tracing::warn!("could not persist migrated dashboard.json: {e}");
                    }
                }
                Ok(Self::with(Some(path), data))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let data = Data::default_data();
                write_atomic(&path, &data)?;
                Ok(Self::with(Some(path), data))
            }
            Err(source) => Err(StoreError::Io { path, source }),
        }
    }

    /// A store that never touches the disk (for tests).
    pub fn in_memory() -> Self {
        Self::with(None, Data::default_data())
    }

    fn with(path: Option<PathBuf>, data: Data) -> Self {
        Self {
            path,
            inner: Mutex::new(data),
            events: broadcast::channel(EVENT_CAPACITY).0,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Data> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn subscribe(&self) -> broadcast::Receiver<DashboardEvent> {
        self.events.subscribe()
    }

    /// Mutates a copy, writes it, swaps it in, then emits `event`.
    fn mutate<R>(
        &self,
        event: DashboardEvent,
        f: impl FnOnce(&mut Data) -> Result<R, DashboardError>,
    ) -> Result<R, DashboardError> {
        let mut guard = self.lock();
        let mut copy = guard.clone();
        let out = f(&mut copy)?;
        if let Some(path) = &self.path {
            write_atomic(path, &copy)?;
        }
        *guard = copy;
        drop(guard);
        let _ = self.events.send(event); // no receivers is fine
        Ok(out)
    }

    pub fn place(&self) -> Option<SavedPlace> {
        self.lock().place.clone()
    }

    pub fn set_place(&self, p: Option<SavedPlace>) -> Result<(), DashboardError> {
        self.mutate(DashboardEvent::Place, |d| {
            d.place = p;
            Ok(())
        })
    }

    pub fn slides(&self) -> Vec<SlideSetting> {
        self.lock().slides.clone()
    }

    pub fn set_slides(&self, s: Vec<SlideSetting>) -> Result<(), DashboardError> {
        validate_slides(&s).map_err(DashboardError::Invalid)?;
        self.mutate(DashboardEvent::Slides, |d| {
            d.slides = s;
            Ok(())
        })
    }

    pub fn enabled_order(&self) -> Vec<SlideId> {
        self.lock()
            .slides
            .iter()
            .filter(|s| s.enabled)
            .map(|s| s.id)
            .collect()
    }

    /// To-dos ordered by `order` ascending.
    pub fn todos(&self) -> Vec<Todo> {
        let mut todos = self.lock().todos.clone();
        todos.sort_by_key(|t| t.order);
        todos
    }

    pub fn add_todo(
        &self,
        title: &str,
        note: &str,
        due: Option<String>,
        due_time: Option<String>,
    ) -> Result<Todo, DashboardError> {
        let title = validate_todo(title, note, &due, &due_time)?;
        self.mutate(DashboardEvent::Agenda, |d| {
            let order = d
                .todos
                .iter()
                .map(|t| t.order.saturating_add(1))
                .max()
                .unwrap_or(0);
            let mut id = new_todo_id();
            while d.todos.iter().any(|t| t.id == id) {
                id = new_todo_id();
            }
            let todo = Todo {
                id,
                title,
                note: note.to_string(),
                due,
                due_time,
                done: false,
                order,
            };
            d.todos.push(todo.clone());
            Ok(todo)
        })
    }

    pub fn update_todo(
        &self,
        id: &str,
        title: &str,
        note: &str,
        due: Option<String>,
        due_time: Option<String>,
    ) -> Result<Todo, DashboardError> {
        let title = validate_todo(title, note, &due, &due_time)?;
        self.mutate(DashboardEvent::Agenda, |d| {
            let t = d
                .todos
                .iter_mut()
                .find(|t| t.id == id)
                .ok_or(DashboardError::NotFound)?;
            t.title = title;
            t.note = note.to_string();
            t.due = due;
            t.due_time = due_time;
            Ok(t.clone())
        })
    }

    pub fn alerts(&self) -> AlertSettings {
        self.lock().alerts.clone()
    }

    pub fn set_alerts(&self, a: AlertSettings) -> Result<(), DashboardError> {
        validate_alerts(&a)?;
        self.mutate(DashboardEvent::Alerts, |d| {
            d.alerts = a;
            Ok(())
        })
    }

    pub fn set_done(&self, id: &str, done: bool) -> Result<(), DashboardError> {
        self.mutate(DashboardEvent::Agenda, |d| {
            d.todos
                .iter_mut()
                .find(|t| t.id == id)
                .ok_or(DashboardError::NotFound)?
                .done = done;
            Ok(())
        })
    }

    pub fn remove_todo(&self, id: &str) -> Result<(), DashboardError> {
        self.mutate(DashboardEvent::Agenda, |d| {
            let before = d.todos.len();
            d.todos.retain(|t| t.id != id);
            if d.todos.len() == before {
                return Err(DashboardError::NotFound);
            }
            Ok(())
        })
    }

    /// `ids` must be an exact permutation of the current to-do ids.
    pub fn reorder_todos(&self, ids: &[String]) -> Result<(), DashboardError> {
        self.mutate(DashboardEvent::Agenda, |d| {
            let unique: HashSet<&String> = ids.iter().collect();
            let same = ids.len() == d.todos.len()
                && unique.len() == ids.len()
                && d.todos.iter().all(|t| unique.contains(&t.id));
            if !same {
                return Err(DashboardError::Invalid(
                    "ids must be an exact permutation of the existing to-do ids".into(),
                ));
            }
            for t in &mut d.todos {
                let pos = ids.iter().position(|i| *i == t.id).unwrap_or(0);
                t.order = u32::try_from(pos).unwrap_or(u32::MAX);
            }
            Ok(())
        })
    }
}
