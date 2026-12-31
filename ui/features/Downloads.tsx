import { useEffect, useState } from 'react'
import type { Load } from '../nexus'
import { bytes } from './format'
import { hint } from './Hint'
import { Icon } from '../icons'
import { going, isOpen, type Nexus, type Wanted } from './nexus'

/** Installs a file from Nexus Mods, or stops its download. */
export function Get({
  nexus,
  wanted,
  label = 'Install',
  said,
  off,
  go,
  className = 'at-use t-small',
}: {
  nexus: Nexus
  wanted: Wanted
  label?: string
  /** What a screen reader says after the label. */
  said?: string
  /** Why Atrium cannot import this file. */
  off?: string
  /** Does something else than to download only this file. */
  go?: () => void
  className?: string
}) {
  const load = nexus.loads?.find((l) => l.modId === wanted.id && l.fileId === wanted.file)
  const active = !!load && going(load)
  const ready = load?.state === 'finished'
  const installing = !!load && nexus.installing.has(load.id)
  const starting = !!go && !load && nexus.starting.has(wanted.id)
  const word = installing ? 'Installing' : active ? 'Cancel' : starting ? 'Starting' : label
  return (
    <button
      className={active ? className.replace(' primary', '') : className}
      aria-label={said && word + ' ' + said}
      disabled={(!!off && !load) || installing || starting}
      {...hint(off)}
      onClick={() => {
        if (active) void nexus.act({ type: 'remove', id: load.id })
        else if (ready) void nexus.act(again(load))
        else if (go) go()
        else void nexus.get(wanted)
      }}
    >
      {word}
    </button>
  )
}

/** How far Atrium is with a mod that it installs, if it does. */
export function stageOf(nexus: Nexus, id: number) {
  const loads = nexus.loads?.filter((load) => load.modId === id && !load.collection) ?? []
  if (loads.some((load) => nexus.installing.has(load.id))) return 'Installing'
  if (loads.some(going)) return 'Downloading'
  return nexus.starting.has(id) ? 'Starting' : undefined
}
/** Installs a mod with everything that it requires, or turns on what the library has. Says how far
 * that is, and nothing once the profile uses the newest version. */
export function Quick({
  nexus,
  id,
  name,
  mark = '',
  idle = false,
  className = 'at-use t-small',
  tabIndex,
  before,
}: {
  nexus: Nexus
  id: number
  name: string
  /** What the library has of it. */
  mark?: '' | 'In library' | 'Update'
  /** The open profile does not use it. */
  idle?: boolean
  className?: string
  tabIndex?: number
  /** Called with the press. */
  before?: () => void
}) {
  const word = stageOf(nexus, id)
  const enable = mark === 'In library' && idle
  if (!word && mark === 'In library' && !enable) return null
  const label = enable ? 'Enable' : mark === 'Update' ? 'Update' : 'Install'
  return (
    <button
      className={className}
      tabIndex={tabIndex}
      aria-label={`${word ?? label} ${name}`}
      disabled={!!word}
      {...hint(enable ? 'It is in the library, but not active in this profile' : undefined)}
      onClick={() => {
        before?.()
        if (enable) void nexus.enable(id)
        else void nexus.install([id])
      }}
    >
      {word ?? label}
    </button>
  )
}

/** Offers a complete download for import once more, or begins one again that has no file. */
export const again = ({ modId, fileId, collection: of }: Load) =>
  of
    ? {
        type: 'openLink' as const,
        link: `nxm://skyrimspecialedition/collections/${of.slug}/revisions/${of.revision}`,
      }
    : { type: 'download' as const, modId, fileId }

/** How far a download is. It listens by itself, so that nothing else draws again for that. */
function useFar(nexus: Nexus, load: Load) {
  const [now, setNow] = useState<{ done: number; total: number }>()
  const { api } = nexus
  const { id } = load
  const live = load.state === 'running' || load.state === 'waiting'
  useEffect(() => {
    if (!api || !live) return
    const sub = api.work((work) => work.id === id && setNow(work))
    return () => {
      void sub.then((stop) => stop())
      setNow(undefined)
    }
  }, [api, id, live])
  const { done, total } = now ?? load
  const part = total ? `${bytes(done)} of ${bytes(total)}` : ''
  const texts: Partial<Record<Load['state'], string>> = {
    waiting: 'Waiting',
    running: load.outside
      ? 'Downloading'
      : load.error
        ? 'Retrying'
        : !total
          ? 'Starting'
          : done < total
            ? part
            : 'Checking the file',
    paused: part ? 'Paused at ' + part : 'Paused',
    failed: load.error?.message ?? '',
  }
  const text = texts[load.state] ?? ''
  return { text, at: total && going(load) && done ? (done / total) * 100 : undefined }
}
/** Without `at`, nobody knows how much there is to do. */
export const Track = ({ at, name }: { at: number | undefined; name: string }) => (
  <div
    className={'at-track' + (at === undefined ? ' busy' : '')}
    role="progressbar"
    aria-label={name}
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={at === undefined ? undefined : Math.floor(at)}
  >
    <i style={at === undefined ? undefined : { width: at + '%' }} />
  </div>
)

/** Whether a download needs a new link from the website to go on. */
export const siteOnly = ({ state, collection, site, error }: Load) =>
  state === 'failed' &&
  !collection &&
  !site &&
  ['PREMIUM_NEEDED', 'LINK_EXPIRED', 'LINK_REFUSED', 'STOPPED'].includes(error?.code ?? '')
/** Goes on with a download that stopped, or leads to the page where that has to begin. */
function On({ nexus, load }: { nexus: Nexus; load: Load }) {
  const { id, modId, fileId, state } = load
  const site = siteOnly(load)
  return (
    <button
      className="at-use t-small"
      onClick={() =>
        void (site && nexus.account?.premium === false
          ? nexus.visit(modId, fileId)
          : nexus.act(site ? { type: 'openPage', modId, fileId } : { type: 'resume', id }))
      }
    >
      {state === 'paused' ? 'Resume' : site ? 'Open page' : 'Try again'}
    </button>
  )
}

/** Leads a free account through the pages of the files that it wants, one after another. */
export function Walk({
  nexus,
  walk,
  offer,
}: {
  nexus: Nexus
  walk: NonNullable<Nexus['walk']>
  /** Asks for a file, and says whether there is one. */
  offer: () => Promise<boolean>
}) {
  const { account, links } = nexus
  const { files, at, again, next, stop, windowed, browse } = walk
  const name = files[at].about.name ?? 'Mod ' + files[at].id
  const alone = windowed || (account && links)
  const button = (label: string, go: () => void, tip?: string) => (
    <button className="at-use t-small" {...hint(tip)} onClick={go}>
      {label}
    </button>
  )
  return (
    <section className="at-note" aria-label="Downloads from the website">
      <span>
        <Icon name="browse" />
      </span>
      <div role="status">
        <b className="t-strong">
          {files.length > 1 ? `${at + 1} of ${files.length}: ${name}` : name}
        </b>
        <p className="t-body">
          {windowed
            ? 'Press the download button in the window that opened. Atrium does the rest.'
            : alone
              ? 'Press the download button on the page that opened. Atrium does the rest.'
              : 'Only Premium accounts can download inside Atrium. Download the file on the page that opened, then choose it here.'}
        </p>
        <div className="row">
          {!alone &&
            button('Choose file', () => void offer().then((has) => (has ? next() : undefined)))}
          {account &&
            !windowed &&
            links === false &&
            button(
              'Open links in Atrium',
              () => void nexus.act({ type: 'handleLinks', on: true }),
              'Downloads from the website then start in Atrium',
            )}
          {button('Open page', () => void again())}
          {windowed && button('Use my browser', browse)}
          {at + 1 < files.length && button('Next page', () => void next())}
        </div>
      </div>
      <button className="at-tool x" aria-label="Stop" {...hint('Stop')} onClick={stop}>
        <Icon name="cross" />
      </button>
    </section>
  )
}

/** The downloads of one mod, where it can be installed. */
export function Download({ nexus, id }: { nexus: Nexus; id: number }) {
  const { failed } = nexus
  const own = nexus.loads?.filter((load) => load.modId === id && isOpen(load)) ?? []
  return (
    <>
      {own.map((load) => (
        <Running key={load.id} nexus={nexus} load={load} />
      ))}
      {failed?.id === id && (
        <div className="now" role="alert">
          <span className="t-small">{failed.message}</span>
        </div>
      )}
    </>
  )
}
export function Running({ nexus, load }: { nexus: Nexus; load: Load }) {
  const { text, at } = useFar(nexus, load)
  const failed = load.state === 'failed'
  const name = nexus.name(load)
  return (
    <div className="now" data-load={load.id} role={failed ? 'alert' : undefined}>
      <span className="t-small" {...hint(failed ? undefined : load.error?.message)}>
        {failed ? text : `${name}, ${lower(text)}`}
      </span>
      {at !== undefined && <Track at={at} name={name} />}
      {(failed || load.state === 'paused') && (
        <div className="row">
          <On nexus={nexus} load={load} />
        </div>
      )}
    </div>
  )
}
const lower = (text: string) => text[0].toLowerCase() + text.slice(1)
