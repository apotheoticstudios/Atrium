import { createRoot } from 'react-dom/client'
import { App } from './App'
import type { Dispatch, LibraryApi } from './types'
import type { PreviewApi } from './preview'
import type { DeploymentApi } from './deployment'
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
      core: { invoke: <T>(command: string, args?: Record<string, unknown>) => Promise<T> }
      event: {
        listen: <T>(event: string, cb: (event: { payload: T }) => void) => Promise<() => void>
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
const preview: PreviewApi | undefined = desktop
  ? {
      inspect: (request) => desktop.core.invoke('inspect_profile', { request }),
      compare: (target) => desktop.core.invoke('compare_folder', { target }),
    }
  : undefined
const deployment: DeploymentApi | undefined = desktop
  ? {
      status: () => desktop.core.invoke('deployment', { request: { type: 'status' } }),
      choose: () => desktop.core.invoke('choose_deployment_folder'),
      preview: (target) => desktop.core.invoke('preview_deployment', { target }),
      apply: (id) => desktop.core.invoke('deployment', { request: { type: 'apply', id } }),
      resolve: (id, path, action) =>
        desktop.core.invoke('deployment', { request: { type: 'resolve', id, path, action } }),
      recover: (id) => desktop.core.invoke('deployment', { request: { type: 'recover', id } }),
    }
  : undefined
const library: LibraryApi | undefined = desktop
  ? {
      choose: () => desktop.core.invoke('choose_zips'),
      drop: (cb) =>
        desktop.event.listen<Parameters<typeof cb>[0]>('zip-drop', (e) => cb(e.payload)),
      progress: (cb) =>
        desktop.event.listen<Parameters<typeof cb>[0]>('import-progress', (e) => cb(e.payload)),
      importZip: (token, details) => desktop.core.invoke('import_zip', { token, details }),
      cancel: (token) => desktop.core.invoke('cancel_import', { token }),
      files: (id) => desktop.core.invoke('library_files', { id }),
      remove: (id) => desktop.core.invoke('remove_version', { id }),
      open: (id) => desktop.core.invoke('open_bookmark', { id }),
    }
  : undefined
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
  <App
    dispatch={dispatch}
    deployment={deployment}
    preview={preview}
    library={library}
    onCloseGuard={onCloseGuard}
  />,
)
