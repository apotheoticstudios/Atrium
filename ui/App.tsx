import { useCallback, useEffect, useRef, useState } from 'react'
import {
  Boxes,
  Check,
  ChevronRight,
  Copy,
  Database,
  FlaskConical,
  Layers3,
  Library,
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
import type { Action, Dispatch, Profile, Row, Workspace } from './types'

const pages = { mods: 'Mod list', library: 'Library', profiles: 'Profiles', settings: 'Settings' }
type Page = keyof typeof pages
const icons = { mods: ListOrdered, library: Library, profiles: Layers3, settings: Settings2 }
const target = ({ id, revision }: Profile) => ({ id, revision })
const enabled = (rows: Row[]) => rows.filter((row) => row.enabled).length

export function App({
  dispatch,
  onCloseGuard,
}: {
  dispatch: Dispatch
  onCloseGuard?: (guard: (close: () => void) => boolean) => () => void
}) {
  const [data, setData] = useState<Workspace>()
  const [draft, setDraft] = useState<Row[] | null>(null)
  const [page, setPage] = useState<Page>('mods')
  const [prompt, setPrompt] = useState<Prompt>()
  const [error, setError] = useState<string>()
  const [message, setMessage] = useState('')
  const [busy, setBusy] = useState(false)
  const pending = useRef(false)
  const content = useRef<HTMLElement>(null)
  const profile = data?.profiles.find((p) => p.id === data.selectedId)
  const rows = draft ?? profile?.rows ?? []
  const dirty = !!profile && !sameRows(rows, profile.rows)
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
    [dispatch],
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
        if (pending.current) return true
        if (!dirty) return false
        setPrompt({ kind: 'discard', proceed: close })
        return true
      }),
    [dirty, onCloseGuard],
  )
  function protect(proceed: () => void) {
    if (dirty) setPrompt({ kind: 'discard', proceed })
    else proceed()
  }
  const choose = (id: string) => protect(() => void perform({ type: 'select', id }, '', 'mods'))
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
        void perform({ type: 'create', name }, 'Profile created', 'mods')
        break
      case 'clone':
        void perform(
          { type: 'create', name, source: target(prompt.profile) },
          'Profile cloned',
          'mods',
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
        title="Delete profile"
        onClick={() => open({ kind: 'delete', profile: p })}
      >
        <Trash2 />
      </button>
    </div>
  )
  return (
    <div className={'app' + (data.compact ? ' compact' : '')} aria-busy={busy}>
      <aside inert={busy}>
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
            const Icon = icons[k]
            return (
              <button
                key={k}
                aria-current={k === page ? 'page' : undefined}
                onClick={() => setPage(k)}
              >
                <Icon />
                {pages[k]}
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
          <span className="sample">
            <FlaskConical /> Sample data
          </span>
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
                  <span>Not deployed</span>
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
                  {count} sample mods · {data.variants.length} versions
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
          {(page === 'library' || (page === 'mods' && profile)) && (
            <ModTable
              key={JSON.stringify([page, profile?.id])}
              variants={data.variants}
              library={page === 'library'}
              rows={rows}
              hasProfile={!!profile}
              change={(next, notice) => {
                setDraft(next)
                setMessage(notice)
              }}
              openLibrary={() => setPage('library')}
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
                <h2>Sample workspace</h2>
                <p>
                  This build uses sample mods for Skyrim Special Edition. Profiles and preferences
                  are stored in a local SQLite database. No game files are read or changed.
                </p>
                <p>Atrium 0.1.0 · Apotheotic Studios</p>
              </section>
            </>
          )}
        </main>
        <footer>
          <span role="status" className="status">
            {message ||
              (dirty
                ? 'Unsaved changes'
                : page === 'mods' && rows.length > 1
                  ? 'Lower rows have higher file priority.'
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
                  void perform({ type: 'save', target: target(profile), rows }, 'Changes saved')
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
