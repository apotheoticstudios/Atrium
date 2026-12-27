import { useCallback, useEffect, useRef, useState } from 'react'
import {
  Boxes,
  FolderSync,
  Split,
  Check,
  ChevronRight,
  Columns2,
  Copy,
  Database,
  HardDrive,
  Layers3,
  Library,
  Rocket,
  ListOrdered,
  Pencil,
  Plus,
  Settings2,
  Trash2,
} from 'lucide-react'
import { ProfilePicker } from './features/ProfilePicker'
import { ProfileDialog, type Prompt } from './features/ProfileDialog'
import { ModTable } from './features/ModTable'
import { sameRows } from './features/order'
import { Launcher } from './features/Launcher'
import type { LauncherApi } from './launcher'
import { Deployment } from './features/Deployment'
import type { DeploymentApi, DeploymentState } from './deployment'
import { ConflictPanel } from './features/ConflictPanel'
import { Organizer, type Tab } from './features/Organizer'
import { policyForRows, samePolicy } from './features/policy'
import type { Draft, PreviewApi } from './preview'
import { LibraryPanel } from './features/Library'
import type {
  Action,
  Dispatch,
  Policy,
  Profile,
  Row,
  Workspace,
  LibraryApi,
  Offer,
  Variant,
} from './types'

const pages = {
  mods: 'Mod list',
  organizer: 'Mod Organizer',
  library: 'Library',
  conflicts: 'Conflicts',
  deployment: 'Deployment',
  launcher: 'Launcher',
  profiles: 'Profiles',
  settings: 'Settings',
}
type Page = keyof typeof pages
const icons = {
  mods: ListOrdered,
  organizer: Columns2,
  library: Library,
  conflicts: Split,
  deployment: FolderSync,
  launcher: Rocket,
  profiles: Layers3,
  settings: Settings2,
}
const target = ({ id, revision }: Profile) => ({ id, revision })
const enabled = (rows: Row[]) => rows.filter((row) => row.enabled).length

export function App({
  dispatch,
  library,
  preview,
  deployment,
  launcher,
  onCloseGuard,
}: {
  dispatch: Dispatch
  library?: LibraryApi
  preview?: PreviewApi
  deployment?: DeploymentApi
  launcher?: LauncherApi
  onCloseGuard?: (guard: (close: () => void) => boolean) => () => void
}) {
  const [data, setData] = useState<Workspace>()
  const [draft, setDraft] = useState<Draft | null>(null)
  const [page, setPage] = useState<Page>('mods')
  const [tab, setTab] = useState<Tab>('plugins')
  const [prompt, setPrompt] = useState<Prompt>()
  const [error, setError] = useState<string>()
  const [message, setMessage] = useState('')
  const [busy, setBusy] = useState(false)
  const [installed, setInstalled] = useState<DeploymentState>()
  const [deploying, setDeploying] = useState(false)
  const pending = useRef(false)
  const deploymentBusy = useCallback((value: boolean) => {
    pending.current = value
    setDeploying(value)
  }, [])
  const launchAction = useCallback<LauncherApi>(
    async (target, action) => {
      try {
        const next = await launcher!(target, action)
        if (next && action.type === 'bindDemo' && deployment)
          setInstalled(await deployment.status())
        return next
      } catch (err) {
        // Let the user reload the whole workspace through the existing draft guard.
        const failure = err as { code?: string; message?: string }
        if (failure?.code === 'STALE_PROFILE') setError(failure.message ?? 'Reload your profile.')
        throw err
      }
    },
    [launcher, deployment],
  )
  const importing = useRef(false)
  const [queue, setQueue] = useState<Offer[]>([])
  const importOpen = useRef(false)
  useEffect(() => {
    importOpen.current = queue.length > 0
  }, [queue])
  useEffect(() => {
    if (!library) return
    const sub = library.drop((result) => {
      const busy = pending.current || importing.current || document.querySelector('dialog[open]')
      // An open import takes more ZIPs. Anything else has to finish first.
      if (busy && !importOpen.current) return
      if ('Err' in result) {
        setError(result.Err.message)
        return
      }
      if (!result.Ok.length) return
      setError(undefined)
      setTab('downloads')
      setPage((now) => (now === 'organizer' ? now : 'library'))
      setQueue((queue) => [...queue, ...result.Ok])
    })
    return () => {
      void sub.then((stop) => stop())
    }
  }, [library])
  const content = useRef<HTMLElement>(null)
  const profile = data?.profiles.find((p) => p.id === data.selectedId)
  const rows = draft?.rows ?? profile?.rows ?? []
  const policy = draft?.policy ?? profile?.policy ?? { rules: [], overrides: {} }
  const dirty = !!profile && (!sameRows(rows, profile.rows) || !samePolicy(policy, profile.policy))
  function changeRows(next: Row[], notice: string) {
    const filtered = policyForRows(policy, next, data!.variants)
    setDraft({ rows: next, policy: filtered })
    setError(undefined)
    setMessage(
      samePolicy(filtered, policy) ? notice : notice + ' · Removed affected rules or file choices',
    )
  }
  function changePolicy(next: Policy, notice: string) {
    setError(undefined)
    setDraft({ rows, policy: next })
    setMessage(notice)
  }
  const perform = useCallback(
    async (action: Action, notice = '', go?: Page) => {
      if (pending.current) return
      pending.current = true
      setBusy(true)
      setError(undefined)
      try {
        const result = await dispatch(action)
        setData(result)
        setDraft(null)
        setMessage(notice)
        setPrompt(undefined)
        if (go) setPage(go)
        if (deployment) {
          const snapshot = await deployment.status()
          setInstalled(snapshot)
          if (action.type === 'load' && snapshot.recovery) setPage('deployment')
        }
      } catch (err) {
        setError(
          (err as { message?: string })?.message ??
            'Could not connect to Atrium. Open the desktop app and try again.',
        )
      } finally {
        setBusy(false)
        pending.current = false
      }
    },
    [dispatch, deployment],
  )
  useEffect(() => {
    void perform({ type: 'load' })
  }, [perform])
  useEffect(() => {
    content.current?.scrollTo?.(0, 0)
  }, [page, data?.selectedId])
  useEffect(() => {
    if (!message) return
    const timer = setTimeout(() => setMessage(''), 2800)
    return () => clearTimeout(timer)
  }, [message])
  useEffect(
    () =>
      onCloseGuard?.((close) => {
        if (pending.current || importing.current) return true
        if (!dirty) return false
        setPrompt({ kind: 'discard', proceed: close })
        return true
      }),
    [dirty, onCloseGuard],
  )
  // Windows reloads the page on F5 and from the right-click menu, which would lose all of this.
  useEffect(() => {
    const ask = (event: BeforeUnloadEvent) => {
      if (dirty || pending.current || importing.current) event.preventDefault()
    }
    window.addEventListener('beforeunload', ask)
    return () => window.removeEventListener('beforeunload', ask)
  }, [dirty])
  function protect(proceed: () => void) {
    if (dirty) setPrompt({ kind: 'discard', proceed })
    else proceed()
  }
  // Changing profile keeps the Mod Organizer open.
  const home = page === 'organizer' ? page : 'mods'
  const choose = (id: string) => protect(() => void perform({ type: 'select', id }, '', home))
  const open = (dialog: Prompt) =>
    protect(() => {
      setError(undefined)
      setPrompt(dialog)
    })
  function submit(name: string) {
    if (!prompt) return
    switch (prompt.kind) {
      case 'discard':
        setPrompt(undefined)
        setDraft(null)
        setError(undefined)
        setMessage('')
        prompt.proceed()
        break
      case 'create':
        void perform({ type: 'create', name }, 'Profile created', home)
        break
      case 'clone':
        void perform(
          { type: 'create', name, source: target(prompt.profile) },
          'Profile cloned',
          home,
        )
        break
      case 'rename':
        void perform({ type: 'rename', name, target: target(prompt.profile) }, 'Profile renamed')
        break
      case 'delete':
        void perform({ type: 'delete', target: target(prompt.profile) }, 'Profile deleted')
        break
    }
  }
  const reload = () => protect(() => void perform({ type: 'load' }))
  if (!data)
    return (
      <div className="empty">
        {error ? (
          <>
            <p role="alert">{error}</p>
            <button onClick={reload}>Retry</button>
          </>
        ) : (
          'Opening Atrium…'
        )}
      </div>
    )
  function modList(catalogue: boolean, inspect?: (item: Variant) => void) {
    return (
      <ModTable
        key={JSON.stringify([page, profile?.id])}
        variants={data!.variants}
        library={catalogue}
        inspect={inspect}
        rows={rows}
        hasProfile={!!profile}
        change={changeRows}
        openLibrary={() => setPage('library')}
      />
    )
  }
  const libraryView = library ? (
    <LibraryPanel
      api={library}
      dispatch={dispatch}
      data={data}
      dirty={dirty}
      update={(next) => {
        if (!dirty) {
          setDraft(null)
          setData(next)
          return
        }
        // Keep the revision the user edited. A second instance may have
        // removed a version referenced only by this unsaved draft.
        const available = new Set(next.variants.map((v) => v.id))
        if (rows.some((r) => !available.has(r.variantId))) {
          setError(
            'A version in your draft was removed elsewhere. Reload to see the latest library.',
          )
          return
        }
        setData({ ...data, variants: next.variants, bookmarks: next.bookmarks })
      }}
      queue={queue}
      setQueue={setQueue}
      lock={(value) => {
        importing.current = value
      }}
    >
      {(inspect) => modList(true, inspect)}
    </LibraryPanel>
  ) : (
    modList(true)
  )
  function deployedStatus(p: Profile) {
    if (installed?.missing) return 'Test folder missing'
    if (installed?.recovery) return 'Recovery required'
    if (installed?.deployed?.id !== p.id) return 'Not deployed'
    return installed.deployed.revision === p.revision && !dirty
      ? 'Deployed'
      : 'Earlier version deployed'
  }
  const count = new Set(data.variants.map((v) => v.modId)).size
  const create = (
    <button className="primary" onClick={() => open({ kind: 'create' })}>
      <Plus /> New profile
    </button>
  )
  const actions = (p: Profile) => (
    <div className="actions">
      <button
        className="icon"
        aria-label={'Rename ' + p.name}
        title="Rename profile"
        onClick={() => open({ kind: 'rename', profile: p })}
      >
        <Pencil />
      </button>
      <button
        className="icon"
        aria-label={'Clone ' + p.name}
        title="Clone profile"
        onClick={() => open({ kind: 'clone', profile: p })}
      >
        <Copy />
      </button>
      <button
        className="icon remove"
        aria-label={'Delete ' + p.name}
        disabled={installed?.deployed?.id === p.id || !!installed?.recovery}
        title={
          installed?.recovery
            ? 'Finish recovery first'
            : installed?.deployed?.id === p.id
              ? 'Purge or switch deployments first'
              : 'Delete profile'
        }
        onClick={() => open({ kind: 'delete', profile: p })}
      >
        <Trash2 />
      </button>
    </div>
  )
  return (
    <div className={'app' + (data.compact ? ' compact' : '')} aria-busy={busy || deploying}>
      <aside inert={busy || deploying}>
        <div className="brand">
          <img src="/atrium.svg" alt="" />
          ATRIUM
        </div>
        <div className="profile-chooser">
          <span className="label">Profile</span>
          <button
            className="icon"
            aria-label="New profile"
            title="New profile"
            onClick={() => open({ kind: 'create' })}
          >
            <Plus />
          </button>
          <ProfilePicker
            profiles={data.profiles}
            selectedId={data.selectedId}
            onSelect={choose}
            disabled={busy}
          />
        </div>
        <nav aria-label="Workspace">
          {(Object.keys(pages) as Page[]).map((k) => {
            if ((k === 'conflicts' || k === 'organizer') && !preview) return null
            if (k === 'deployment' && !deployment) return null
            if (k === 'launcher' && !launcher) return null
            const Icon = icons[k]
            return (
              <button
                key={k}
                aria-current={k === page ? 'page' : undefined}
                onClick={() => setPage(k)}
              >
                <Icon />
                {pages[k]}
                {k === 'deployment' && installed?.recovery && (
                  <span aria-label="Needs recovery">!</span>
                )}
                {k === 'mods' && <span>{rows.length}</span>}
              </button>
            )
          })}
        </nav>
        <div className="local">
          <Database /> Local workspace
        </div>
      </aside>
      <div className="workspace" inert={busy}>
        <header>
          <Boxes /> <strong>Skyrim Special Edition</strong>
          <ChevronRight />
          {pages[page]}
          {installed?.deployed || installed?.recovery ? (
            <button
              className="sample deployment-link"
              disabled={deploying}
              onClick={() => setPage('deployment')}
            >
              <FolderSync />
              <span>
                {installed.missing
                  ? 'Test folder missing'
                  : installed.recovery
                    ? 'Recovery required'
                    : 'Deployed · ' + installed.deployed?.name}
              </span>
            </button>
          ) : (
            <span className="sample">
              <HardDrive /> Local library
            </span>
          )}
        </header>
        {error && !prompt && (
          <div className="alert" role="alert">
            {error}
            <button onClick={reload}>Reload</button>
          </div>
        )}
        <main ref={content}>
          {page === 'mods' &&
            (profile ? (
              <section className="hero">
                <div className="label">
                  <span className="dash" />
                  Selected profile
                </div>
                <div className="hero-heading">
                  <h1 title={profile.name}>{profile.name}</h1>
                  <button
                    className="icon"
                    aria-label={'Rename ' + profile.name}
                    title="Rename profile"
                    onClick={() => open({ kind: 'rename', profile })}
                  >
                    <Pencil />
                  </button>
                </div>
                <div className="meta">
                  <span>
                    <i />
                    {enabled(rows)} enabled
                  </span>
                  <span>{rows.length - enabled(rows)} disabled</span>
                  <span>{deployedStatus(profile)}</span>
                </div>
              </section>
            ) : (
              <section className="empty">
                <h1>Create a profile</h1>
                <p>Group mods and choose their versions for a playthrough.</p>
                {create}
              </section>
            ))}
          {page === 'library' && (
            <div className="intro">
              <div>
                <h1>Library</h1>
                <p>
                  {count} {count === 1 ? 'mod' : 'mods'} · {data.variants.length}{' '}
                  {data.variants.length === 1 ? 'version' : 'versions'}
                  {profile ? ' · Adding to ' + profile.name : ' · Create a profile to add mods'}
                </p>
              </div>
              {profile ? (
                <button onClick={() => setPage('mods')}>
                  <ListOrdered /> View mod list
                </button>
              ) : (
                create
              )}
            </div>
          )}
          {page === 'mods' && profile && (
            <>
              {preview && rows.length > 0 && (
                <div className="conflict-shortcut">
                  <span>
                    Manual priority · Later mods win unless a rule or file choice overrides them.
                  </span>
                  <button onClick={() => setPage('conflicts')}>
                    <Split />
                    Review conflicts
                  </button>
                </div>
              )}
              {modList(false)}
            </>
          )}
          {page === 'conflicts' &&
            preview &&
            (profile ? (
              <ConflictPanel
                key={profile.id}
                profile={profile}
                draft={dirty ? draft : null}
                variants={data.variants}
                api={preview}
                goToMods={() => setPage('mods')}
                goToLibrary={() => setPage('library')}
                changeRows={changeRows}
                changePolicy={changePolicy}
              />
            ) : (
              <section className="empty">
                <h1>Create a profile to review conflicts</h1>
                {create}
              </section>
            ))}
          {page === 'library' && libraryView}
          {page === 'organizer' &&
            preview &&
            (profile ? (
              <Organizer
                profile={profile}
                profiles={data.profiles}
                draft={dirty ? draft : null}
                variants={data.variants}
                api={preview}
                launcher={
                  launcher && {
                    api: launchAction,
                    onBusy: deploymentBusy,
                    setUp: () => setPage('launcher'),
                  }
                }
                deployment={
                  deployment && {
                    status: deployedStatus(profile),
                    open: () => setPage('deployment'),
                  }
                }
                downloads={libraryView}
                tab={tab}
                setTab={setTab}
                choose={choose}
                reload={reload}
                goToConflicts={() => setPage('conflicts')}
                changeRows={changeRows}
                changePolicy={changePolicy}
              />
            ) : (
              <>
                <section className="empty">
                  <h1>Create a profile</h1>
                  {create}
                </section>
                {libraryView}
              </>
            ))}
          {page === 'launcher' && launcher && (
            <Launcher
              api={launchAction}
              selected={profile ? { ...target(profile), name: profile.name } : null}
              dirty={dirty}
              onBusy={deploymentBusy}
              goToDeployment={() => setPage('deployment')}
            />
          )}
          {page === 'deployment' && deployment && installed && (
            <Deployment
              api={deployment}
              state={installed}
              selected={
                profile ? { id: profile.id, revision: profile.revision, name: profile.name } : null
              }
              dirty={dirty}
              onState={setInstalled}
              onBusy={deploymentBusy}
              reload={reload}
            />
          )}
          {page === 'profiles' && (
            <>
              <div className="intro">
                <div>
                  <h1>Profiles</h1>
                  <p>Each profile keeps its own mod order and versions.</p>
                </div>
                {create}
              </div>
              {!data.profiles.length && <div className="empty">No profiles yet.</div>}
              <div className="profiles">
                {data.profiles.map((p) => (
                  <section className="card" key={p.id}>
                    <div className="landscape">
                      {p.id === data.selectedId && (
                        <span>
                          <Check /> Selected
                        </span>
                      )}
                    </div>
                    <div className="card-copy">
                      <h2>{p.name}</h2>
                      {installed?.deployed?.id === p.id && (
                        <p className="deployment-revision">
                          Deployed · revision {installed.deployed.revision}
                        </p>
                      )}
                      <p>
                        {p.rows.length} mods · {enabled(p.rows)} enabled
                      </p>
                      <div className="card-bottom">
                        <button
                          onClick={() =>
                            p.id === data.selectedId ? setPage('mods') : choose(p.id)
                          }
                        >
                          {p.id === data.selectedId ? 'Mod list' : 'Select'}
                        </button>
                        {actions(p)}
                      </div>
                    </div>
                  </section>
                ))}
              </div>
            </>
          )}
          {page === 'settings' && (
            <>
              <div className="intro">
                <h1>Settings</h1>
              </div>
              <section className="setting">
                <label>
                  <span>
                    Compact rows<small>Show more mods at once by hiding author names.</small>
                  </span>
                  <input
                    type="checkbox"
                    checked={data.compact}
                    disabled={dirty}
                    onChange={() =>
                      void perform({ type: 'compact', value: !data.compact }, 'Preference saved')
                    }
                  />
                </label>
                {dirty && <p>Save or discard your mod changes before changing preferences.</p>}
              </section>
              <section className="setting">
                <h2>Local storage</h2>
                <p>
                  Atrium stores your ZIPs, extracted files, bookmarks and profiles on this device.
                  Profiles share the same files. Importing a ZIP does not change Skyrim or run
                  installers.
                </p>
                <p>Atrium 0.5.0 · Apotheotic Studios</p>
              </section>
            </>
          )}
        </main>
        <footer inert={deploying}>
          <span role="status" className="status">
            {message ||
              (dirty
                ? 'Unsaved changes'
                : page === 'mods' && rows.length > 1
                  ? 'Review conflicts to see effective file priority.'
                  : '')}
          </span>
          {dirty && profile ? (
            <div className="actions">
              <button
                onClick={() => {
                  setDraft(null)
                  setError(undefined)
                  setMessage('Changes discarded')
                }}
              >
                Discard
              </button>
              <button
                className="primary"
                onClick={() =>
                  void perform(
                    { type: 'save', target: target(profile), rows, policy },
                    'Changes saved',
                  )
                }
              >
                <Check /> Save changes
              </button>
            </div>
          ) : (
            <span className="saved">
              <Check /> Saved locally
            </span>
          )}
        </footer>
      </div>
      {prompt && (
        <ProfileDialog
          prompt={prompt}
          busy={busy}
          error={error}
          cancel={() => {
            setPrompt(undefined)
            setError(undefined)
          }}
          submit={submit}
        />
      )}
    </div>
  )
}
