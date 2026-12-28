import { createRoot } from 'react-dom/client'
import { App } from './App'
import type { Dispatch, LibraryApi } from './types'
import type { PreviewApi } from './preview'
import type { LauncherApi } from './launcher'
import type { LogsApi } from './logs'
import type { DeploymentApi } from './deployment'
import type { NexusApi } from './nexus'
import { queued } from './queue'
import './design.css'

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
      files: (id, query) => desktop.core.invoke('preview_files', { id, query }),
      plugins: (id, target, order) => invoke('plugins', { id, target, order }),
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
      importZip: (token, details, choices, nexus) =>
        invoke('import_zip', { token, details, choices, nexus }),
      installer: (token, target) => invoke('open_installer', { token, target }),
      pages: (token, choices) => desktop.core.invoke('installer_pages', { token, choices }),
      image: (token, image) => desktop.core.invoke('installer_image', { token, image }),
      cancel: (token) => desktop.core.invoke('cancel_import', { token }),
      files: (id) => invoke('library_files', { id }),
      remove: (id) => invoke('remove_version', { id }),
      open: (id) => invoke('open_bookmark', { id }),
    }
  : undefined
// The log has files of its own, so it never waits for the library.
const logs: LogsApi | undefined = desktop
  ? {
      page: (query) => desktop.core.invoke('logs', { query }),
      added: (cb) => desktop.event.listen<number>('log', (e) => cb(e.payload)),
    }
  : undefined
// Nexus Mods never waits for the library either.
const nexus: NexusApi | undefined = desktop
  ? {
      account: () => desktop.core.invoke('nexus_account'),
      signIn: (key) => desktop.core.invoke('nexus_sign_in', { key }),
      signOut: () => desktop.core.invoke('nexus_sign_out'),
      mods: (query) => desktop.core.invoke('nexus_mods', { query }),
      facets: (adult) => desktop.core.invoke('nexus_facets', { adult }),
      details: (id) => desktop.core.invoke('nexus_details', { id }),
      open: (id, file) => desktop.core.invoke('nexus_open', { id, file }),
      get: (id, file) => desktop.core.invoke('nexus_get', { id, file }),
      cancel: () => desktop.core.invoke('nexus_cancel'),
      progress: (cb) =>
        desktop.event.listen<Parameters<typeof cb>[0]>('nexus-progress', (e) => cb(e.payload)),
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
    logs={logs}
    nexus={nexus}
    onCloseGuard={onCloseGuard}
  />,
)
