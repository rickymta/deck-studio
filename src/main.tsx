import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import App from './App'
import './index.css'
import { installDemo, isTauri } from './lib/demo'

// Opened in a plain browser: answer every backend call from sample data.
if (!isTauri) installDemo()

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
