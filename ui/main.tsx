import { createRoot } from 'react-dom/client'
import { App } from './App'
import type { Dispatch } from './types'
import './style.css'

// Use the bridge bundled by the desktop runtime. No remote page or shell APIs.
type DesktopWindow = {
  onCloseRequested: (
    listener: (event: { preventDefault: () => void }) => void,
  ) => Promise<() => void>
  destroy: () => Promise<void>
}
declare global {
  interface Window {
    __TAURI__?: {
      core: {
        invoke: (
          command: 'workspace',
          args: { action: Parameters<Dispatch>[0] },
        ) => ReturnType<Dispatch>
      }
      window: { getCurrentWindow: () => DesktopWindow }
    }
  }
}

const desktop = window.__TAURI__
const dispatch: Dispatch = async (action) => {
  if (!desktop) throw new Error('Open Atrium in the desktop app to access your local profiles.')
  return desktop.core.invoke('workspace', { action })
}
let guard: ((close: () => void) => boolean) | undefined
function onCloseGuard(handler: typeof guard) {
  guard = handler
  return () => {
    guard = undefined
  }
}
if (desktop) {
  const win = desktop.window.getCurrentWindow()
  void win.onCloseRequested((event) => {
    if (guard?.(() => void win.destroy())) event.preventDefault()
  })
}
createRoot(document.getElementById('root')!).render(
  <App dispatch={dispatch} onCloseGuard={onCloseGuard} />,
)
