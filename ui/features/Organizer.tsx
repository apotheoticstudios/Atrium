import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import { FolderSync, Search, Split } from 'lucide-react'
import type { Policy, Profile, Row, Variant } from '../types'
import type { Draft, Listed, PreviewApi, Report } from '../preview'
import { ConflictExplorer } from './ConflictExplorer'
import { failure } from './ConflictPanel'
import { ModTable } from './ModTable'
import { ProfilePicker } from './ProfilePicker'
import { RunBox, type RunBoxProps } from './RunBox'
import { withChoice, type Counts, type Relations } from './policy'
import './priority.css'
import './Organizer.css'

const tabs = { plugins: 'Plugins', archives: 'Archives', data: 'Data', downloads: 'Downloads' }
export type Tab = keyof typeof tabs

// The game only loads plugins and archives from the top level of Data.
const lists = {
  plugins: {
    none: 'No enabled mod contains a plugin.',
    note: 'Listed by name. Atrium does not set plugin load order yet.',
  },
  archives: {
    none: 'No enabled mod contains a BSA archive.',
    note: 'Listed by name. Files inside archives are not part of conflict checks yet.',
  },
}

// Dragging the handle sets a width on the element. Keep it for the next time this page opens.
let width = ''
function keepWidth(pane: HTMLElement | null) {
  if (!pane) return
  pane.style.width = width
  return () => {
    width = pane.style.width
  }
}

type Props = {
  profile: Profile
  profiles: Profile[]
  draft: Draft | null
  variants: Variant[]
  api: PreviewApi
  launcher?: RunBoxProps
  deployment?: { status: string; open: () => void }
  downloads: ReactNode
  tab: Tab
  setTab: (tab: Tab) => void
  choose: (profileId: string) => void
  reload: () => void
  goToConflicts: () => void
  changeRows: (rows: Row[], notice: string) => void
  changePolicy: (policy: Policy, notice: string) => void
}

export function Organizer({
  profile,
  profiles,
  draft,
  variants,
  api,
  launcher,
  deployment,
  downloads,
  tab,
  setTab,
  choose,
  reload,
  goToConflicts,
  changeRows,
  changePolicy,
}: Props) {
  const { rows, policy } = draft ?? profile
  const [checked, setChecked] = useState<{ id: string; report: Report }>()
  const [error, setError] = useState('')
  const [loading, setLoading] = useState(true)
  const [retry, setRetry] = useState(0)
  const [selected, setSelected] = useState<string>()
  const views = useRef<HTMLDivElement>(null)
  const running = useRef<Promise<void>>(Promise.resolve())
  useEffect(() => {
    let current = true
    setError('')
    setLoading(true)
    // Wait for the running request, then skip this draft if a newer one replaced it.
    running.current = running.current.then(async () => {
      if (!current) return
      try {
        const target = { id: profile.id, revision: profile.revision }
        const report = await api.inspect({ target, draft })
        if (current) {
          setChecked({ id: profile.id, report })
          setError('')
        }
      } catch (e) {
        if (current) {
          setError(failure(e))
          setChecked(undefined)
        }
      }
      if (current) setLoading(false)
    })
    return () => {
      current = false
    }
  }, [api, profile, draft, retry])

  // Another profile's result says nothing about this one.
  const report = checked?.id === profile.id ? checked.report : undefined
  const analysis = report?.analysis
  const cycle = report?.cycle ?? []
  const names = useMemo(() => new Map(variants.map((v) => [v.id, v])), [variants])
  const row = rows.find((r) => names.get(r.variantId)?.modId === selected)
  const counts = useMemo<Counts>(() => new Map(Object.entries(analysis?.counts ?? {})), [analysis])
  // These stay until the next ones arrive, but never for another mod or profile.
  const mod = analysis && row && profile.id + ' ' + row.variantId
  const [relations, setRelations] = useState<{ mod: string; related: Relations }>()
  useEffect(() => {
    if (!mod) return
    let current = true
    api.related(analysis.id, row.variantId).then(
      (found) => {
        if (current) setRelations({ mod, related: new Map(Object.entries(found)) })
      },
      (e) => {
        if (current) setError(failure(e))
      },
    )
    return () => {
      current = false
    }
  }, [api, analysis, mod])
  const related = mod && relations?.mod === mod ? relations.related : undefined
  const kinds = [...(related?.values() ?? [])]
  const total = (kind: string) => kinds.filter((k) => k === kind || k === 'both').length
  return (
    <div className={loading ? 'organizer updating' : 'organizer'}>
      <h1>Mod Organizer</h1>
      <section className="mo-pane mo-mods" aria-label="Mods" ref={keepWidth}>
        <div className="mo-bar">
          <span className="label">Profile</span>
          <ProfilePicker
            profiles={profiles}
            selectedId={profile.id}
            onSelect={choose}
            disabled={false}
          />
          {policy.rules.length > 0 && (
            <button onClick={goToConflicts}>
              <Split /> Priority rules ({policy.rules.length})
            </button>
          )}
          <span className="mo-active">
            Active <b>{rows.filter((r) => r.enabled).length}</b> of {rows.length}
          </span>
        </div>
        <p className="mo-note" role="status">
          {!row || !analysis
            ? 'Select a mod to see what it overwrites and what overwrites it.'
            : names.get(row.variantId)!.name +
              (!row.enabled
                ? ' is disabled, so its files are not used.'
                : related
                  ? ` · overwrites ${total('overwritten')}, overwritten by ${total('overwrites')}`
                  : '')}
        </p>
        <ModTable
          key={profile.id}
          library={false}
          variants={variants}
          rows={rows}
          hasProfile
          change={changeRows}
          openLibrary={() => {
            setTab('downloads')
            requestAnimationFrame(() => {
              const opened = views.current?.querySelector<HTMLElement>('[aria-pressed=true]')
              opened?.focus()
              // Stacked panes put the library below the visible area.
              opened?.scrollIntoView?.({ block: 'start' })
            })
          }}
          conflicts={{
            counts,
            related,
            selected,
            select: (id) => setSelected(id === selected ? undefined : id),
          }}
        />
      </section>
      <section className="mo-pane mo-files" aria-label="Files and downloads">
        {launcher && <RunBox {...launcher} target={profile} dirty={!!draft} />}
        {deployment && (
          <div className="mo-bar mo-deploy">
            <span className="label">Deployment</span>
            <b>{deployment.status}</b>
            <button className="right" onClick={deployment.open}>
              <FolderSync /> Deploy…
            </button>
          </div>
        )}
        <div className="mo-tabs" role="group" aria-label="View" ref={views}>
          {(Object.keys(tabs) as Tab[]).map((k) => (
            <button key={k} aria-pressed={k === tab} onClick={() => setTab(k)}>
              {tabs[k]}
            </button>
          ))}
        </div>
        {/* Reading an old list can fail while a new one is on its way. */}
        {error && !loading && (
          <div className="priority-warning" role="alert">
            {error}
            <button onClick={() => setRetry(retry + 1)}>Retry</button>
            <button onClick={reload}>Reload</button>
          </div>
        )}
        {cycle.length > 0 && (
          <div className="priority-warning" role="alert">
            <strong>Rule loop</strong>
            <span>{cycle.map((id) => names.get(id)?.name).join(' → ')}</span>
            Remove one of these rules to see conflicts and save.
            <button onClick={goToConflicts}>Edit rules</button>
          </div>
        )}
        <div className="mo-view" aria-busy={loading && tab !== 'downloads'}>
          {tab === 'downloads' ? (
            downloads
          ) : !analysis ? (
            loading && <p role="status">Resolving file priority…</p>
          ) : tab === 'data' ? (
            <ConflictExplorer
              summary={analysis}
              api={api}
              onError={(e) => setError(failure(e))}
              manualOrder={policy.rules.length ? rows : undefined}
              variants={variants}
              comparing={false}
              onOverride={(key, id) => {
                // An outdated list could name a version that is no longer enabled.
                if (loading) return
                changePolicy(
                  withChoice(policy, key, id),
                  id === null ? 'Using file priority again' : 'File choice updated',
                )
              }}
            />
          ) : (
            <FileTable
              key={tab}
              label={tabs[tab]}
              files={analysis[tab]}
              names={names}
              {...lists[tab]}
            />
          )}
        </div>
      </section>
    </div>
  )
}

function FileTable({
  label,
  files,
  names,
  none,
  note,
}: {
  label: string
  files: Listed[]
  names: Map<string, Variant>
  none: string
  note: string
}) {
  const [query, setQuery] = useState('')
  const listed = files.map((f) => ({ ...f, mod: names.get(f.winnerId)?.name ?? '' }))
  const shown = listed.filter((f) =>
    [f.path, f.mod].some((s) => s.toLowerCase().includes(query.trim().toLowerCase())),
  )
  if (!files.length) return <div className="empty">{none}</div>
  return (
    <div className="mo-list">
      <p className="mo-note">{note}</p>
      {/* Nothing inside takes focus, so the list itself must to scroll by keyboard. */}
      <div className="table-frame" role="region" aria-label={label} tabIndex={0}>
        <table>
          <thead>
            <tr>
              <th>Name</th>
              <th>From mod</th>
            </tr>
          </thead>
          <tbody>
            {shown.map((f) => (
              <tr key={f.key}>
                <td title={f.path}>{f.path}</td>
                <td title={f.mod}>{f.mod}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="toolbar">
        <label className="search">
          <Search />
          <input
            type="search"
            value={query}
            placeholder="Filter…"
            aria-label="Filter by file or mod"
            onChange={(e) => setQuery(e.currentTarget.value)}
          />
        </label>
        <span className="faint count" role="status">
          {shown.length} of {files.length}
        </span>
      </div>
    </div>
  )
}
