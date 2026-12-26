import { getCurrentWindow } from '@tauri-apps/api/window'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import App from './App'
import WebcamPreview from './components/WebcamPreview'
import './index.css'
import { installDemo, isTauri } from './lib/demo'
import { PREVIEW_WINDOW } from './lib/webcamPreview'

// Opened in a plain browser: answer every backend call from sample data.
if (!isTauri) installDemo()

const isPreview = isTauri
  ? getCurrentWindow().label === PREVIEW_WINDOW
  : new URLSearchParams(location.search).has(PREVIEW_WINDOW)

createRoot(document.getElementById('root')!).render(
  <StrictMode>{isPreview ? <WebcamPreview /> : <App />}</StrictMode>,
)
