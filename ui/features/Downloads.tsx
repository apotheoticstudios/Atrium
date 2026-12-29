import { useEffect, useState } from 'react'
import type { Load } from '../nexus'
import { bytes } from './format'
import { hint } from './Hint'
import { going, isOpen, type Nexus, type Wanted } from './nexus'

/** Installs a file from Nexus Mods, stops its download, or imports it once it is here. */
export function Get({
  nexus,
  wanted,
  label = 'Install',
  said,
  off,
  className = 'at-use t-small',
}: {
  nexus: Nexus
  wanted: Wanted
  label?: string
  /** What a screen reader says after the label. */
  said?: string
  /** Why Atrium cannot import this file. */
  off?: string
  className?: string
}) {
  const load = nexus.loads?.find((l) => l.modId === wanted.id && l.fileId === wanted.file)
  const active = !!load && going(load)
  const ready = load?.state === 'finished'
  const word = active ? 'Cancel' : ready ? 'Import' : label
  return (
    <button
      className={active ? className.replace(' primary', '') : className}
      aria-label={said && word + ' ' + said}
      disabled={!!off && !load}
      {...hint(off)}
      onClick={() => {
        if (active) void nexus.act({ type: 'remove', id: load.id })
        else if (ready) void nexus.act(again(load))
        else void nexus.get(wanted)
      }}
    >
      {word}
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
    running: !total ? 'Starting' : done < total ? part : 'Checking the file',
    paused: part ? 'Paused at ' + part : 'Paused',
    failed: load.error?.message ?? '',
  }
  const text = texts[load.state] ?? ''
  return { text, at: total && going(load) && done ? (done / total) * 100 : undefined }
}
export const Track = ({ at, name }: { at: number; name: string }) => (
  <div
    className="at-track"
    role="progressbar"
    aria-label={name}
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={Math.floor(at)}
  >
    <i style={{ width: at + '%' }} />
  </div>
)

/** Whether a download needs a new link from the website to go on. */
export const siteOnly = ({ state, collection, error }: Load) =>
  state === 'failed' &&
  !collection &&
  ['PREMIUM_NEEDED', 'LINK_EXPIRED', 'LINK_REFUSED'].includes(error?.code ?? '')
/** Goes on with a download that stopped, or leads to the page where that has to begin. */
function On({ nexus, load }: { nexus: Nexus; load: Load }) {
  const { id, modId, fileId, state } = load
  const site = siteOnly(load)
  return (
    <button
      className="at-use t-small"
      onClick={() =>
        void nexus.act(site ? { type: 'openPage', modId, fileId } : { type: 'resume', id })
      }
    >
      {state === 'paused' ? 'Resume' : site ? 'Open page' : 'Try again'}
    </button>
  )
}

/** The downloads of one mod, where it can be installed. */
export function Download({ nexus, id, offer }: { nexus: Nexus; id: number; offer: () => void }) {
  const { failed, sent, links, account } = nexus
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
      {sent === id && !own.length && (
        <div className="now" role="status">
          <span className="t-small">
            {account && links
              ? 'Press the download button on the page that opened. The file then arrives here.'
              : 'Only Premium accounts can download inside Atrium. Download the file on the page that opened, then import it.'}
          </span>
          {!(account && links) && (
            <div className="row">
              <button className="at-use t-small" onClick={offer}>
                Import
              </button>
              {account && links === false && (
                <button
                  className="at-use t-small"
                  {...hint('Downloads from the website then start in Atrium')}
                  onClick={() => void nexus.act({ type: 'handleLinks', on: true })}
                >
                  Open links in Atrium
                </button>
              )}
            </div>
          )}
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
      <span className="t-small">{failed ? text : `${name}, ${lower(text)}`}</span>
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
