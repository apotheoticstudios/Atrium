import { useEffect, useRef, useState, type FormEvent } from 'react'
import { Icon } from '../icons'
import type { Load } from '../nexus'
import type { Variant } from '../types'
import { Confirm } from './Dialog'
import { failure } from './failure'
import { bytes, isFile, nexusId } from './format'
import { hint } from './Hint'
import { going, SIGN_IN, type Nexus, type Wanted } from './nexus'
import { Tool } from './Toolbar'
import { count } from './words'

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

/** Offers a complete download for import once more. */
const again = ({ modId, fileId, collection: of }: Load) =>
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
  const texts: Record<Load['state'], string> = {
    waiting: 'Waiting',
    running: !total ? 'Starting' : done < total ? part : 'Checking the file',
    paused: part ? 'Paused at ' + part : 'Paused',
    failed: load.error?.message ?? '',
    finished: bytes(done),
  }
  // The list only says that one runs again once something else about it changes.
  const text = texts[now && load.state === 'waiting' ? 'running' : load.state]
  return { text, at: total && going(load) && done ? (done / total) * 100 : undefined }
}
const Track = ({ at, name }: { at: number; name: string }) => (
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

/** Goes on with a download that stopped, or leads to the page where that has to begin. */
function On({ nexus, load, said }: { nexus: Nexus; load: Load; said?: string }) {
  const { id, modId, fileId, state, error } = load
  // These need a new link from the website.
  const site =
    state === 'failed' &&
    !load.collection &&
    ['PREMIUM_NEEDED', 'LINK_EXPIRED', 'LINK_REFUSED'].includes(error?.code ?? '')
  const word =
    state === 'running' || state === 'waiting'
      ? 'Pause'
      : state === 'paused'
        ? 'Resume'
        : site
          ? 'Open page'
          : 'Try again'
  return (
    <button
      className="at-use t-small"
      aria-label={said && `${word} ${said}`}
      onClick={() =>
        void nexus.act(
          site
            ? { type: 'openPage', modId, fileId }
            : { type: word === 'Pause' ? 'pause' : 'resume', id },
        )
      }
    >
      {word}
    </button>
  )
}

/** The downloads of one mod, where it can be installed. */
export function Download({ nexus, id, offer }: { nexus: Nexus; id: number; offer: () => void }) {
  const { failed, sent, links, account } = nexus
  const own = nexus.loads?.filter((load) => load.modId === id && load.state !== 'finished') ?? []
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

/** Everything that Atrium downloads or has downloaded and not imported. */
export function Downloads({ nexus, variants }: { nexus: Nexus; variants: Variant[] }) {
  const { loads, lost, account } = nexus
  const [link, setLink] = useState('')
  const [error, setError] = useState('')
  const [sending, setSending] = useState(false)
  const [clearing, setClearing] = useState(false)
  const field = useRef<HTMLInputElement>(null)
  const ready = loads?.filter((load) => load.state === 'finished') ?? []
  const over = loads?.filter((load) => !going(load)) ?? []

  async function send(text: string) {
    if (!text.trim() || sending) return
    setSending(true)
    setError('')
    try {
      await nexus.api!.act({ type: 'openLink', link: text })
      setLink('')
    } catch (err) {
      setError(failure(err).message)
    }
    setSending(false)
  }
  /** Keeps the focus near a row that goes away. */
  async function remove(id: string, row: Element) {
    const next = (row.nextElementSibling ?? row.previousElementSibling) as HTMLElement | null
    if (!(await nexus.act({ type: 'remove', id }))) return
    const near = next?.querySelector<HTMLElement>('button')
    ;(near ?? field.current)?.focus()
  }
  return (
    <section className="at-sheet at-loads" aria-label="Downloads" aria-busy={!loads && !lost}>
      <header>
        <form
          noValidate
          onSubmit={(e: FormEvent) => {
            e.preventDefault()
            void send(link)
          }}
        >
          <input
            ref={field}
            className="t-small"
            type="text"
            placeholder="Paste a download link"
            aria-label="Paste a download link from Nexus Mods"
            {...hint(account === null ? SIGN_IN : 'From “Mod manager download” on the website')}
            autoComplete="off"
            spellCheck={false}
            disabled={account === null}
            value={link}
            onChange={(e) => setLink(e.currentTarget.value)}
            onPaste={(e) => {
              const text = e.clipboardData.getData('text')
              // Anything else could be one part of an address.
              if (!/^\s*nxm:/i.test(text)) return
              e.preventDefault()
              setLink(text.trim())
              void send(text)
            }}
          />
        </form>
        <Tool off="Atrium cannot watch a folder yet">Watch folder</Tool>
        {over.length > 0 && (
          <Tool
            title="Deletes the finished and failed downloads"
            onClick={() => (ready.length ? setClearing(true) : void nexus.act({ type: 'clear' }))}
          >
            Clear
          </Tool>
        )}
        {ready.length > 1 && (
          <button
            className="at-tool t-small primary"
            onClick={() => void nexus.act({ type: 'importAll' })}
          >
            Import all
          </button>
        )}
      </header>
      {error && (
        <p className="at-fail2 t-small" role="alert">
          {error}
        </p>
      )}
      {lost ? (
        <div className="none" role="alert">
          <p className="t-body">{lost}</p>
          <button className="at-use t-small" onClick={() => void nexus.start()}>
            Try again
          </button>
        </div>
      ) : (
        loads && !loads.length && <p className="none t-small muted">No downloads.</p>
      )}
      {!!loads?.length && (
        <ul>
          {loads.map((load) => (
            <Row
              key={load.id}
              {...{ nexus, load, variants }}
              remove={(row) => void remove(load.id, row)}
            />
          ))}
        </ul>
      )}
      {clearing && (
        <Confirm
          title="Clear downloads?"
          action="Clear"
          close={() => setClearing(false)}
          go={() => {
            setClearing(false)
            void nexus.act({ type: 'clear' })
          }}
        >
          {count(ready.length, 'file')} {ready.length === 1 ? 'is' : 'are'} not imported yet. This
          deletes {ready.length === 1 ? 'it' : 'them'}.
        </Confirm>
      )}
    </section>
  )
}

function Row({
  nexus,
  load,
  variants,
  remove,
}: {
  nexus: Nexus
  load: Load
  variants: Variant[]
  remove: (row: Element) => void
}) {
  const { text, at } = useFar(nexus, load)
  const { state } = load
  const name = nexus.name(load)
  const ready = state === 'finished'
  const same =
    ready && variants.some((v) => nexusId(v.archive) === load.modId && isFile(v.archive, load))
  const old = ready && !same && nexus.replaces(load, variants)
  const about = same ? 'already in the library' : old && 'newer than ' + old.version
  return (
    <li data-load={load.id}>
      <div className="what">
        <span className="t-strong" data-hint={load.filename || name}>
          {name} {load.version && <i className="muted">{load.version}</i>}
        </span>
        <span className={'t-small ' + (state === 'failed' ? 'bad' : 'muted')}>
          {[text, about].filter(Boolean).join(', ')}
        </span>
        {at !== undefined && <Track at={at} name={name} />}
      </div>
      {ready ? (
        <button
          className="at-use t-small"
          aria-label={(old ? 'Update ' : 'Import ') + name}
          onClick={() => void nexus.act(again(load))}
        >
          {old ? 'Update' : 'Import'}
        </button>
      ) : (
        <On nexus={nexus} load={load} said={name} />
      )}
      <button
        className="close"
        aria-label={(going(load) ? 'Cancel ' : 'Delete ') + name}
        data-hint={going(load) ? 'Cancel' : 'Delete the file'}
        onClick={(e) => remove(e.currentTarget.closest('li')!)}
      >
        <Icon name="cross" />
      </button>
    </li>
  )
}
