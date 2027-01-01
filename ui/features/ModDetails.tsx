import { useEffect, useMemo, useState, type KeyboardEvent, type ReactNode } from 'react'
import { Icon } from '../icons'
import type { ProblemsApi } from '../problems'
import type { LibraryApi, LibraryFile, Target, Variant } from '../types'
import { judge } from './pairs'
import { Dialog } from './Dialog'
import { failure } from './failure'
import { bytes, nexusPage, space } from './format'
import { ModNeeds } from './ModNeeds'
import { State, type Shown } from './Mods'
import type { Nexus } from './nexus'
import { note } from './Plugins'
import { hint } from './Hint'
import { count, list } from './words'

const inData = (path: string) => path.replace(/^data\//i, '')
/** What Mod settings can call the settings in these files: a menu by its folder or its script, others
 * by their file. One in each line. */
export const settingsIn = (files: string[]) => {
  const names = (place: RegExp) => files.flatMap((file) => place.exec(file)?.[1] ?? [])
  const plugins = names(/^skse\/plugins\/([^/]+)\.dll$/i).map((name) => name.toLowerCase())
  return [
    ...names(/^mcm\/config\/([^/]+)\/config\.json$/i),
    ...names(/^scripts\/([^/]*(?:mcm|skyuiconfig)[^/]*)\.pex$/i).map((name) => name.toLowerCase()),
    // Without the plugin itself, they are mostly lists for another one.
    ...names(/^skse\/plugins\/([^/]+\.(?:ini|toml|json))$/i).filter((name) =>
      plugins.includes(name.replace(/\.\w+$/, '').toLowerCase()),
    ),
  ].join('\n')
}

export function ModDetails({
  mod,
  on,
  toggle,
  api,
  problems,
  nexus,
  save,
  close,
  data,
  profile,
  conflicts,
  plugins,
  go,
  notes,
  editMods,
  openSettings,
}: Shown & {
  mod: Variant
  on: boolean
  toggle: () => void
  api?: LibraryApi
  problems?: ProblemsApi
  nexus: Nexus
  /** Saves what is open and says which profile that is. */
  save: () => Promise<Target>
  close: () => void
}) {
  const [tab, setTab] = useState<'about' | 'plugins' | 'files' | 'conflicts' | 'needs'>('about')
  const [files, setFiles] = useState<LibraryFile[]>()
  const [error, setError] = useState('')
  useEffect(() => {
    let wanted = true
    api?.files(mod.id).then(
      (files) => wanted && setFiles(files),
      (err) => wanted && setError(failure(err).message),
    )
    return () => {
      wanted = false
    }
  }, [api, mod.id])
  /** Why it does not do all that it could, one reason per line. */
  const [story, setStory] = useState('Checking')
  const [needed, setNeeded] = useState(0)
  const { rows, policy } = profile
  useEffect(() => {
    if (!problems) return
    let wanted = true
    const tell = (text: string) => wanted && setStory(text)
    save()
      .then((target) => problems.explain(target, mod.id))
      .then(
        ({ reasons }) => tell(reasons.join('\n') || 'All of its files are in the game.'),
        (err) => tell(failure(err).message),
      )
    return () => {
      wanted = false
    }
  }, [problems, save, mod.id, rows, policy, needed])
  const folders = useMemo(() => {
    const found = new Map<string, { files: number; bytes: number }>()
    for (const { path, bytes } of files ?? []) {
      const own = inData(path)
      const name = own.includes('/') ? own.slice(0, own.lastIndexOf('/')) : 'Data'
      const folder = found.get(name) ?? { files: 0, bytes: 0 }
      found.set(name, { files: folder.files + 1, bytes: folder.bytes + bytes })
    }
    return [...found].sort(([a], [b]) => a.localeCompare(b))
  }, [files])
  const paths = (files ?? []).map((f) => inData(f.path))
  const own = paths.filter((p) => /^[^/]+\.es[mpl]$/i.test(p))
  const settings = on && openSettings && settingsIn(paths)
  const { winner } = judge(profile.policy)
  const pairs = conflicts.pairs
    .filter((pair) => pair.mods.includes(mod))
    .map((pair) => {
      const at = pair.mods.indexOf(mod)
      const won = winner(pair)
      return { pair, other: pair.mods[1 - at], result: won < 0 ? 0 : won === at ? 1 : 2 }
    })
    .sort((a, b) => a.result - b.result || b.pair.files.length - a.pair.files.length)
  const users = data.profiles.filter((p) => p.rows.some((row) => row.variantId === mod.id))
  const page = nexusPage(mod.archive)

  const fact = (label: string, value: ReactNode, mono = false) =>
    value && (
      <>
        <span className="label t-small">{label}</span>
        <span className={mono ? 't-path' : 't-body'}>{value}</span>
      </>
    )
  const nothing = (text: string) => <li className="t-small muted">{text}</li>
  const waiting = error || (files ? '' : 'Reading')
  const tabs = {
    about: { label: 'Overview', number: undefined, more: undefined },
    plugins: {
      label: 'Plugins',
      number: files && own.length,
      more: { label: 'Show in Plugins', page: 'plugins' as const, at: mod.id },
    },
    files: { label: 'Files', number: files?.length, more: undefined },
    conflicts: {
      label: 'Conflicts',
      number: pairs.length,
      more: { label: 'Show in Conflicts', page: 'conflicts' as const, at: mod.modId },
    },
    needs: { label: 'Needs', number: undefined, more: undefined },
  }
  const { more, number } = tabs[tab]
  const keys = Object.keys(tabs) as (typeof tab)[]
  function onKeyDown(e: KeyboardEvent<HTMLElement>) {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key]
    if (!step) return
    const at = (keys.indexOf(tab) + step + keys.length) % keys.length
    setTab(keys[at])
    ;(e.currentTarget.children[at] as HTMLElement).focus()
  }
  return (
    <Dialog
      title={mod.name}
      beside={<State name={mod.name} on={on} onClick={toggle} />}
      className="at-details"
      close={close}
    >
      <div
        className="at-switch t-small"
        role="tablist"
        aria-label="About this mod"
        onKeyDown={onKeyDown}
      >
        {keys.map((key) => (
          <button
            key={key}
            role="tab"
            aria-selected={key === tab}
            tabIndex={key === tab ? 0 : -1}
            autoFocus={key === 'about'}
            onClick={() => setTab(key)}
          >
            {tabs[key].label}
            {tabs[key].number !== undefined && (
              <span>{tabs[key].number!.toLocaleString('en-US')}</span>
            )}
          </button>
        ))}
      </div>
      <div className={'body ' + tab} role="tabpanel" aria-label={tabs[tab].label} tabIndex={0}>
        {tab === 'about' && (
          <div className="at-form">
            {problems && fact('In the game', story)}
            {page && (
              <>
                <span className="label t-small">Nexus page</span>
                <div className="at-pick">
                  <output className="t-path">{page.replace('https://www.', '')}</output>
                  <Copy text={page} />
                </div>
              </>
            )}
            {fact('Mark', notes[mod.modId]?.mark)}
            {fact('Note', notes[mod.modId]?.note)}
            {fact('Version', mod.version)}
            {fact('Author', mod.author)}
            {fact('Category', mod.category)}
            {mod.archive &&
              fact(
                'Size',
                `${bytes(space([mod]))}, ${bytes(mod.archive.expandedBytes)} of it unpacked`,
              )}
            {fact('From', mod.archive?.filename, true)}
            {fact(
              'Profiles',
              list(
                users.map((p) => p.name),
                6,
              ),
            )}
          </div>
        )}
        {tab === 'plugins' && (
          <ul className="at-facts">
            {own.map((name) => {
              const plugin = plugins?.find(
                (p) => p.variantId === mod.id && p.name.toLowerCase() === name.toLowerCase(),
              )
              const problem = on && plugin && note(plugin)
              const active = on && !!plugin?.enabled
              return (
                <li key={name}>
                  <span className={'t-small ' + (active ? 'yes' : 'no')}>
                    {active ? 'Active' : 'Disabled'}
                  </span>
                  <span className="t-num muted">{active && plugin.index}</span>
                  <b className="t-strong">{name}</b>
                  {problem ? (
                    <span className={'note t-small cross'} data-hint={problem}>
                      <Icon name="cross" />
                      <b>{problem}</b>
                    </span>
                  ) : (
                    <span />
                  )}
                </li>
              )
            })}
            {!own.length && nothing(waiting || 'This mod has no plugins.')}
          </ul>
        )}
        {tab === 'files' && (
          <ul className="at-facts">
            {folders.map(([name, folder]) => (
              <li key={name}>
                <b className="t-path" data-hint={name}>
                  {name}
                </b>
                <span className="t-small muted">{count(folder.files, 'file')}</span>
                <span className="t-num muted">{bytes(folder.bytes)}</span>
              </li>
            ))}
            {waiting && nothing(waiting)}
          </ul>
        )}
        {tab === 'conflicts' && (
          <ul className="at-facts">
            {pairs.map(({ pair, other, result }) => (
              <li key={pair.id}>
                <span className={'t-small ' + ['new', 'yes', 'muted'][result]}>
                  {['Unresolved', 'Wins', 'Loses'][result]}
                </span>
                <b className="t-strong">{other.name}</b>
                <span className="t-small muted">{count(pair.files.length, 'file')}</span>
              </li>
            ))}
            {!pairs.length && nothing('No other mod has the same files.')}
          </ul>
        )}
        {tab === 'needs' && (
          <ModNeeds
            api={problems}
            nexus={nexus}
            mod={mod}
            variants={data.variants}
            changed={() => setNeeded(needed + 1)}
          />
        )}
      </div>
      <footer>
        {tab === 'about' && editMods && (
          <button className="at-btn t-strong quiet" onClick={() => editMods([mod.modId])}>
            Edit
          </button>
        )}
        {tab === 'about' && settings && (
          <button
            className="at-btn t-strong quiet go"
            onClick={() => {
              close()
              openSettings(settings)
            }}
          >
            Mod settings
          </button>
        )}
        {more && !!number && (
          <button
            className="at-btn t-strong quiet go"
            onClick={() => {
              close()
              go(more.page, more.at)
            }}
          >
            {more.label}
          </button>
        )}
        <button className="at-btn t-strong primary done" onClick={close}>
          Done
        </button>
      </footer>
    </Dialog>
  )
}

export function Copy({
  text,
  label = 'Copy',
  title = text,
  className = 'at-tool t-small',
}: {
  text: string
  label?: string
  title?: string
  className?: string
}) {
  const [copied, setCopied] = useState(false)
  return (
    <button
      type="button"
      className={className}
      {...hint(title)}
      onClick={() => void navigator.clipboard.writeText(text).then(() => setCopied(true))}
    >
      {copied ? 'Copied' : label}
    </button>
  )
}
