// Plays the computer for webcam and microphone of the Android app, without DeckStudio: pairs with the phone, asks
// for the camera or the microphone, saves the H.264 or the sound it gets and measures it. No packages needed. Listens on 127.0.0.1 only:
//
//   node fake-computer.mjs <port> <folder for recordings>
//   adb reverse tcp:<port> tcp:<port>       then paste the printed link into the app
//
// The recordings are of real people and rooms: delete them afterwards.
//
// Commands:  curl "127.0.0.1:<port>/do?cmd=start"      also: stop, keyframe, stats, revoke, clear, pictures
//            curl "127.0.0.1:<port>/do?cmd=settings&width=640&facing=front"
//            curl "127.0.0.1:<port>/do?cmd=plugins&ids=obs,webcam"      ids=none: like DeckStudio 0.0.5
//            curl "127.0.0.1:<port>/do?cmd=stall&ms=3000"               stops reading for a while
//            curl "127.0.0.1:<port>/do?cmd=drop"                        ends the camera's connection; dropdeck: the other one
// Microphone: &of=microphone with start, stop, stall, drop, stats, clear; noise=0 or 1 with settings.
// Sound (48 kHz mono, 16 bit) is saved as .pcm.  cmd=speaker: the phone plays silence of the computer, too.
import crypto from 'node:crypto'
import fs from 'node:fs'
import http from 'node:http'
import path from 'node:path'

const [port, folder] = [Number(process.argv[2]), process.argv[3]]
if (!port || !folder) throw new Error('usage: node fake-computer.mjs <port> <folder>')
fs.mkdirSync(folder, { recursive: true })

const b64 = (b) => b.toString('base64url')
const hmac = (key, ...parts) => crypto.createHmac('sha256', key).update(Buffer.concat(parts)).digest()
const hkdf = (ikm, salt, info) => Buffer.from(crypto.hkdfSync('sha256', ikm, salt, info, 32))
const now = () => performance.timeOrigin + performance.now()

// The pairing is kept in the folder, so that the script can be restarted. It is worth nothing elsewhere.
const stateFile = path.join(folder, 'pairing.json')
const state = fs.existsSync(stateFile)
  ? JSON.parse(fs.readFileSync(stateFile, 'utf8'))
  : { agentId: b64(crypto.randomBytes(16)), tokens: {} }
const save = () => fs.writeFileSync(stateFile, JSON.stringify(state))
save()
const secret = crypto.randomBytes(32)
console.log(`deckstudio://pair?host=127.0.0.1&port=${port}&secret=${b64(secret)}&fp=${state.agentId}`)

let ids = ['webcam', 'microphone', 'phone-audio']
let settings = { width: 1280, height: 720, fps: 30, bitrate: 4_000_000, facing: 'back' }
let decks = new Set()
let camera = null, microphone = null
let noiseSuppression = true
const log = (...a) => console.log(new Date().toISOString().slice(11, 23), ...a)

/** One WebSocket: hands over whole messages, answers pings. */
class Socket {
  constructor(raw, key) {
    this.raw = raw
    const accept = crypto.createHash('sha1').update(key + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64')
    raw.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`)
    raw.setNoDelay(true)
    let chunks = [], have = 0, parts = []
    raw.on('error', () => {})
    raw.on('close', () => this.onclose?.())
    raw.on('data', (d) => {
      chunks.push(d)
      have += d.length
      for (;;) {
        if (have < 2) return
        if (chunks.length > 1 && (this.need ?? 0) <= have) chunks = [Buffer.concat(chunks)]
        if (chunks.length > 1) return
        const b = chunks[0]
        let len = b[1] & 127, at = 2
        if (len === 126) { if (have < 4) return; len = b.readUInt16BE(2); at = 4 }
        else if (len === 127) { if (have < 10) return; len = Number(b.readBigUInt64BE(2)); at = 10 }
        this.need = at + 4 + len
        if (have < this.need) return
        const mask = b.subarray(at, at + 4)
        const data = Buffer.from(b.subarray(at + 4, this.need))
        for (let i = 0; i < len; i++) data[i] ^= mask[i & 3]
        chunks = [b.subarray(this.need)]
        have -= this.need
        this.need = 0
        const op = b[0] & 15
        if (op === 8) return this.close()
        if (op === 9) { this.frame(10, data); continue }
        if (op === 10) continue
        if (op) this.binary = op === 2
        parts.push(data)
        if (b[0] & 128) { const m = Buffer.concat(parts); parts = []; this.onmessage?.(m, this.binary) }
      }
    })
  }
  frame(op, data) {
    const h = data.length < 126 ? Buffer.from([128 | op, data.length]) : Buffer.from([128 | op, 126, data.length >> 8, data.length & 255])
    this.raw.write(Buffer.concat([h, data]))
  }
  close() { this.frame(8, Buffer.from([3, 232])); this.raw.end() }
}

/** The handshake of PROTOCOL.md; then `session` has send(json or Buffer), and gets onjson and ondata. */
function handshake(ws, onReady) {
  let c2s, s2c, device, nonceC, nonceS, up = 0n, down = 0n, token
  const nonce = (n) => { const b = Buffer.alloc(12); b.writeBigUInt64BE(n, 4); return b }
  const text = (m) => ws.frame(1, Buffer.from(JSON.stringify(m)))
  const refuse = (code) => { text({ type: 'error', code, message: code }); ws.close() }
  const session = {
    send(m) {
      const c = crypto.createCipheriv('aes-256-gcm', s2c, nonce(down++)).setAAD(Buffer.from('deckstudio/v2'))
      const plain = Buffer.isBuffer(m) ? m : Buffer.from(JSON.stringify(m))
      ws.frame(2, Buffer.concat([c.update(plain), c.final(), c.getAuthTag()]))
    },
    ws,
  }
  ws.onmessage = (m, binary) => {
    if (c2s) {
      if (!binary) return ws.close()
      const d = crypto.createDecipheriv('aes-256-gcm', c2s, nonce(up++)).setAAD(Buffer.from('deckstudio/v2'))
      d.setAuthTag(m.subarray(-16))
      const plain = Buffer.concat([d.update(m.subarray(0, -16)), d.final()])
      if (plain[0] === 1) return session.ondata?.(plain)
      const json = JSON.parse(plain)
      if (json.type === 'ping') { session.onping?.(json.t); return session.send({ type: 'pong', t: json.t }) }
      return session.onjson?.(json)
    }
    const j = JSON.parse(m)
    if (j.type === 'pair') {
      const good = hmac(secret, Buffer.from(j.deviceId), Buffer.from(j.nonce, 'base64url'))
      if (b64(good) !== j.proof) return refuse('pairingFailed')
      state.tokens[j.deviceId] = b64(hkdf(secret, Buffer.alloc(0), `deckstudio/v2/token/${j.deviceId}`))
      save()
      text({ type: 'paired', agentId: state.agentId })
    } else if (j.type === 'hello') {
      device = j.deviceId
      if (!state.tokens[device]) return refuse('unknownDevice')
      token = Buffer.from(state.tokens[device], 'base64url')
      nonceC = Buffer.from(j.nonceC, 'base64url')
      nonceS = crypto.randomBytes(16)
      text({ type: 'challenge', nonceS: b64(nonceS) })
    } else if (j.type === 'auth') {
      if (b64(hmac(token, nonceC, nonceS)) !== j.mac) return refuse('authFailed')
      const salt = Buffer.concat([nonceC, nonceS])
      c2s = hkdf(token, salt, 'deckstudio/v2/c2s')
      s2c = hkdf(token, salt, 'deckstudio/v2/s2c')
      session.send({ type: 'welcome', agentName: 'Fake computer', agentVersion: '0.0.6', agentId: state.agentId })
      onReady(session)
    }
  }
}

function deck(s) {
  log('deck connected')
  decks.add(s)
  s.ws.onclose = () => { decks.delete(s); log('deck gone') }
  s.send({ type: 'layout', pageId: 'main', rows: 1, cols: 1, buttons: [] })
  if (ids) s.send({ type: 'plugins', ids })
}

/** Phone clock (elapsedRealtime, ms) to ours, from the ping that took the least time. */
let clock = Infinity
const pictures = []
let file = null, files = 0, format = null

const tell = (s, m) => s?.send(Buffer.concat([Buffer.from([1, 0]), Buffer.from(JSON.stringify(m))]))
const command = (m) => tell(camera, m)

/** False, after saying so, when the plugin does not run. */
function runs(s, id) {
  if (!ids || ids.includes(id)) return true
  s.send({ type: 'error', code: 'unavailable', message: id + ' does not run' })
  s.ws.close()
  return false
}

const sounds = []
function mic(s) {
  if (!runs(s, 'microphone')) return
  log('microphone connected')
  microphone = s
  let file = null
  s.ws.onclose = () => { if (microphone === s) microphone = null; log('microphone gone') }
  s.onping = (t) => { clock = Math.min(clock, now() - t) }
  s.ondata = (m) => {
    if (m[1] === 0) {
      log('sound format', m.subarray(2).toString())
      file = path.join(folder, `${++files}-microphone.pcm`)
      return fs.writeFileSync(file, '')
    }
    const pcm = m.subarray(10)
    if (!file) return log('SOUND BEFORE FORMAT')
    if (pcm.length !== 960) log('ODD FRAME', pcm.length)
    let sum = 0, peak = 0
    for (let i = 0; i < pcm.length; i += 2) { const v = pcm.readInt16LE(i); sum += v * v; peak = Math.max(peak, Math.abs(v)) }
    sounds.push({ at: now(), pts: Number(m.readBigUInt64BE(2)) / 1000, sum, peak })
    fs.appendFileSync(file, pcm)
  }
  tell(s, { type: 'settings', noiseSuppression })
}

function speaker(s) {
  if (!runs(s, 'phone-audio')) return
  log('speaker connected')
  s.send({ type: 'speaker', sampleRate: 48000, channels: 2, frameMs: 10 })
  const frame = Buffer.concat([Buffer.from([1]), Buffer.alloc(1920)])
  const from = now()
  let sent = 0
  const timer = setInterval(() => { for (; sent < (now() - from) / 10; sent++) s.send(frame) }, 5)
  s.ws.onclose = () => { clearInterval(timer); log('speaker gone') }
}

function webcam(s) {
  if (!runs(s, 'webcam')) return
  log('camera connected')
  camera = s
  s.ws.onclose = () => { if (camera === s) camera = null; file = null; format = null; log('camera gone') }
  s.onping = (t) => { clock = Math.min(clock, now() - t) }
  s.ondata = (m) => {
    if (m[1] === 0) {
      format = JSON.parse(m.subarray(2))
      log('format', JSON.stringify(format))
      const name = `${++files}-${format.facing}-${format.width}x${format.height}-r${format.rotation}.h264`
      file = path.join(folder, name)
      return fs.writeFileSync(file, '')
    }
    const p = { at: now(), key: (m[2] & 1) === 1, pts: Number(m.readBigUInt64BE(3)) / 1000, size: m.length - 11 }
    const unit = m.subarray(11)
    p.file = files
    p.nals = nals(unit)
    if (!format) log('PICTURE BEFORE FORMAT')
    if (p.key && !(p.nals[0] === 7 && p.nals.includes(8))) log('KEY FRAME WITHOUT SPS/PPS', p.nals)
    pictures.push(p)
    if (file) fs.appendFileSync(file, unit)
  }
  command({ type: 'settings', ...settings })
}

function nals(b) {
  const out = []
  for (let i = 0; i + 3 < b.length && out.length < 6; i++) {
    if (b[i] === 0 && b[i + 1] === 0 && b[i + 2] === 1) out.push(b[i + 3] & 31)
  }
  return out
}

const quantiles = (v) => {
  const s = v.toSorted((a, b) => a - b)
  const at = (q) => Math.round(s[Math.min(s.length - 1, Math.floor(q * s.length))] * 10) / 10
  return { min: at(0), median: at(0.5), p95: at(0.95), max: at(1) }
}
const gaps = (v) => v.slice(1).map((x, i) => x - v[i])

/** The same for the sound. `holes`: where the times of the frames jump, ms. */
function soundStats(skew) {
  if (sounds.length < 2) return { frames: sounds.length }
  const seconds = (sounds.at(-1).at - sounds[0].at) / 1000
  const db = (v) => Math.round(20 * Math.log10(Math.max(v, 0.1) / 32768) * 10) / 10
  const steps = gaps(sounds.map((s) => s.pts))
  return {
    frames: sounds.length,
    seconds: Math.round(seconds * 10) / 10,
    framesPerSecond: Math.round(((sounds.length - 1) / seconds) * 100) / 100,
    delayMs: quantiles(sounds.map((s) => s.at - (s.pts + skew) - clock)),
    gapMs: quantiles(gaps(sounds.map((s) => s.at))),
    stepMs: quantiles(steps),
    holes: steps.filter((g) => g > 15).map(Math.round),
    rmsDb: db(Math.sqrt(sounds.reduce((n, s) => n + s.sum, 0) / sounds.length / 480)),
    peakDb: db(Math.max(...sounds.map((s) => s.peak))),
    silentFrames: sounds.filter((s) => s.peak === 0).length,
  }
}

/** Of what came since the last `clear`. `skew`: elapsedRealtime minus the clock of the pictures, ms. */
function stats(skew) {
  if (pictures.length < 2) return { pictures: pictures.length }
  const keys = pictures.filter((p) => p.key)
  const seconds = (pictures.at(-1).at - pictures[0].at) / 1000
  return {
    pictures: pictures.length,
    seconds: Math.round(seconds * 10) / 10,
    fps: Math.round(((pictures.length - 1) / seconds) * 100) / 100,
    mbps: Math.round((pictures.reduce((n, p) => n + p.size, 0) * 8) / seconds / 1e4) / 100,
    delayMs: quantiles(pictures.map((p) => p.at - (p.pts + skew) - clock)),
    gapMs: quantiles(gaps(pictures.map((p) => p.at))),
    takenGapMs: quantiles(gaps(pictures.map((p) => p.pts))),
    keyFrames: keys.length,
    keyGapMs: keys.length > 1 ? quantiles(gaps(keys.map((p) => p.pts))) : null,
    biggest: Math.max(...pictures.map((p) => p.size)),
  }
}

const server = http.createServer((q, r) => {
  const u = new URL(q.url, 'http://x')
  if (u.pathname !== '/do') return r.writeHead(404).end()
  const a = Object.fromEntries(u.searchParams)
  let answer = 'ok'
  const isMic = a.of === 'microphone'
  const target = isMic ? microphone : camera
  switch (a.cmd) {
    case 'start':
      for (const d of decks) d.send({ type: 'pluginMessage', plugin: a.of ?? 'webcam', data: { type: 'start' } })
      answer = `told ${decks.size}`
      break
    case 'plugins':
      ids = a.ids === 'none' ? null : a.ids.split(',').filter(Boolean)
      if (ids) for (const d of decks) d.send({ type: 'plugins', ids })
      break
    case 'speaker': for (const d of decks) d.send({ type: 'speakerStart' }); break
    case 'settings':
      if (a.noise) {
        noiseSuppression = a.noise === '1'
        tell(microphone, { type: 'settings', noiseSuppression })
        break
      }
      for (const k of ['width', 'height', 'fps', 'bitrate']) if (a[k]) settings[k] = Number(a[k])
      if (a.facing) settings.facing = a.facing
      command({ type: 'settings', ...settings })
      answer = JSON.stringify(settings)
      break
    case 'keyframe':
    case 'stop':
      tell(target, { type: a.cmd })
      if (a.cmd === 'stop') target?.ws.close()
      break
    case 'stall': {
      const raw = target?.ws.raw
      raw?.pause()
      setTimeout(() => raw?.resume(), Number(a.ms))
      break
    }
    case 'drop': target?.ws.raw.destroy(); break
    case 'dropdeck': for (const d of decks) d.ws.raw.destroy(); break
    case 'revoke':
      state.tokens = {}
      save()
      for (const d of [...decks, camera, microphone]) d?.ws.close()
      break
    case 'clear': pictures.length = 0; sounds.length = 0; break
    case 'stats': answer = JSON.stringify((isMic ? soundStats : stats)(Number(a.skew ?? 0)), null, 1); break
    case 'pictures': answer = JSON.stringify(pictures); break
    default: answer = 'unknown'
  }
  r.end(answer + '\n')
})
server.on('upgrade', (q, raw) => {
  const run = { '/ws': deck, '/plugin/webcam': webcam, '/plugin/microphone': mic, '/audio': speaker }[q.url]
  if (!run) return raw.end('HTTP/1.1 404 Not Found\r\n\r\n')
  handshake(new Socket(raw, q.headers['sec-websocket-key']), run)
})
server.listen(port, '127.0.0.1')
