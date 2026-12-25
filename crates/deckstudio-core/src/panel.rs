//! Panel model: pages of widgets on a fixed grid (`panel.json`), their
//! validation, the widget catalog and the page templates.

use std::collections::{BTreeSet, HashSet};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use thiserror::Error;

use crate::dashboard::{SlideSetting, is_valid_date, is_valid_hhmm};
use crate::deck::{DEV_PAGE, DeckConfig, OFFICE_PAGE};
use crate::plugins;
use crate::protocol::{PanelMessage, PanelPageView, SlideId};

pub const GRID_COLS: u8 = 12;
pub const GRID_ROWS: u8 = 6;
pub const PANEL_VERSION: u32 = 1;
pub const PAGE_ICONS: [&str; 12] = [
    "home", "gauge", "grid", "calendar", "music", "bolt", "code", "chat", "star", "heart", "sun",
    "moon",
];

const MAX_PAGES: usize = 16;
const MAX_WIDGETS_PER_PAGE: usize = 24;
const MAX_ID_LEN: usize = 32;
const MAX_PAGE_NAME_CHARS: usize = 40;
const MAX_ZONES: usize = 4;
const MAX_ZONE_LABEL_CHARS: usize = 20;
const MAX_ZONE_ID_CHARS: usize = 64;
const MAX_TITLE_CHARS: usize = 40;
const MAX_NOTE_CHARS: usize = 500;
const MAX_DECK_PAGE_CHARS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelConfig {
    pub version: u32,
    pub pages: Vec<PanelPage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelPage {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub enabled: bool,
    pub widgets: Vec<Widget>,
}

/// Wire and file shape: `{"id","type","x","y","w","h","options":{…}}`.
/// `options` may be absent on input (defaults apply) and is always written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Widget {
    pub id: String,
    pub x: u8,
    pub y: u8,
    pub w: u8,
    pub h: u8,
    pub kind: WidgetKind,
}

/// A widget's type and options, as the `type` and `options` keys of [`Widget`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    content = "options",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum WidgetKind {
    Clock {
        #[serde(default = "on")]
        seconds: bool,
        #[serde(default = "on")]
        date: bool,
        #[serde(default)]
        status: bool,
        #[serde(default)]
        hour12: bool,
    },
    WorldClock {
        #[serde(default)]
        zones: Vec<Zone>,
    },
    Countdown {
        #[serde(default)]
        title: String,
        /// `YYYY-MM-DDTHH:MM`, or empty when not set.
        #[serde(default)]
        target: String,
    },
    Calendar {
        #[serde(default)]
        week_start: WeekStart,
    },
    Weather {
        #[serde(default = "on")]
        forecast: bool,
    },
    Todo {
        #[serde(default = "on")]
        show_done: bool,
    },
    Note {
        #[serde(default)]
        title: String,
        #[serde(default)]
        text: String,
    },
    Battery {},
    Metric {
        #[serde(default)]
        source: MetricSource,
        #[serde(default = "on")]
        chart: bool,
    },
    Chart {
        #[serde(default)]
        source: ChartSource,
    },
    Memory {},
    Processes {
        #[serde(default)]
        sort: ProcSort,
    },
    Media {},
    /// Turns the phone into the computer's speaker.
    Speaker {},
    Deck {
        /// The page of the deck this grid starts on; empty means its home page. A page that does
        /// not exist (any more) is allowed and shows the home page.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        page: String,
    },
}

fn on() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Zone {
    pub label: String,
    /// IANA time zone name.
    pub tz: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WeekStart {
    #[default]
    Mon,
    Sun,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MetricSource {
    #[default]
    Cpu,
    Gpu,
    Ram,
    Net,
    CpuTemp,
    GpuTemp,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChartSource {
    #[default]
    Cpu,
    Gpu,
    Net,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProcSort {
    #[default]
    Cpu,
    Memory,
}

#[derive(Serialize)]
struct WidgetOut<'a> {
    id: &'a str,
    x: u8,
    y: u8,
    w: u8,
    h: u8,
    #[serde(flatten)]
    kind: &'a WidgetKind,
}

#[derive(Deserialize)]
struct WidgetIn {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    x: u8,
    y: u8,
    w: u8,
    h: u8,
    #[serde(default)]
    options: Option<Value>,
}

impl Serialize for Widget {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        WidgetOut {
            id: &self.id,
            x: self.x,
            y: self.y,
            w: self.w,
            h: self.h,
            kind: &self.kind,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Widget {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;

        let raw = WidgetIn::deserialize(deserializer)?;
        let options = raw.options.unwrap_or_else(|| Value::Object(Map::new()));
        // serde would also fill a struct variant from an array, by position.
        if !options.is_object() {
            return Err(D::Error::custom(format!(
                "widget `{}`: options must be an object",
                raw.id
            )));
        }
        let tagged = Map::from_iter([
            ("type".to_string(), Value::String(raw.kind)),
            ("options".to_string(), options),
        ]);
        let kind = serde_json::from_value(Value::Object(tagged))
            .map_err(|e| D::Error::custom(format!("widget `{}`: {e}", raw.id)))?;
        Ok(Widget {
            id: raw.id,
            x: raw.x,
            y: raw.y,
            w: raw.w,
            h: raw.h,
            kind,
        })
    }
}

/// Catalog entry of a widget type; sizes are in grid cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetSpec {
    pub r#type: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub description: &'static str,
    pub w: u8,
    pub h: u8,
    pub min_w: u8,
    pub min_h: u8,
    /// Id of the plugin it belongs to; phones do not get it while that is off.
    pub plugin: Option<&'static str>,
}

#[allow(clippy::too_many_arguments)]
const fn spec(
    r#type: &'static str,
    name: &'static str,
    group: &'static str,
    (w, h): (u8, u8),
    (min_w, min_h): (u8, u8),
    plugin: Option<&'static str>,
    description: &'static str,
) -> WidgetSpec {
    WidgetSpec {
        r#type,
        name,
        group,
        description,
        w,
        h,
        min_w,
        min_h,
        plugin,
    }
}

#[rustfmt::skip]
const CATALOG: [WidgetSpec; 15] = [
    spec("clock", "Clock", "Time", (6, 3), (3, 2), None,
        "Large time with the date and an optional status line."),
    spec("worldClock", "World clocks", "Time", (4, 2), (2, 1), None,
        "The time in up to four time zones."),
    spec("countdown", "Countdown", "Time", (3, 2), (2, 1), None,
        "Time left until a date you choose."),
    spec("calendar", "Calendar", "Time", (4, 4), (3, 3), None,
        "Month view marking today and the days with to-dos."),
    spec("weather", "Weather", "Weather", (4, 2), (3, 1), Some(plugins::WEATHER),
        "Current conditions, with a five-day forecast when there is room."),
    spec("todo", "To-do", "Personal", (4, 4), (3, 2), Some(plugins::PLANNER),
        "Your to-do list; tap an item to tick it off."),
    spec("note", "Note", "Personal", (3, 2), (2, 1), None,
        "A short note written on the computer."),
    spec("battery", "Phone battery", "Personal", (2, 1), (2, 1), None,
        "The phone's battery level and charging state."),
    spec("metric", "Metric tile", "Computer", (3, 2), (2, 1), Some(plugins::HARDWARE),
        "One computer reading as a big number with a small chart."),
    spec("chart", "Chart", "Computer", (6, 3), (3, 2), Some(plugins::HARDWARE),
        "A one-hour chart of CPU, GPU or network activity."),
    spec("memory", "Memory & disks", "Computer", (6, 3), (3, 2), Some(plugins::HARDWARE),
        "Usage bars for RAM, video memory and disks."),
    spec("processes", "Top processes", "Computer", (4, 3), (3, 2), Some(plugins::HARDWARE),
        "The processes using the most CPU or memory."),
    spec("media", "Now playing", "Media", (6, 3), (4, 2), Some(plugins::MEDIA),
        "The current track with playback controls."),
    spec("speaker", "Speaker", "Media", (3, 2), (2, 1), Some(plugins::PHONE_AUDIO),
        "Plays this computer's sound on the phone; tap to turn on or off."),
    spec("deck", "Button grid", "Controls", (12, 6), (2, 1), None,
        "One page of your buttons."),
];

/// Every widget type, in the order they are offered.
pub fn catalog() -> Vec<WidgetSpec> {
    CATALOG.to_vec()
}

impl WidgetKind {
    pub fn spec(&self) -> WidgetSpec {
        let name = self.type_name();
        *CATALOG
            .iter()
            .find(|s| s.r#type == name)
            .expect("every widget kind is in the catalog")
    }

    /// The `type` value on the wire.
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Clock { .. } => "clock",
            Self::WorldClock { .. } => "worldClock",
            Self::Countdown { .. } => "countdown",
            Self::Calendar { .. } => "calendar",
            Self::Weather { .. } => "weather",
            Self::Todo { .. } => "todo",
            Self::Note { .. } => "note",
            Self::Battery {} => "battery",
            Self::Metric { .. } => "metric",
            Self::Chart { .. } => "chart",
            Self::Memory {} => "memory",
            Self::Processes { .. } => "processes",
            Self::Media {} => "media",
            Self::Speaker {} => "speaker",
            Self::Deck { .. } => "deck",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageTemplate {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub widgets: Vec<Widget>,
}

/// The ready-made pages; widget ids are those of a page added to an empty panel.
pub fn templates() -> Vec<PageTemplate> {
    use WidgetKind as K;

    let clock = |status| K::Clock {
        seconds: true,
        date: true,
        status,
        hour12: false,
    };
    let weather = || K::Weather { forecast: true };
    let metric = |source| K::Metric {
        source,
        chart: true,
    };
    let chart = |source| K::Chart { source };
    let deck = |page: &str| vec![(0, 0, 12, 6, K::Deck { page: page.into() })];
    vec![
        template(
            "home",
            "Home",
            "home",
            vec![
                (0, 0, 6, 3, clock(true)),
                (0, 3, 6, 1, weather()),
                (6, 0, 6, 4, K::Media {}),
                (0, 4, 3, 2, metric(MetricSource::Cpu)),
                (3, 4, 3, 2, metric(MetricSource::Gpu)),
                (6, 4, 3, 2, metric(MetricSource::Ram)),
                (9, 4, 3, 2, metric(MetricSource::Net)),
            ],
        ),
        template(
            "system",
            "System",
            "gauge",
            vec![
                (0, 0, 6, 3, chart(ChartSource::Cpu)),
                (6, 0, 6, 3, chart(ChartSource::Gpu)),
                (0, 3, 6, 3, K::Memory {}),
                (6, 3, 6, 3, chart(ChartSource::Net)),
            ],
        ),
        template("deck", "Deck", "grid", deck("")),
        template(
            "planner",
            "Planner",
            "calendar",
            vec![
                (0, 0, 4, 2, clock(false)),
                (0, 2, 4, 4, weather()),
                (
                    4,
                    0,
                    4,
                    6,
                    K::Calendar {
                        week_start: WeekStart::Mon,
                    },
                ),
                (8, 0, 4, 6, K::Todo { show_done: true }),
            ],
        ),
        template(
            "music",
            "Music",
            "music",
            vec![
                (0, 0, 8, 6, K::Media {}),
                (8, 0, 4, 2, clock(false)),
                (8, 2, 4, 2, metric(MetricSource::Cpu)),
                (8, 4, 4, 2, metric(MetricSource::Net)),
            ],
        ),
        template("office", "Office & Call", "chat", deck(OFFICE_PAGE)),
        template("dev", "Dev", "code", deck(DEV_PAGE)),
    ]
}

fn template(
    id: &'static str,
    name: &'static str,
    icon: &'static str,
    cells: Vec<(u8, u8, u8, u8, WidgetKind)>,
) -> PageTemplate {
    let mut widgets: Vec<Widget> = cells
        .into_iter()
        .map(|(x, y, w, h, kind)| Widget {
            id: String::new(),
            x,
            y,
            w,
            h,
            kind,
        })
        .collect();
    assign_ids(id, &mut widgets, &mut HashSet::new());
    PageTemplate {
        id,
        name,
        icon,
        widgets,
    }
}

/// Names each widget `<page>-<type>`, suffixed where `taken` already has it.
fn assign_ids(page: &str, widgets: &mut [Widget], taken: &mut HashSet<String>) {
    for widget in widgets {
        let kind = widget.kind.type_name().to_ascii_lowercase();
        widget.id = unique_id(&format!("{page}-{kind}"), taken);
        taken.insert(widget.id.clone());
    }
}

/// `base`, or `base-2`, `base-3`, … — the first that is not in `taken`.
fn unique_id(base: &str, taken: &HashSet<String>) -> String {
    let mut id = base.to_string();
    let mut n = 1u32;
    while taken.contains(&id) {
        n += 1;
        id = format!("{base}-{n}");
    }
    id
}

/// A page built from template `id`; page id and widget ids are made unique
/// against `taken`.
pub fn page_from_template(id: &str, taken: &HashSet<String>) -> Option<PanelPage> {
    let template = templates().into_iter().find(|t| t.id == id)?;
    let page_id = unique_id(template.id, taken);
    let mut taken = taken.clone();
    taken.insert(page_id.clone());
    let mut widgets = template.widgets;
    assign_ids(&page_id, &mut widgets, &mut taken);
    Some(PanelPage {
        id: page_id,
        name: template.name.to_string(),
        icon: template.icon.to_string(),
        enabled: true,
        widgets,
    })
}

/// The panel of a new installation.
pub fn default_panel() -> PanelConfig {
    panel_of(["home", "system", "planner", "office", "dev"].map(|t| (t, true)))
}

/// The panel to start with when there is no `panel.json`: [`default_panel`], or the pages of the
/// old slides ([`panel_from_slides`]) for someone who had arranged those, or whose deck has no
/// pages for the default panel's button grids.
pub fn first_run_panel(slides: &[SlideSetting], deck: &DeckConfig) -> PanelConfig {
    let untouched = slides.iter().all(|s| s.enabled)
        && slides
            .iter()
            .map(|s| s.id)
            .eq([SlideId::Details, SlideId::Deck, SlideId::Agenda]);
    if untouched
        && [OFFICE_PAGE, DEV_PAGE]
            .iter()
            .all(|p| deck.page(p).is_some())
    {
        default_panel()
    } else {
        panel_from_slides(slides)
    }
}

/// Home (enabled) first, then one page per stored slide in order, keeping its flag.
pub fn panel_from_slides(slides: &[SlideSetting]) -> PanelConfig {
    panel_of(
        std::iter::once(("home", true)).chain(slides.iter().map(|s| {
            let template = match s.id {
                SlideId::Details => "system",
                SlideId::Deck => "deck",
                SlideId::Agenda => "planner",
            };
            (template, s.enabled)
        })),
    )
}

/// One page per (template, enabled), in order.
fn panel_of(wanted: impl IntoIterator<Item = (&'static str, bool)>) -> PanelConfig {
    let mut taken = HashSet::new();
    let pages = wanted
        .into_iter()
        .filter_map(|(template, enabled)| {
            let mut page = page_from_template(template, &taken)?;
            page.enabled = enabled;
            taken.insert(page.id.clone());
            taken.extend(page.widgets.iter().map(|w| w.id.clone()));
            Some(page)
        })
        .collect();
    PanelConfig {
        version: PANEL_VERSION,
        pages,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PanelError {
    #[error("unsupported panel version {0} (expected 1)")]
    BadVersion(u32),
    #[error("panel has {0} pages (expected 1 to 16)")]
    BadPageCount(usize),
    #[error("panel has no enabled page")]
    NoEnabledPage,
    #[error("page id `{0}` must be 1 to 32 of a-z, 0-9 and `-`")]
    BadPageId(String),
    #[error("page `{page}`: widget id `{widget}` must be 1 to 32 of a-z, 0-9 and `-`")]
    BadWidgetId { page: String, widget: String },
    #[error("duplicate page id `{0}`")]
    DuplicatePage(String),
    #[error("page `{page}`: widget id `{widget}` is already used")]
    DuplicateWidget { page: String, widget: String },
    #[error("page `{page}`: name must be 1 to 40 characters")]
    BadPageName { page: String },
    #[error("page `{page}`: unknown icon `{icon}`")]
    BadIcon { page: String, icon: String },
    #[error("page `{page}`: {count} widgets (at most 24)")]
    TooManyWidgets { page: String, count: usize },
    #[error("page `{page}`: widget `{widget}` has no width or height")]
    EmptyWidget { page: String, widget: String },
    #[error("page `{page}`: widget `{widget}` is outside the 12x6 grid")]
    OffGrid { page: String, widget: String },
    #[error("page `{page}`: widget `{widget}` is smaller than {min_w}x{min_h}")]
    TooSmall {
        page: String,
        widget: String,
        min_w: u8,
        min_h: u8,
    },
    #[error("page `{page}`: widget `{widget}` overlaps widget `{other}`")]
    Overlap {
        page: String,
        widget: String,
        other: String,
    },
    #[error("page `{page}`: widget `{widget}` is a second button grid")]
    SecondDeck { page: String, widget: String },
    #[error("page `{page}`: widget `{widget}` has more than 4 time zones")]
    TooManyZones { page: String, widget: String },
    #[error("page `{page}`: widget `{widget}`: zone label must be 1 to 20 characters")]
    BadZoneLabel { page: String, widget: String },
    #[error("page `{page}`: widget `{widget}`: `{tz}` is not a time zone name")]
    BadZoneId {
        page: String,
        widget: String,
        tz: String,
    },
    #[error("page `{page}`: widget `{widget}`: countdown title is over 40 characters")]
    CountdownTitleTooLong { page: String, widget: String },
    #[error("page `{page}`: widget `{widget}`: countdown target must be YYYY-MM-DDTHH:MM")]
    BadCountdownTarget { page: String, widget: String },
    #[error("page `{page}`: widget `{widget}`: note title is over 40 characters")]
    NoteTitleTooLong { page: String, widget: String },
    #[error("page `{page}`: widget `{widget}`: note text is over 500 characters")]
    NoteTextTooLong { page: String, widget: String },
    #[error("page `{page}`: widget `{widget}`: button page id is over 64 characters")]
    DeckPageTooLong { page: String, widget: String },
}

impl PanelConfig {
    /// A copy without the widgets of the plugins in `off`. A page that has nothing left goes too,
    /// but not the last one that phones show.
    pub fn without(&self, off: &BTreeSet<&'static str>) -> Self {
        let is_off = |w: &Widget| w.kind.spec().plugin.is_some_and(|p| off.contains(p));
        let mut pages: Vec<PanelPage> = Vec::with_capacity(self.pages.len());
        let mut emptied = None;
        for page in &self.pages {
            let mut page = page.clone();
            let before = page.widgets.len();
            page.widgets.retain(|w| !is_off(w));
            if page.widgets.is_empty() && before > 0 {
                emptied = emptied.or(page.enabled.then_some(page));
            } else {
                pages.push(page);
            }
        }
        if !pages.iter().any(|page| page.enabled) {
            pages.extend(emptied);
        }
        Self {
            version: self.version,
            pages,
        }
    }

    /// What a phone is sent: the enabled pages only, in file order.
    pub fn to_message(&self) -> PanelMessage {
        PanelMessage {
            pages: self
                .pages
                .iter()
                .filter(|page| page.enabled)
                .map(|page| PanelPageView {
                    id: page.id.clone(),
                    name: page.name.clone(),
                    widgets: page.widgets.clone(),
                })
                .collect(),
        }
    }

    pub fn validate(&self) -> Result<(), PanelError> {
        if self.version != PANEL_VERSION {
            return Err(PanelError::BadVersion(self.version));
        }
        if !(1..=MAX_PAGES).contains(&self.pages.len()) {
            return Err(PanelError::BadPageCount(self.pages.len()));
        }
        if !self.pages.iter().any(|p| p.enabled) {
            return Err(PanelError::NoEnabledPage);
        }
        let mut page_ids = HashSet::new();
        let mut widget_ids = HashSet::new();
        for page in &self.pages {
            if !is_valid_id(&page.id) {
                return Err(PanelError::BadPageId(page.id.clone()));
            }
            if !page_ids.insert(page.id.as_str()) {
                return Err(PanelError::DuplicatePage(page.id.clone()));
            }
            validate_page(page, &mut widget_ids)?;
        }
        Ok(())
    }
}

fn validate_page<'a>(
    page: &'a PanelPage,
    widget_ids: &mut HashSet<&'a str>,
) -> Result<(), PanelError> {
    let id = || page.id.clone();
    if page.name.trim().is_empty() || page.name.chars().count() > MAX_PAGE_NAME_CHARS {
        return Err(PanelError::BadPageName { page: id() });
    }
    if !PAGE_ICONS.contains(&page.icon.as_str()) {
        return Err(PanelError::BadIcon {
            page: id(),
            icon: page.icon.clone(),
        });
    }
    if page.widgets.len() > MAX_WIDGETS_PER_PAGE {
        return Err(PanelError::TooManyWidgets {
            page: id(),
            count: page.widgets.len(),
        });
    }
    let mut has_deck = false;
    for (i, widget) in page.widgets.iter().enumerate() {
        let (page_id, widget_id) = (id(), widget.id.clone());
        if !is_valid_id(&widget.id) {
            return Err(PanelError::BadWidgetId {
                page: page_id,
                widget: widget_id,
            });
        }
        if !widget_ids.insert(widget.id.as_str()) {
            return Err(PanelError::DuplicateWidget {
                page: page_id,
                widget: widget_id,
            });
        }
        validate_rect(&page.id, widget)?;
        validate_options(&page.id, widget)?;
        if matches!(widget.kind, WidgetKind::Deck { .. }) && std::mem::replace(&mut has_deck, true)
        {
            return Err(PanelError::SecondDeck {
                page: page_id,
                widget: widget_id,
            });
        }
        // Earlier widgets are already known to be on the grid.
        if let Some(other) = page.widgets[..i].iter().find(|o| overlaps(o, widget)) {
            return Err(PanelError::Overlap {
                page: page_id,
                widget: widget_id,
                other: other.id.clone(),
            });
        }
    }
    Ok(())
}

fn validate_rect(page: &str, widget: &Widget) -> Result<(), PanelError> {
    let (page, id) = (page.to_string(), widget.id.clone());
    if widget.w == 0 || widget.h == 0 {
        return Err(PanelError::EmptyWidget { page, widget: id });
    }
    if u16::from(widget.x) + u16::from(widget.w) > u16::from(GRID_COLS)
        || u16::from(widget.y) + u16::from(widget.h) > u16::from(GRID_ROWS)
    {
        return Err(PanelError::OffGrid { page, widget: id });
    }
    let spec = widget.kind.spec();
    if widget.w < spec.min_w || widget.h < spec.min_h {
        return Err(PanelError::TooSmall {
            page,
            widget: id,
            min_w: spec.min_w,
            min_h: spec.min_h,
        });
    }
    Ok(())
}

fn validate_options(page: &str, widget: &Widget) -> Result<(), PanelError> {
    let (page, id) = (page.to_string(), widget.id.clone());
    let longer = |s: &str, max: usize| s.chars().count() > max;
    match &widget.kind {
        WidgetKind::WorldClock { zones } => {
            if zones.len() > MAX_ZONES {
                return Err(PanelError::TooManyZones { page, widget: id });
            }
            for zone in zones {
                if zone.label.is_empty() || longer(&zone.label, MAX_ZONE_LABEL_CHARS) {
                    return Err(PanelError::BadZoneLabel { page, widget: id });
                }
                if !is_valid_zone_id(&zone.tz) {
                    return Err(PanelError::BadZoneId {
                        page,
                        widget: id,
                        tz: zone.tz.clone(),
                    });
                }
            }
        }
        WidgetKind::Countdown { title, target } => {
            if longer(title, MAX_TITLE_CHARS) {
                return Err(PanelError::CountdownTitleTooLong { page, widget: id });
            }
            if !target.is_empty() && !is_valid_target(target) {
                return Err(PanelError::BadCountdownTarget { page, widget: id });
            }
        }
        WidgetKind::Note { title, text } => {
            if longer(title, MAX_TITLE_CHARS) {
                return Err(PanelError::NoteTitleTooLong { page, widget: id });
            }
            if longer(text, MAX_NOTE_CHARS) {
                return Err(PanelError::NoteTextTooLong { page, widget: id });
            }
        }
        WidgetKind::Deck { page: deck_page } if longer(deck_page, MAX_DECK_PAGE_CHARS) => {
            return Err(PanelError::DeckPageTooLong { page, widget: id });
        }
        _ => {}
    }
    Ok(())
}

fn is_valid_id(id: &str) -> bool {
    (1..=MAX_ID_LEN).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_valid_zone_id(tz: &str) -> bool {
    (1..=MAX_ZONE_ID_CHARS).contains(&tz.len())
        && tz
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+-/".contains(&b))
}

/// `YYYY-MM-DDTHH:MM` naming a real date and time.
fn is_valid_target(s: &str) -> bool {
    s.split_once('T')
        .is_some_and(|(date, time)| is_valid_date(date) && is_valid_hhmm(time))
}

fn overlaps(a: &Widget, b: &Widget) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}
