import { createRoot } from 'react-dom/client'
import { App } from './App'
import type { Dispatch, LibraryApi } from './types'
import type { PreviewApi } from './preview'
import type { LauncherApi } from './launcher'
import type { DeploymentApi } from './deployment'
import { queued } from './queue'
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
// Commands that open a dialog or cancel something must not wait in this queue. Neither do those
// that only read a kept result.
function invoke<T>(command: string, args: Record<string, unknown>) {
  return queued(() => desktop!.core.invoke<T>(command, args))
}
const dispatch: Dispatch = async (action) => {
  if (!desktop) throw new Error('Open Atrium in the desktop app to access your local profiles.')
  return invoke('workspace', { action })
}
const preview: PreviewApi | undefined = desktop
  ? {
      inspect: (request) => invoke('inspect_profile', { request }),
      compare: (target) => desktop.core.invoke('compare_folder', { target }),
      files: (id, query) => desktop.core.invoke('preview_files', { id, query }),
      related: (id, variantId) => desktop.core.invoke('related_mods', { id, variantId }),
    }
  : undefined
const launcher: LauncherApi | undefined = desktop
  ? (target, action) => invoke('launcher', { target, action })
  : undefined
const deployment: DeploymentApi | undefined = desktop
  ? {
      status: () => invoke('deployment', { request: { type: 'status' } }),
      choose: () => desktop.core.invoke('choose_deployment_folder'),
      preview: (target) => invoke('preview_deployment', { target }),
      apply: (id) => invoke('deployment', { request: { type: 'apply', id } }),
      resolve: (id, path, action) =>
        invoke('deployment', { request: { type: 'resolve', id, path, action } }),
      recover: (id) => invoke('deployment', { request: { type: 'recover', id } }),
      forget: () => invoke('deployment', { request: { type: 'forget' } }),
      progress: (cb) =>
        desktop.event.listen<Parameters<typeof cb>[0]>('deployment-progress', (e) => cb(e.payload)),
      cancel: () => desktop.core.invoke('cancel_deployment'),
    }
  : undefined
const library: LibraryApi | undefined = desktop
  ? {
      choose: () => desktop.core.invoke('choose_zips'),
      drop: (cb) =>
        desktop.event.listen<Parameters<typeof cb>[0]>('zip-drop', (e) => cb(e.payload)),
      progress: (cb) =>
        desktop.event.listen<Parameters<typeof cb>[0]>('import-progress', (e) => cb(e.payload)),
      importZip: (token, details) => invoke('import_zip', { token, details }),
      cancel: (token) => desktop.core.invoke('cancel_import', { token }),
      files: (id) => invoke('library_files', { id }),
      remove: (id) => invoke('remove_version', { id }),
      open: (id) => invoke('open_bookmark', { id }),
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
    launcher={launcher}
    preview={preview}
    library={library}
    onCloseGuard={onCloseGuard}
  />,
)
