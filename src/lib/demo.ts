// Sample data for running the UI in a plain browser: answers every backend command
// from memory, below `invoke`, so no screen knows it is not talking to the agent.

import { emit } from '@tauri-apps/api/event'
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import { version } from '../../package.json'
import type { AlertSettings, PlaceView, SavedPlace, Todo, WeatherMessage } from './dashboard'
import type { ButtonDef, DeckConfig, Preset } from './deck'
import type { ObsLists, ObsSettings, ObsStatus } from './obsApi'
import type { Cable } from './microphone'
import type { DeviceView, PairingView } from './pairing'
import type { PhoneAudio, TabBrowser } from './phoneAudio'
import type { Plugin } from './plugins'
import type { ServerInfo } from './serverInfo'

export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

const MINUTE = 60_000
const HOUR = 60 * MINUTE
const DAY = 24 * HOUR
const PORT = 8787
/** Not a real code: nothing can be scanned in the demo. */
const DEMO_QR =
  '<svg viewBox="0 0 7 7" xmlns="http://www.w3.org/2000/svg"><path d="M0 0h3v3H0zM4 0h3v3H4zM0 4h3v3H0zM4 4h1v1H4zM6 4h1v1H6zM5 5h1v1H5zM4 6h1v1H4zM6 6h1v1H6z"/></svg>'

const DEMO_LINK: PhoneAudio['browser'] = {
  urls: [`http://192.168.1.24:${PORT}/listen#k=demo`],
  qrSvg: DEMO_QR,
}

// ---------------------------------------------------------------- pages
// Copies of `CATALOG` and `templates()` in crates/deckstudio-core/src/panel.rs.

type Size = [w: number, h: number]

const spec = (
  type: string,
  name: string,
  group: string,
  [w, h]: Size,
  [minW, minH]: Size,
  description: string,
  plugin: string | null = null,
) => ({ type, name, group, description, w, h, minW, minH, plugin })

// prettier-ignore
const CATALOG = [
  spec('clock', 'Clock', 'Time', [6, 3], [3, 2],
    'Large time with the date and an optional status line.'),
  spec('worldClock', 'World clocks', 'Time', [4, 2], [2, 1],
    'The time in up to four time zones.'),
  spec('countdown', 'Countdown', 'Time', [3, 2], [2, 1],
    'Time left until a date you choose.'),
  spec('calendar', 'Calendar', 'Time', [4, 4], [3, 3],
    'Month view marking today and the days with to-dos.'),
  spec('weather', 'Weather', 'Weather', [4, 2], [3, 1],
    'Current conditions, with a five-day forecast when there is room.', 'weather'),
  spec('todo', 'To-do', 'Personal', [4, 4], [3, 2],
    'Your to-do list; tap an item to tick it off.', 'planner'),
  spec('note', 'Note', 'Personal', [3, 2], [2, 1],
    'A short note written on the computer.'),
  spec('battery', 'Phone battery', 'Personal', [2, 1], [2, 1],
    "The phone's battery level and charging state."),
  spec('metric', 'Metric tile', 'Computer', [3, 2], [2, 1],
    'One computer reading as a big number with a small chart.', 'hardware'),
  spec('chart', 'Chart', 'Computer', [6, 3], [3, 2],
    'A one-hour chart of CPU, GPU or network activity.', 'hardware'),
  spec('memory', 'Memory & disks', 'Computer', [6, 3], [3, 2],
    'Usage bars for RAM, video memory and disks.', 'hardware'),
  spec('processes', 'Top processes', 'Computer', [4, 3], [3, 2],
    'The processes using the most CPU or memory.', 'hardware'),
  spec('media', 'Now playing', 'Media', [6, 3], [4, 2],
    'The current track with playback controls.', 'media'),
  spec('speaker', 'Speaker', 'Media', [3, 2], [2, 1],
    "Plays this computer's sound on the phone; tap to turn on or off.", 'phone-audio'),
  spec('deck', 'Button grid', 'Controls', [12, 6], [2, 1],
    'One of your button sets.'),
]

type Cell = [
  x: number,
  y: number,
  w: number,
  h: number,
  type: string,
  options?: Record<string, unknown>,
]

function template(id: string, name: string, icon: string, cells: Cell[]) {
  const taken = new Set<string>()
  const widgets = cells.map(([x, y, w, h, type, options = {}]) => {
    const base = `${id}-${type.toLowerCase()}`
    let widgetId = base
    for (let n = 2; taken.has(widgetId); n++) widgetId = `${base}-${n}`
    taken.add(widgetId)
    return { id: widgetId, type, x, y, w, h, options }
  })
  return { id, name, icon, widgets }
}

const clock = (status: boolean) => ({ seconds: true, date: true, status, hour12: false })
const metric = (source: string) => ({ source, chart: true })

const TEMPLATES = [
  template('home', 'Home', 'home', [
    [0, 0, 6, 3, 'clock', clock(true)],
    [0, 3, 6, 1, 'weather', { forecast: true }],
    [6, 0, 6, 4, 'media'],
    [0, 4, 3, 2, 'metric', metric('cpu')],
    [3, 4, 3, 2, 'metric', metric('gpu')],
    [6, 4, 3, 2, 'metric', metric('ram')],
    [9, 4, 3, 2, 'metric', metric('net')],
  ]),
  template('system', 'System', 'gauge', [
    [0, 0, 6, 3, 'chart', { source: 'cpu' }],
    [6, 0, 6, 3, 'chart', { source: 'gpu' }],
    [0, 3, 6, 3, 'memory'],
    [6, 3, 6, 3, 'chart', { source: 'net' }],
  ]),
  template('deck', 'Deck', 'grid', [[0, 0, 12, 6, 'deck']]),
  template('planner', 'Planner', 'calendar', [
    [0, 0, 4, 2, 'clock', clock(false)],
    [0, 2, 4, 4, 'weather', { forecast: true }],
    [4, 0, 4, 6, 'calendar', { weekStart: 'mon' }],
    [8, 0, 4, 6, 'todo', { showDone: true }],
  ]),
  template('music', 'Music', 'music', [
    [0, 0, 8, 6, 'media'],
    [8, 0, 4, 2, 'clock', clock(false)],
    [8, 2, 4, 2, 'metric', metric('cpu')],
    [8, 4, 4, 2, 'metric', metric('net')],
  ]),
  template('office', 'Office & Call', 'chat', [[0, 0, 12, 6, 'deck', { page: 'office' }]]),
  template('dev', 'Dev', 'code', [[0, 0, 12, 6, 'deck', { page: 'dev' }]]),
]
/** The pages of a new installation. */
// The page "deck" follows the home set.
const DEFAULT_PAGES = ['home', 'system', 'planner', 'deck', 'office', 'dev']

// ---------------------------------------------------------------- buttons

/** Line icons (24 × 24) standing in for the agent's built-in PNG icons of the same names. */
const ICONS: Record<string, string> = {
  browser: 'M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M3 12h18M12 3c-5 5-5 13 0 18c5-5 5-13 0-18',
  copy: 'M9 9h11v11H9zM15 9V4H4v11h5',
  cpu: 'M7 7h10v10H7zM10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4',
  desktop: 'M3 4h18v12H3zM12 16v4M8 20h8',
  folder: 'M3 6h6l2 2h10v11H3z',
  maximize: 'M4 4h16v16H4zM4 8h16',
  mic: 'M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3M5 11a7 7 0 0 0 14 0M12 18v3',
  'mic-off':
    'M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3M5 11a7 7 0 0 0 14 0M12 18v3M4 4l16 16',
  next: 'M5 5l10 7l-10 7zM19 5v14',
  paste: 'M6 5h12v16H6zM9 3h6v4H9zM9 12h6M9 16h6',
  'play-pause': 'M3 5l9 7l-9 7zM16 5v14M20 5v14',
  prev: 'M19 5l-10 7l10 7zM5 5v14',
  record: 'M12 4a8 8 0 1 0 0 16a8 8 0 1 0 0-16M12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6',
  'run-build': 'M6 4l13 8l-13 8z',
  scene: 'M3 5h18v14H3zM3 15l5-5l5 5l3-3l5 5',
  sleep: 'M20 14A8 8 0 1 1 10 4a7 7 0 0 0 10 10',
  stream:
    'M12 11v2M8 8a6 6 0 0 0 0 8M16 8a6 6 0 0 1 0 8M5 5a10 10 0 0 0 0 14M19 5a10 10 0 0 1 0 14',
  terminal: 'M3 4h18v16H3zM7 9l3 3l-3 3M12 15h5',
  timer: 'M12 6a7 7 0 1 0 0 14a7 7 0 1 0 0-14M12 13V9M9 3h6',
  undo: 'M8 5L4 9l4 4M4 9h10a6 6 0 0 1 0 12h-4',
  volume: 'M4 9h4l5-4v14l-5-4H4zM16 9a4 4 0 0 1 0 6M18 6a8 8 0 0 1 0 12',
}
const ICON_PREFIX = 'demo-icon-'
const COVER_HASH = 'demo-cover'

function canvas(size: number): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const el = document.createElement('canvas')
  el.width = el.height = size
  return [el, el.getContext('2d')!]
}

/** Base64 PNG of a hash handed out by this demo, like the agent's icon store. */
function iconPng(hash: string): string {
  const [el, ctx] = canvas(hash === COVER_HASH ? 256 : 96)
  if (hash === COVER_HASH) {
    const sky = ctx.createLinearGradient(0, 0, 256, 256)
    sky.addColorStop(0, '#312e81')
    sky.addColorStop(0.6, '#e879f9')
    sky.addColorStop(1, '#f59e0b')
    ctx.fillStyle = sky
    ctx.fillRect(0, 0, 256, 256)
    ctx.fillStyle = '#ffffffcc'
    ctx.beginPath()
    ctx.arc(176, 88, 34, 0, 2 * Math.PI)
    ctx.fill()
  } else {
    const path = ICONS[hash.slice(ICON_PREFIX.length)]
    if (!path) throw `unknown icon ${hash}`
    ctx.scale(4, 4)
    ctx.strokeStyle = '#ffffff'
    ctx.lineWidth = 1.8
    ctx.lineCap = ctx.lineJoin = 'round'
    ctx.stroke(new Path2D(path))
  }
  return el.toDataURL('image/png').split(',')[1]
}

const FG = '#E8ECF4'

const button = (
  id: string,
  slot: number,
  label: string,
  icon: string,
  bg: string,
  action: ButtonDef['action'],
  more: Partial<ButtonDef> = {},
): ButtonDef => ({
  id,
  slot,
  label,
  face: { kind: 'builtin', name: icon },
  bg,
  fg: FG,
  mode: 'tap',
  action,
  state: null,
  ...more,
})

const DECK: DeckConfig = {
  version: 1,
  home: 'main',
  pages: [
    {
      id: 'main',
      name: 'Main',
      parent: null,
      rows: 3,
      cols: 5,
      buttons: [
        button('copy', 0, 'Copy', 'copy', '#1F2937', { type: 'hotkey', chord: 'ctrl+c' }),
        button('paste', 1, 'Paste', 'paste', '#1F2937', { type: 'hotkey', chord: 'ctrl+v' }),
        button('undo', 2, 'Undo', 'undo', '#1F2937', { type: 'hotkey', chord: 'ctrl+z' }),
        button('desktop', 3, 'Desktop', 'desktop', '#1E3A8A', { type: 'hotkey', chord: 'meta+d' }),
        button(
          'talk',
          4,
          'Talk',
          'mic',
          '#B91C1C',
          { type: 'hotkey', chord: 'f13' },
          { mode: 'hold' },
        ),
        button('prev', 5, 'Previous', 'prev', '#3B1F4F', { type: 'media', key: 'prev' }),
        button('play', 6, 'Play', 'play-pause', '#3B1F4F', { type: 'media', key: 'playPause' }),
        button('next', 7, 'Next', 'next', '#3B1F4F', { type: 'media', key: 'next' }),
        button(
          'volume',
          8,
          'Volume',
          'volume',
          '#3B1F4F',
          { type: 'system', op: 'volume' },
          { mode: 'slider' },
        ),
        button('cpu', 10, 'CPU', 'cpu', '#1E3A5F', { type: 'monitor', metric: 'cpu' }),
        button('focus', 11, 'Focus', 'timer', '#1E3A5F', { type: 'timer', minutes: 25 }),
        button('open-stream', 14, 'Stream', 'folder', '#134E4A', {
          type: 'page',
          op: 'open',
          target: 'stream',
        }),
      ],
    },
    {
      id: 'stream',
      name: 'Stream',
      parent: 'main',
      rows: 2,
      cols: 4,
      buttons: [
        button(
          'record',
          1,
          'Record',
          'record',
          '#3B1F4F',
          { type: 'obs', op: 'toggleRecord' },
          { state: { onBg: '#B91C1C', onLabel: 'REC' } },
        ),
        button('camera-scene', 2, 'Camera', 'scene', '#3B1F4F', {
          type: 'obs',
          op: 'setScene',
          scene: 'Camera',
        }),
      ],
    },
    {
      id: 'office',
      name: 'Office & Call',
      parent: null,
      rows: 2,
      cols: 4,
      buttons: [
        button('office-copy', 0, 'Copy', 'copy', '#1F2937', { type: 'hotkey', chord: 'ctrl+c' }),
        button('office-paste', 1, 'Paste', 'paste', '#1F2937', { type: 'hotkey', chord: 'ctrl+v' }),
        button('office-undo', 2, 'Undo', 'undo', '#1F2937', { type: 'hotkey', chord: 'ctrl+z' }),
        button('office-browser', 3, 'Browser', 'browser', '#1F2937', {
          type: 'url',
          url: 'https://www.google.com',
        }),
        button('office-mic', 4, 'Mic', 'mic', '#134E4A', { type: 'system', op: 'micMute' }),
        button(
          'office-volume',
          5,
          'Volume',
          'volume',
          '#3B1F4F',
          { type: 'system', op: 'volume' },
          { mode: 'slider' },
        ),
      ],
    },
    {
      id: 'dev',
      name: 'Dev',
      parent: null,
      rows: 2,
      cols: 4,
      buttons: [
        button('dev-terminal', 0, 'Terminal', 'terminal', '#2A1E4A', {
          type: 'hotkey',
          chord: 'ctrl+grave',
        }),
        button('dev-build', 1, 'Build', 'run-build', '#2A1E4A', {
          type: 'hotkey',
          chord: 'ctrl+shift+b',
        }),
        button('dev-undo', 2, 'Undo', 'undo', '#1F2937', { type: 'hotkey', chord: 'ctrl+z' }),
        button(
          'dev-volume',
          4,
          'Volume',
          'volume',
          '#3B1F4F',
          { type: 'system', op: 'volume' },
          { mode: 'slider' },
        ),
      ],
    },
    // On no page, and no button leads to it.
    {
      id: 'travel',
      name: 'Travel',
      parent: null,
      rows: 2,
      cols: 3,
      buttons: [
        button('sleep-now', 0, 'Lock', 'moon', '#1F2937', { type: 'hotkey', chord: 'meta+l' }),
      ],
    },
  ],
}

const preset = (
  group: Preset['group'],
  bg: string,
  id: string,
  name: string,
  icon: string,
  action: Preset['action'],
  more: Partial<Preset> = {},
): Preset => ({
  id,
  name,
  group,
  face: { kind: 'builtin', name: icon },
  action,
  bg,
  mode: 'tap',
  ...more,
})

const PRESETS: Preset[] = [
  preset('office', '#1F2937', 'copy', 'Copy', 'copy', { type: 'hotkey', chord: 'ctrl+c' }),
  preset('office', '#1F2937', 'paste', 'Paste', 'paste', { type: 'hotkey', chord: 'ctrl+v' }),
  preset('office', '#1F2937', 'undo', 'Undo', 'undo', { type: 'hotkey', chord: 'ctrl+z' }),
  preset('office', '#1F2937', 'open-browser', 'Open browser', 'browser', {
    type: 'url',
    url: 'https://www.google.com',
  }),
  preset('stream', '#3B1F4F', 'play-pause', 'Play/Pause', 'play-pause', {
    type: 'media',
    key: 'playPause',
  }),
  preset(
    'stream',
    '#3B1F4F',
    'obs-stream',
    'OBS stream',
    'stream',
    { type: 'obs', op: 'toggleStream' },
    { state: { onBg: '#B91C1C', onLabel: 'LIVE' } },
  ),
  preset('stream', '#3B1F4F', 'obs-scene', 'OBS scene', 'scene', {
    type: 'obs',
    op: 'setScene',
    scene: '',
  }),
  preset(
    'stream',
    '#3B1F4F',
    'system-volume',
    'Volume',
    'volume',
    { type: 'system', op: 'volume' },
    { mode: 'slider' },
  ),
  preset('system', '#1E3A5F', 'monitor-cpu', 'CPU', 'cpu', { type: 'monitor', metric: 'cpu' }),
  preset('system', '#1E3A5F', 'timer-pomodoro', 'Pomodoro 25', 'timer', {
    type: 'timer',
    minutes: 25,
  }),
  preset(
    'system',
    '#1E3A5F',
    'power-sleep',
    'Sleep',
    'sleep',
    { type: 'power', op: 'sleep' },
    { mode: 'confirm' },
  ),
  preset(
    'meeting',
    '#134E4A',
    'teams-mute',
    'Teams mute',
    'mic-off',
    { type: 'hotkey', chord: 'ctrl+shift+m' },
    { app: 'teams' },
  ),
  preset(
    'meeting',
    '#134E4A',
    'zoom-mute',
    'Zoom mute',
    'mic-off',
    { type: 'hotkey', chord: 'alt+a' },
    { app: 'zoom' },
  ),
  preset('window', '#3F2D1F', 'win-maximize', 'Maximize', 'maximize', {
    type: 'hotkey',
    chord: 'meta+up',
  }),
  preset('dev', '#2A1E4A', 'dev-terminal', 'Terminal', 'terminal', {
    type: 'launch',
    target: 'wt.exe',
    args: [],
  }),
  preset('dev', '#2A1E4A', 'dev-run-build', 'Run / Build', 'run-build', {
    type: 'hotkey',
    chord: 'ctrl+shift+b',
  }),
]

const OBS_LISTS: ObsLists = {
  scenes: ['Camera', 'Screen'],
  inputs: ['Microphone', 'Desktop audio'],
  items: [
    { scene: 'Camera', source: 'Webcam' },
    { scene: 'Camera', source: 'Microphone' },
    { scene: 'Screen', source: 'Display' },
  ],
}

// ---------------------------------------------------------------- computer readings

/** A smooth value between `lo` and `hi` that depends only on the time. */
function wave(t: number, periodMs: number, lo: number, hi: number): number {
  const a = Math.sin((2 * Math.PI * t) / periodMs)
  const b = Math.sin((2 * Math.PI * t) / (periodMs * 0.37) + 1)
  return lo + ((hi - lo) * (2 + 1.3 * a + 0.7 * b)) / 4
}

const RAM_TOTAL_MB = 32_768

const readings = (t: number) => ({
  cpu: wave(t, 5 * MINUTE, 6, 68),
  gpu: wave(t, 9 * MINUTE, 2, 82),
  cpuTemp: wave(t, 11 * MINUTE, 44, 71),
  gpuTemp: wave(t, 13 * MINUTE, 41, 66),
  ramPct: wave(t, 23 * MINUTE, 48, 67),
  down: Math.round(wave(t, 3 * MINUTE, 40_000, 9_500_000)),
  up: Math.round(wave(t, 4 * MINUTE, 15_000, 1_400_000)),
})

function stats(t: number) {
  const r = readings(t)
  return {
    t,
    cpu: {
      name: 'AMD Ryzen 7 5700X3D',
      loadPct: r.cpu,
      clockMHz: Math.round(wave(t, 2 * MINUTE, 3400, 4100)),
      tempC: r.cpuTemp,
      powerW: null,
      voltageV: null,
      coreLoadPct: Array.from({ length: 16 }, (_, i) => wave(t + i * 17_000, 2 * MINUTE, 2, 90)),
    },
    gpu: {
      name: 'NVIDIA GeForce RTX 3080 Ti',
      loadPct: r.gpu,
      tempC: r.gpuTemp,
      hotspotC: null,
      powerW: 60 + r.gpu * 2.4,
      vramUsedMB: Math.round(wave(t, 17 * MINUTE, 1500, 7800)),
      vramTotalMB: 12_288,
      clockMHz: Math.round(wave(t, 9 * MINUTE, 360, 1750)),
    },
    ram: { usedMB: Math.round((r.ramPct / 100) * RAM_TOTAL_MB), totalMB: RAM_TOTAL_MB },
    disks: [
      { name: 'C:', usedGB: 612, totalGB: 931 },
      { name: 'D:', usedGB: 1240, totalGB: 3726 },
    ],
    net: { downBps: r.down, upBps: r.up },
  }
}

const HISTORY_STEP = 5000

/** One hour of points, five seconds apart. */
function history(now: number) {
  const last = Math.floor(now / HISTORY_STEP)
  return Array.from({ length: HOUR / HISTORY_STEP }, (_, i) => {
    const t = (last - HOUR / HISTORY_STEP + 1 + i) * HISTORY_STEP
    const r = readings(t)
    return {
      t,
      cpuLoadPct: r.cpu,
      gpuLoadPct: r.gpu,
      cpuTempC: r.cpuTemp,
      gpuTempC: r.gpuTemp,
      ramPct: r.ramPct,
      downBps: r.down,
      upBps: r.up,
    }
  })
}

function procs(now: number) {
  const entry = (name: string, lo: number, hi: number, memMB: number, period: number) => ({
    name,
    cpuPct: wave(now, period * MINUTE, lo, hi),
    memMB,
  })
  const all = [
    entry('code.exe', 2, 18, 1840, 3),
    entry('chrome.exe', 1, 14, 2310, 4),
    entry('rust-analyzer.exe', 0, 22, 1620, 5),
    entry('obs64.exe', 4, 9, 540, 7),
    entry('spotify.exe', 0, 3, 310, 2),
    entry('explorer.exe', 0, 2, 190, 6),
  ]
  return {
    byCpu: [...all].sort((a, b) => b.cpuPct - a.cpuPct),
    byMem: [...all].sort((a, b) => b.memMB - a.memMB),
  }
}

const TRACK_MS = 241_000

const media = (now: number, startedAt: number) => ({
  app: 'Spotify',
  title: 'Northern Lights',
  artist: 'The Examples',
  album: 'First Light',
  playing: true,
  positionMs: (now - startedAt) % TRACK_MS,
  durationMs: TRACK_MS,
  at: now,
  art: COVER_HASH,
})

// ---------------------------------------------------------------- planner

const PLACES: PlaceView[] = [
  {
    name: 'Hanoi',
    country: 'Vietnam',
    admin1: 'Hanoi',
    lat: 21.0245,
    lon: 105.8412,
    timezone: 'Asia/Bangkok',
  },
  {
    name: 'Hamburg',
    country: 'Germany',
    admin1: 'Hamburg',
    lat: 53.5507,
    lon: 9.993,
    timezone: 'Europe/Berlin',
  },
  {
    name: 'Tokyo',
    country: 'Japan',
    admin1: 'Tokyo',
    lat: 35.6895,
    lon: 139.6917,
    timezone: 'Asia/Tokyo',
  },
]

/** Local calendar date, `YYYY-MM-DD`. */
function isoDate(t: number): string {
  const d = new Date(t)
  const two = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`
}

function weather(place: SavedPlace, now: number): WeatherMessage {
  const daily = [
    { code: 2, maxC: 27, minC: 19.5 },
    { code: 61, maxC: 25, minC: 19 },
    { code: 3, maxC: 24, minC: 18.5 },
    { code: 0, maxC: 26, minC: 18 },
    { code: 95, maxC: 23, minC: 20 },
  ].map((day, i) => ({ date: isoDate(now + i * DAY), ...day }))
  const hour = new Date(now).getHours()
  return {
    place: { name: place.name, country: place.country },
    current: { tempC: 24.5, code: 2, windKmh: 9, isDay: hour >= 6 && hour < 18 },
    daily,
    updatedAt: now - 4 * MINUTE,
  }
}

const sampleTodos = (now: number): Todo[] => [
  {
    id: 'todo-1',
    title: 'Send the weekly report',
    note: 'Include the build times',
    due: isoDate(now),
    dueTime: '16:30',
    done: false,
    order: 0,
  },
  {
    id: 'todo-2',
    title: 'Book the meeting room',
    note: '',
    due: isoDate(now + DAY),
    done: false,
    order: 1,
  },
  { id: 'todo-3', title: 'Buy coffee', note: '', due: null, done: true, order: 2 },
]

// ---------------------------------------------------------------- plugins
// Copy of `KNOWN` in crates/deckstudio-core/src/plugins.rs.

const builtIn = (id: string, name: string, description: string): Plugin => ({
  ...{ id, name, description },
  ...{ builtIn: true, supported: true, installed: true, enabled: true },
  ...{ status: 'running', error: null, state: null },
})

const download = (id: string, name: string, description: string): Plugin => ({
  ...builtIn(id, name, description),
  ...{ builtIn: false, installed: false, enabled: false, status: 'off' },
})

const samplePlugins = (): Plugin[] => [
  download(
    'webcam',
    'Webcam',
    'Use the camera of a phone as a webcam in Zoom, Teams and other apps. Needs Windows 11.',
  ),
  download(
    'microphone',
    'Microphone',
    'Use a phone as a microphone in Zoom, Teams and other apps. Needs the VB-CABLE driver.',
  ),
  builtIn(
    'phone-audio',
    'Phone audio',
    'Play the sound of this computer, or of one browser tab, on phones and in browsers.',
  ),
  builtIn('obs', 'OBS', 'Buttons that switch scenes, record, stream and mute in OBS Studio.'),
  builtIn(
    'hardware',
    'Hardware monitor',
    'Widgets and buttons with processor, memory, graphics, disk and network readings.',
  ),
  builtIn('media', 'Now playing', 'The widget with the song that is playing and its controls.'),
  builtIn('weather', 'Weather', 'The weather widget and its forecast.'),
  builtIn('planner', 'To-dos', 'Your to-do list and its reminders on the computer and on phones.'),
]

// The first `state` of the downloaded plugins; see protocol/PLUGINS.md.

const WEBCAM_READY = {
  camera: 'ready',
  error: null,
  source: null as null | object,
  inUse: false,
  settings: {
    width: 1280,
    height: 720,
    fps: 30,
    bitrate: 4_000_000,
    facing: 'back',
    mirror: false,
  } as object,
}

const CABLE = {
  id: 'cable',
  name: 'CABLE Input (VB-Audio Virtual Cable)',
  virtual: true,
  recording: 'CABLE Output',
}
const MICROPHONE_READY = {
  outputs: [
    CABLE,
    { id: 'speakers', name: 'Speakers (Realtek Audio)', virtual: false, recording: null },
  ],
  output: CABLE,
  error: null,
  source: null as null | object,
  level: 0,
  settings: { output: null, gain: 100, muted: false, noiseSuppression: true } as {
    output: string | null
  },
}

const READY: Record<string, object> = { webcam: WEBCAM_READY, microphone: MICROPHONE_READY }

// ---------------------------------------------------------------- commands

type TodoInput = Pick<Todo, 'title' | 'note' | 'due' | 'dueTime'>
type Handler = (args: never) => unknown
type Emit = (event: string, payload: unknown) => void

const unavailable = () => {
  // The backend rejects with plain strings, so the UI shows them without an "Error:" prefix.
  throw 'Not available in demo'
}

/** What to show, from the address of the page: `?webcam=ready&cable=none`. */
export interface DemoOptions {
  webcam?: string | null
  microphone?: string | null
  cable?: string | null
  phones?: string | null
  /** `many`: a set on two pages, and a page that starts in a folder. */
  sets?: string | null
}

/** A fresh in-memory backend; `send` sends the events the agent would send. */
export function createDemo(
  send: Emit,
  options: DemoOptions = {},
): (cmd: string, args?: unknown) => unknown {
  // Nobody listens while the first state is made.
  let made = false
  const emit: Emit = (event, payload) => {
    if (made) send(event, payload)
  }
  const startedAt = Date.now()
  let panel: { version: number; pages: unknown[] } = {
    version: 1,
    pages: DEFAULT_PAGES.map((id) => ({ ...TEMPLATES.find((t) => t.id === id)!, enabled: true })),
  }
  if (options.sets === 'many') {
    const show = (id: string, name: string, set: string) => ({
      ...template(id, name, 'star', [[0, 0, 12, 6, 'deck', { page: set }]]),
      enabled: true,
    })
    panel.pages.push(show('second', 'Second desk', 'office'), show('live', 'Live', 'stream'))
  }
  let deck = DECK
  let devices: DeviceView[] = [
    {
      deviceId: 'demo-phone-1',
      name: 'Pixel 8',
      pairedAt: startedAt - 21 * DAY,
      lastSeen: startedAt,
      connected: true,
    },
    {
      deviceId: 'demo-phone-2',
      name: 'Galaxy S9 (desk)',
      pairedAt: startedAt - 6 * DAY,
      lastSeen: startedAt - 3 * HOUR,
      connected: false,
    },
  ]
  let place: SavedPlace | null = PLACES[0]
  let todos = sampleTodos(startedAt)
  let nextTodo = 4
  let alerts: AlertSettings = {
    todoReminders: true,
    leadMinutes: 30,
    dayTime: '09:00',
    batteryAlerts: true,
    batteryFirst: 20,
    batterySecond: 10,
  }
  let obs: ObsSettings = {
    enabled: true,
    host: '127.0.0.1',
    port: 4455,
    hasPassword: true,
    passwordFallback: false,
    settingsError: null,
  }
  let autostart = true
  let cable: Cable = 'bundled'
  const plugins = samplePlugins()
  let previewAuto = true
  const pluginOf = (id: string): Plugin => {
    const plugin = plugins.find((p) => p.id === id)
    if (!plugin) throw `unknown plugin ${id}`
    return plugin
  }
  const changePlugin = (id: string, patch: Partial<Plugin>) => {
    const plugin = Object.assign(pluginOf(id), patch)
    plugin.status = plugin.enabled ? 'running' : 'off'
    if (id in READY && !patch.state) plugin.state = plugin.enabled ? READY[id] : null
    emit('plugins-changed', null)
    if (id === 'obs') emit('obs-status', obsStatus())
    return null
  }
  for (const id of ['webcam', 'microphone'] as const) {
    const wanted = options[id]
    if (!wanted) continue
    const on = wanted !== 'off'
    changePlugin(id, { installed: true, enabled: on })
    if (wanted === 'failed') {
      Object.assign(pluginOf(id), { status: 'failed', error: 'It stopped too often.', state: null })
    }
  }
  if (options.cable === 'none') {
    const state = { ...MICROPHONE_READY, outputs: MICROPHONE_READY.outputs.slice(1), output: null }
    changePlugin('microphone', { installed: true, enabled: true, state })
  }
  const phoneAudio: PhoneAudio = {
    supported: true,
    error: null,
    listeners: [
      { kind: 'phone', id: 1, deviceId: 'demo-phone-1', name: 'Pixel 8', volume: 80 },
      { kind: 'browser', id: 2, ip: '192.168.1.31' },
    ],
    idlePhones: [],
    browser: null,
    tabShared: false,
  }
  if (options.phones === 'none') {
    devices = []
    phoneAudio.listeners = []
    phoneAudio.idlePhones = []
  }
  made = true

  const obsStatus = (): ObsStatus => ({
    state: obs.enabled && pluginOf('obs').enabled ? 'connected' : 'disabled',
  })
  const agendaChanged = () => emit('dashboard-changed', { kind: 'agenda' })
  const editTodo = (id: string, patch: Partial<Todo>): Todo => {
    const next = todos.find((t) => t.id === id)
    if (!next) throw `unknown to-do ${id}`
    Object.assign(next, patch)
    agendaChanged()
    return next
  }

  const handlers: Record<string, Handler> = {
    server_info: (): ServerInfo => ({
      addresses: ['192.168.1.24'],
      port: PORT,
      connected: devices.filter((d) => d.connected).length,
      error: null,
      agentId: 'demo-agent',
      configDir: 'C:\\Users\\demo\\AppData\\Roaming\\DeckStudio',
    }),

    app_download: () => null,
    start_pairing: (): PairingView => ({
      uri: 'deckstudio://demo',
      qrSvg: DEMO_QR,
      host: '192.168.1.24',
      port: PORT,
      expiresInMs: 120_000,
    }),
    cancel_pairing: () => null,
    list_devices: () => devices,
    revoke_device: ({ deviceId }: { deviceId: string }) => {
      const known = devices.some((d) => d.deviceId === deviceId)
      devices = devices.filter((d) => d.deviceId !== deviceId)
      if (known) emit('devices-changed', { kind: 'revoked', deviceId })
      return known
    },

    phone_audio: () => phoneAudio,
    set_speaker_volume: ({ deviceId, pct }: { deviceId: string; pct: number }) => {
      for (const l of phoneAudio.listeners) {
        if (l.kind === 'phone' && l.deviceId === deviceId) l.volume = pct
      }
      return null
    },
    play_on_phone: ({ deviceId }: { deviceId: string }) => {
      const phone = phoneAudio.idlePhones.find((p) => p.deviceId === deviceId)
      if (!phone) throw new Error('This phone is not connected.')
      phoneAudio.idlePhones = phoneAudio.idlePhones.filter((p) => p !== phone)
      phoneAudio.listeners.push({ kind: 'phone', id: 1, volume: 80, ...phone })
      return null
    },
    disconnect_listener: ({ id }: { id: number }) => {
      const gone = phoneAudio.listeners.find((l) => l.id === id)
      phoneAudio.listeners = phoneAudio.listeners.filter((l) => l !== gone)
      if (gone?.kind === 'phone') {
        phoneAudio.idlePhones.push({ deviceId: gone.deviceId, name: gone.name })
      }
      return gone !== undefined
    },
    set_browser_listening: ({ on }: { on: boolean }) => {
      phoneAudio.browser = on ? DEMO_LINK : null
      return null
    },
    new_browser_link: () => null,
    tab_browsers: (): TabBrowser[] => [
      { id: 'chrome', sharesTabSound: true },
      { id: 'edge', sharesTabSound: true },
    ],
    open_tab_page: unavailable,
    stop_tab: () => {
      phoneAudio.tabShared = false
      return null
    },

    plugins: () => plugins,
    plugins_problem: () => null,
    install_plugin: ({ id }: { id: string }) =>
      changePlugin(id, { installed: true, enabled: true }),
    uninstall_plugin: ({ id }: { id: string }) =>
      changePlugin(id, { installed: false, enabled: false }),
    enable_plugin: ({ id, on }: { id: string; on: boolean }) => changePlugin(id, { enabled: on }),
    plugin_call: ({ id, method, params }: { id: string; method: string; params: object }) => {
      const state = pluginOf(id).state
      if (!state) throw `${pluginOf(id).name} is not running`
      if (method === 'preview') return { number: 0, image: null }
      const change = (patch: object) => changePlugin(id, { state: { ...state, ...patch } })
      const found = devices.find((d) => 'deviceId' in params && d.deviceId === params.deviceId)
      const phone = found && { deviceId: found.deviceId, name: found.name }
      if (id === 'microphone') {
        if (method !== 'settings') return change({ source: phone ?? null, level: phone ? 42 : 0 })
        const wanted = (params as typeof MICROPHONE_READY.settings).output ?? CABLE.id
        const output = MICROPHONE_READY.outputs.find((o) => o.id === wanted) ?? null
        return change({ settings: params, output })
      }
      if (method === 'settings') return change({ settings: params })
      return change({ source: phone ? { ...phone, width: 1280, height: 720, fps: 30 } : null })
    },
    open_link: unavailable,
    cable: () => cable,
    install_cable: () => {
      cable = 'restart'
      return null
    },
    show_webcam_preview: unavailable,
    webcam_preview_auto: () => previewAuto,
    set_webcam_preview_auto: ({ on }: { on: boolean }) => {
      previewAuto = on
      return null
    },

    search_places: ({ query }: { query: string }) =>
      PLACES.filter((p) => p.name.toLowerCase().startsWith(query.trim().toLowerCase())),
    get_place: () => place,
    set_place: (args: { place: SavedPlace | null }) => {
      place = args.place
      emit('dashboard-changed', { kind: 'place' })
      return null
    },
    weather_now: () => place && weather(place, Date.now()),

    list_todos: () => todos,
    add_todo: ({ title, note, due, dueTime }: TodoInput) => {
      const order = Math.max(-1, ...todos.map((t) => t.order)) + 1
      const todo: Todo = { id: `todo-${nextTodo++}`, title, note, due, dueTime, done: false, order }
      todos.push(todo)
      agendaChanged()
      return todo
    },
    update_todo: ({ id, title, note, due, dueTime }: TodoInput & { id: string }) =>
      editTodo(id, { title, note, due, dueTime }),
    set_todo_done: ({ id, done }: { id: string; done: boolean }) => {
      editTodo(id, { done })
      return null
    },
    remove_todo: ({ id }: { id: string }) => {
      if (!todos.some((t) => t.id === id)) throw `unknown to-do ${id}`
      todos = todos.filter((t) => t.id !== id)
      agendaChanged()
      return null
    },
    reorder_todos: ({ ids }: { ids: string[] }) => {
      todos = todos.map((t) => ({ ...t, order: ids.indexOf(t.id) }))
      agendaChanged()
      return null
    },

    get_alerts: () => alerts,
    set_alerts: (args: { alerts: AlertSettings }) => {
      alerts = args.alerts
      emit('dashboard-changed', { kind: 'alerts' })
      return null
    },

    get_panel: () => panel,
    save_screen: (args: { panel: typeof panel; deck: DeckConfig }) => {
      const changed = JSON.stringify(args.deck) !== JSON.stringify(deck)
      panel = args.panel
      deck = args.deck
      if (changed) emit('deck-changed', null)
      return { panel, deck }
    },
    template_button_sets: () => DECK.pages.filter((p) => ['office', 'dev'].includes(p.id)),
    widget_catalog: () => CATALOG,
    panel_templates: () => TEMPLATES,
    preview_data: () => {
      const now = Date.now()
      return {
        agentName: 'DEMO-PC',
        stats: stats(now),
        history: history(now),
        weather: place && weather(place, now),
        todos,
        media: media(now, startedAt),
        procs: procs(now),
        phoneBattery: { pct: 78, charging: false },
      }
    },

    get_deck: () => deck,
    import_icon: unavailable,
    import_sound: unavailable,
    icon_data: ({ hash }: { hash: string }) => iconPng(hash),
    builtin_icons: () =>
      Object.keys(ICONS).map((name) => ({ name, hash: `${ICON_PREFIX}${name}` })),
    list_presets: () => PRESETS,
    run_action: unavailable,
    confirm_command: unavailable,
    command_output: () => null,
    run_power_confirmed: unavailable,

    get_obs_settings: () => obs,
    save_obs_settings: (next: Pick<ObsSettings, 'enabled' | 'host' | 'port'>) => {
      obs = { ...obs, enabled: next.enabled, host: next.host, port: next.port }
      emit('obs-status', obsStatus())
      return null
    },
    set_obs_password: ({ password }: { password: string | null }) => {
      obs = { ...obs, hasPassword: password !== null }
      return null
    },
    test_obs: () => ({ ok: true, version: '31.0.0' }),
    obs_lists: () => {
      if (!obs.enabled) throw 'OBS is not connected.'
      return OBS_LISTS
    },
    obs_status: obsStatus,

    'plugin:app|version': () => version,
    'plugin:autostart|is_enabled': () => autostart,
    'plugin:autostart|enable': () => {
      autostart = true
      return null
    },
    'plugin:autostart|disable': () => {
      autostart = false
      return null
    },
    'plugin:dialog|open': unavailable,
  }

  return (cmd, args = {}) => {
    if (!Object.hasOwn(handlers, cmd)) throw `demo: unknown command ${cmd}`
    // Copies both ways, as over the real IPC: no object is shared with the UI.
    return structuredClone(handlers[cmd](structuredClone(args) as never))
  }
}

/** Installs the demo backend. Call before the first render, only outside Tauri. */
export function installDemo(): void {
  mockWindows('main')
  mockIPC(
    createDemo(
      (event, payload) => void emit(event, payload),
      Object.fromEntries(new URLSearchParams(location.search)),
    ),
    { shouldMockEvents: true },
  )
}
