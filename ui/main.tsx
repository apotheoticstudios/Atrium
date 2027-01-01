import { createRoot } from 'react-dom/client'
import { App } from './App'
import { Guard } from './features/Guard'
import type { CollectionsApi } from './collections'
import type { Dispatch, LibraryApi } from './types'
import type { PreviewApi } from './preview'
import type { LauncherApi } from './launcher'
import type { LogsApi } from './logs'
import type { LootApi } from './loot'
import type { DeploymentApi } from './deployment'
import type { NexusAction, NexusApi, NexusState } from './nexus'
import type { ProblemsApi } from './problems'
import { ahead, queued } from './queue'
import type { Answers, Desk } from './requests'
import type { Size } from './screen'
import type { SitesApi } from './sites'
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
      files: (id, query, archives) => desktop.core.invoke('preview_files', { id, query, archives }),
      archives: (id, target) => invoke('inspect_archives', { id, target }),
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
      prepare: (token) => desktop.core.invoke('prepare_import', { token }),
      importZip: (token, details, choices, nexus) =>
        invoke('import_zip', { token, details, choices, nexus }),
      installer: (token, target) => invoke('open_installer', { token, target }),
      pages: (token, choices) => desktop.core.invoke('installer_pages', { token, choices }),
      image: (token, image) => desktop.core.invoke('installer_image', { token, image }),
      closeInstaller: (token) => desktop.core.invoke('close_installer', { token }),
      cancel: (token) => desktop.core.invoke('cancel_import', { token }),
      files: (id) => invoke('library_files', { id }),
      remove: (id) => invoke('remove_version', { id }),
      open: (id) => invoke('open_bookmark', { id }),
      reinstall: (id) => invoke('reinstall', { id }),
    }
  : undefined
const loot: LootApi | undefined = desktop
  ? {
      ask: (id, target, change) => invoke('loot', { id, target, change }),
      // It starts while the library is free, but the library does not wait for the internet.
      update: () =>
        queued(async () => {}).then(() => desktop.core.invoke<boolean>('update_masterlist')),
    }
  : undefined
// The log has files of its own, so it never waits for the library.
const logs: LogsApi | undefined = desktop
  ? {
      page: (query) => desktop.core.invoke('logs', { query }),
      files: (query, after) => desktop.core.invoke('read_logs', { query: { ...query, after } }),
      added: (cb) => desktop.event.listen<number>('log', (e) => cb(e.payload)),
    }
  : undefined
/** Each answer has the pages of the library's versions, which takes the library for a moment. */
function online(action: NexusAction): Promise<NexusState> {
  const send = () => desktop!.core.invoke<NexusState>('nexus_downloads', { action })
  switch (action.type) {
    case 'status':
    case 'setSource':
      return queued(send)
    // They only start while the library is free, and do not need it for long.
    case 'identify':
    case 'checkUpdates':
    case 'learnNeeds':
      return queued(async () => {}).then(send)
    // Nothing may wait for an answer from the internet.
    case 'openLink':
    case 'endorse':
    case 'track':
    case 'tracked':
    case 'collection':
      return send()
    default:
      return ahead(send)
  }
}
// Browsing never waits for the library.
const nexus: NexusApi | undefined = desktop
  ? {
      account: () => desktop.core.invoke('nexus_account'),
      signIn: (key) => desktop.core.invoke('nexus_sign_in', { key }),
      signOut: () => desktop.core.invoke('nexus_sign_out'),
      mods: (query) => desktop.core.invoke('nexus_mods', { query }),
      facets: (adult) => desktop.core.invoke('nexus_facets', { adult }),
      details: (id) => desktop.core.invoke('nexus_details', { id }),
      open: (id, file) => desktop.core.invoke('nexus_open', { id, file }),
      act: online,
      loads: (cb) =>
        desktop.event.listen<Parameters<typeof cb>[0]>('nexus-downloads', (e) => cb(e.payload)),
      work: (cb) =>
        desktop.event.listen<Parameters<typeof cb>[0]>('nexus-work', (e) => cb(e.payload)),
      speed: () => desktop.core.invoke('nexus_speed'),
      collected: (cb) => desktop.event.listen<string>('collected', (e) => cb(e.payload)),
    }
  : undefined
const ask = <T,>(request: Record<string, unknown>) =>
  desktop!.core.invoke<T>('request', { request })
/** While these change the library, nothing else may look into it. */
const alone = new Set<keyof Answers>([
  'report',
  'moveLibrary',
  'restoreProfile',
  'setCollected',
  'removeCollection',
  'capture',
  'captureOutput',
  'verify',
  'beginSearch',
  'answerSearch',
  'endSearch',
  'iniSettings',
  'setIni',
  'setModSettings',
  'saveModSettings',
  'keepOutfits',
  'lastOutfits',
  'keepClothing',
  'keepLooks',
  'neededBySave',
  'removeSaves',
  'copySaves',
  'makeBackup',
  'restoreBackup',
  'bringOver',
])
const desk: Desk | undefined = desktop
  ? {
      ask: (type, more) => {
        const send = () => ask<never>({ type, ...more })
        return alone.has(type) ? queued(send) : send()
      },
      progress: (cb) =>
        desktop.event.listen<Parameters<typeof cb>[0]>('request-progress', (e) => cb(e.payload)),
      cancel: () => desktop.core.invoke('cancel_request'),
      runs: (cb) =>
        desktop.event.listen<{ finished: Parameters<typeof cb>[0] }>('run', (e) =>
          cb(e.payload.finished),
        ),
      edited: (cb) =>
        desktop.event.listen<Parameters<typeof cb>[0]>('edited', (e) => cb(e.payload)),
      inbox: (action) => desktop.core.invoke('inbox_action', { action }),
      release: (id) => desktop.core.invoke('release_run', { id }),
      saves: (id, target) => invoke('saves', { id, target }),
      backups: () => desktop.core.invoke('rescue_backups'),
      restore: (name) => desktop.core.invoke('rescue', { name }),
      find: () => desktop.core.invoke('find_library'),
    }
  : undefined
const collections: CollectionsApi | undefined = desktop
  ? {
      search: (search) => desktop.core.invoke('nexus_sets', { search }),
      facets: (adult) => desktop.core.invoke('nexus_set_facets', { adult }),
      details: (slug, revision) => desktop.core.invoke('nexus_set', { slug, revision }),
      open: (page) => desktop.core.invoke('open_collection_page', { page }),
      // An installation must stop at once, whatever the library does.
      run: (action) => ahead(() => desktop.core.invoke('collection_run', { action })),
      runs: (cb) =>
        desktop.event.listen<Parameters<typeof cb>[0]>('collection-runs', (e) => cb(e.payload)),
      finish: (id) => invoke('finish_collection', { id }),
      add: (token) => invoke('add_collection', { token }),
      install: (id, position, token) => invoke('install_collected', { id, position, token }),
      // It starts while the library is free, but the library does not wait for the dialog.
      save: (target, about) =>
        queued(async () => {}).then(() =>
          desktop.core.invoke('export_collection', { target, about }),
        ),
    }
  : undefined
const problems: ProblemsApi | undefined = desktop
  ? {
      // It gives way to whatever comes next, so nothing has to wait for it here.
      list: (target) => ask({ type: 'problems', target }),
      explain: (target, variantId) => queued(() => ask({ type: 'explainMod', target, variantId })),
      silence: (target, key, silent) => ask({ type: 'silence', target, key, silent }),
      needs: () => ask({ type: 'needs' }),
      setNeeds: (modId, needs) => ask({ type: 'setNeeds', modId, needs }),
      clashes: () => ask({ type: 'clashes' }),
      setClash: (one, other, on) => ask({ type: 'setClash', one, other, on }),
      sources: async () => (await online({ type: 'status' })).sources,
      learn: async (profileId) => (await online({ type: 'learnNeeds', profileId })).sources,
      ask: (pages) => desktop.core.invoke('nexus_learn', { pages }),
      stop: () => online({ type: 'stop' }),
      progress: (cb) =>
        // Downloads have an ID.
        nexus!.work(({ id, done, total }) => id === null && cb(done, total)),
      ended: (cb) =>
        desktop.event.listen<{ finished: unknown }>('run', (e) => e.payload.finished && cb()),
    }
  : undefined
const sites: SitesApi | undefined = desktop
  ? (action) => desktop.core.invoke('site', { action })
  : undefined
const zoom = desktop
  ? (value: number) => desktop.core.invoke<void>('plugin:webview|set_webview_zoom', { value })
  : undefined
/** The size of the main one in real pixels, however large Windows shows texts on it. */
const monitor = desktop
  ? async (): Promise<Size | null> => {
      type Monitor = { size: { width: number; height: number } }
      const found = await desktop.core.invoke<Monitor | null>('plugin:window|primary_monitor')
      // Windows gives zeros if it cannot say.
      return found?.size.width ? [found.size.width, found.size.height] : null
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
  <Guard>
    <App
      dispatch={dispatch}
      deployment={deployment}
      launcher={launcher}
      preview={preview}
      library={library}
      logs={logs}
      loot={loot}
      nexus={nexus}
      problems={problems}
      desk={desk}
      collections={collections}
      sites={sites}
      zoom={zoom}
      monitor={monitor}
      onCloseGuard={onCloseGuard}
    />
  </Guard>,
)
