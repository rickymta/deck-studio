#!/usr/bin/env node
// Fetches the original VB-CABLE package and unpacks it, unchanged, where Tauri looks for files to
// ship with the Windows installer. VB-Audio allows this: https://vb-audio.com/Services/licensing.htm
// Never commit the package. See "VB-CABLE" in docs/release.md.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const SOURCE = 'https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip'
const SHA256 = 'bc44e8974191a5a2427d6c979e2dab08dbb09925f3f435dfa2f0ba3e45b6eb90'
const ZIP = join(ROOT, 'src-tauri/vb-cable.zip')
const FOLDER = join(ROOT, 'src-tauri/vb-cable')
/** What the app accepts before it runs the setup. */
const FILES = join(ROOT, 'crates/deckstudio-cable/vb-cable.sha256')

const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex')

/** The bytes at `url`; throws unless they have this hash. */
export async function download(url, expected) {
  const response = await fetch(url)
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`)
  const bytes = Buffer.from(await response.arrayBuffer())
  const found = sha256(bytes)
  if (found !== expected) {
    throw new Error(`${url} is not the package that was checked: SHA-256 ${found}`)
  }
  return bytes
}

/** What differs between a folder and a list in the format of `sha256sum`. */
export function differences(folder, list) {
  const wanted = new Map(
    list
      .split(/\r?\n/)
      .filter(Boolean)
      .map((line) => [line.slice(66), line.slice(0, 64)]),
  )
  const there = readdirSync(folder)
  return [
    ...[...wanted.keys()].filter((name) => !there.includes(name)),
    ...there.filter((name) => sha256(readFileSync(join(folder, name))) !== wanted.get(name)),
  ]
}

async function bundle() {
  if (process.platform !== 'win32') throw new Error('VB-CABLE is only for the Windows installer')
  if (!existsSync(ZIP) || sha256(readFileSync(ZIP)) !== SHA256) {
    console.log(`Downloading ${SOURCE} (their server is slow: up to a few minutes)`)
    writeFileSync(ZIP, await download(SOURCE, SHA256))
  }
  rmSync(FOLDER, { recursive: true, force: true })
  mkdirSync(FOLDER)
  // The tar of Windows reads zip files; the one of Git Bash does not.
  execFileSync(`${process.env.SystemRoot}\\System32\\tar.exe`, ['-xf', ZIP, '-C', FOLDER])
  const wrong = differences(FOLDER, readFileSync(FILES, 'utf8'))
  if (wrong.length) throw new Error(`${FILES} does not match the package: ${wrong.join(', ')}`)
  console.log(`VB-CABLE is in ${FOLDER}`)
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await bundle()
