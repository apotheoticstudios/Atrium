import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import {
  Archive,
  BookmarkPlus,
  Check,
  Copy,
  ExternalLink,
  FileArchive,
  Link2,
  Trash2,
  Upload,
  X,
} from 'lucide-react'
import type {
  Bookmark,
  Dispatch,
  LibraryApi,
  LibraryFile,
  Offer,
  Progress,
  Variant,
  Workspace,
} from '../types'
import { ImportFields, type Metadata } from './ImportFields'
import { bytes, inferMetadata } from './format'

function reason(err: unknown) {
  return (err as { message?: string })?.message ?? 'The operation failed. Please try again.'
}

export function Modal({
  children,
  close,
  locked = false,
}: {
  children: ReactNode
  close: () => void
  locked?: boolean
}) {
  const dialog = useRef<HTMLDialogElement>(null)
  // A dialog only returns focus if it closes before React removes it.
  useLayoutEffect(() => {
    const d = dialog.current!
    d.showModal()
    return () => d.close()
  }, [])
  return (
    <dialog
      ref={dialog}
      className="library-dialog"
      aria-labelledby="library-title"
      onCancel={(e) => {
        e.preventDefault()
        if (!locked) close()
      }}
    >
      {children}
    </dialog>
  )
}

function ImportDialog({
  offer,
  api,
  data,
  remaining,
  close,
  advance,
  refresh,
  lock,
}: {
  offer: Offer
  api: LibraryApi
  data: Workspace
  remaining: number
  close: () => void
  advance: () => void
  refresh: () => Promise<Workspace>
  lock: (value: boolean) => void
}) {
  const [fields, setFields] = useState<Metadata>(() => ({
    ...inferMetadata(offer.filename),
    author: '',
    category: '',
  }))
  const [progress, setProgress] = useState<Progress>()
  const [cancelling, setCancelling] = useState(false)
  const [error, setError] = useState('')
  const [result, setResult] = useState('')
  const running = !!progress
  useEffect(() => {
    const subscription = api.progress((update) => {
      if (update.token === offer.token) setProgress((prev) => (prev ? update.progress : prev))
    })
    return () => {
      void subscription.then((unlisten) => unlisten())
    }
  }, [api, offer.token])
  async function run() {
    if (running) return
    lock(true)
    setProgress({ stage: 'Preparing', done: 0, total: 1, cancellable: true })
    setError('')
    try {
      const response = await api.importZip(offer.token, fields)
      const latest = await refresh()
      const item = latest.variants.find((v) => v.id === response.variantId)
      const label = item ? item.name + ' ' + item.version : offer.filename
      setResult(
        response.repaired
          ? label + ' is repaired. The library had lost or damaged some of its files.'
          : response.alreadyImported
            ? label + ' is already in the library. No duplicate was created.'
            : label + ' was added to the library. Add it to a profile when you’re ready.',
      )
    } catch (e) {
      if ((e as { code?: string })?.code === 'CANCELLED') {
        advance()
        return
      }
      setError(reason(e))
    } finally {
      setProgress(undefined)
      setCancelling(false)
      lock(false)
    }
  }
  return (
    <Modal close={close} locked={running}>
      <h2 id="library-title">
        {result ? 'Import complete' : 'Import ZIP'}
        {remaining > 0 && <small>{remaining} more in queue</small>}
      </h2>
      <div className="file-summary">
        <FileArchive />
        <span>
          {offer.filename}
          <small>{bytes(offer.bytes)}</small>
        </span>
      </div>
      {result ? (
        <>
          <p role="status">{result}</p>
          <div className="actions">
            <button className="primary" onClick={advance}>
              {remaining ? 'Next archive' : 'Done'}
            </button>
          </div>
        </>
      ) : (
        <form
          onSubmit={(e) => {
            e.preventDefault()
            void run()
          }}
        >
          <ImportFields
            existing={data.variants}
            value={fields}
            onChange={setFields}
            disabled={running}
          />
          {progress && (
            <div className="progress" role="status">
              {progress.stage}
              <progress max={progress.total || 1} value={progress.done} />
            </div>
          )}
          {error && <p role="alert">{error}</p>}
          <div className="actions">
            {progress ? (
              <button
                type="button"
                disabled={cancelling || !progress.cancellable}
                onClick={() => {
                  setCancelling(true)
                  void api.cancel(offer.token).catch((e) => {
                    setCancelling(false)
                    setError(reason(e))
                  })
                }}
              >
                {cancelling ? 'Cancelling…' : 'Cancel import'}
              </button>
            ) : (
              <>
                <button type="button" onClick={close}>
                  {remaining ? 'Cancel queue' : 'Cancel'}
                </button>
                {remaining > 0 && (
                  <button type="button" onClick={advance}>
                    Skip
                  </button>
                )}
                <button
                  type="submit"
                  className="primary"
                  disabled={!fields.name.trim() || !fields.version.trim()}
                >
                  <Upload />
                  Import
                </button>
              </>
            )}
          </div>
        </form>
      )}
    </Modal>
  )
}

function Details({
  item,
  inspect,
  api,
  data,
  close,
  refresh,
  dirty,
  lock,
}: {
  item: Variant
  inspect: (version: Variant) => void
  api: LibraryApi
  data: Workspace
  close: () => void
  refresh: () => Promise<Workspace>
  dirty: boolean
  lock: (value: boolean) => void
}) {
  const [files, setFiles] = useState<LibraryFile[]>()
  const [search, setSearch] = useState('')
  const [busy, setBusy] = useState(false)
  const [confirm, setConfirm] = useState(false)
  const [error, setError] = useState('')
  const profiles = data.profiles.filter((p) => p.rows.some((row) => row.variantId === item.id))
  const versions = data.variants.filter((v) => v.modId === item.modId && v.archive)
  const archive = item.archive!
  useEffect(() => {
    void api
      .files(item.id)
      .then(setFiles)
      .catch((e) => setError(reason(e)))
  }, [api, item.id])
  const matches = files?.filter((f) => f.path.toLowerCase().includes(search.trim().toLowerCase()))
  const [limit, setLimit] = useState(100)
  async function remove() {
    setBusy(true)
    lock(true)
    try {
      await api.remove(item.id)
      await refresh()
      close()
    } catch (e) {
      setError(reason(e))
    } finally {
      lock(false)
      setBusy(false)
    }
  }
  return (
    <Modal close={close} locked={busy}>
      <h2 id="library-title">
        {item.name} · {item.version}
      </h2>
      {!confirm && versions.length > 1 && (
        <label className="inspect-version">
          Inspect version
          <select
            aria-label="Inspect version"
            value={item.id}
            onChange={(e) => {
              const version = versions.find((v) => v.id === e.target.value)
              if (version) inspect(version)
            }}
          >
            {versions.map((v) => (
              <option key={v.id} value={v.id}>
                {v.version}
              </option>
            ))}
          </select>
          <small>This leaves your profile unchanged.</small>
        </label>
      )}
      <div className="file-summary">
        <Archive />
        <span>
          {archive.filename}
          <small>
            {bytes(archive.bytes)} ZIP · {bytes(archive.expandedBytes)} extracted ·{' '}
            {archive.fileCount} files
          </small>
        </span>
      </div>
      <small>SHA-256</small>
      <code>{archive.digest}</code>
      <p>
        {profiles.length
          ? 'Used by ' + profiles.map((p) => p.name).join(', ')
          : 'No saved profile uses this version.'}
      </p>
      {!confirm && (
        <>
          <input
            type="search"
            aria-label="Search archive files"
            placeholder="Search archive files…"
            value={search}
            onChange={(e) => {
              setSearch(e.target.value)
              setLimit(100)
            }}
          />
          <div className="file-list">
            {matches
              ? matches.length
                ? matches.slice(0, limit).map((f) => (
                    <div key={f.path}>
                      <span>{f.path}</span>
                      <small>{bytes(f.bytes)}</small>
                    </div>
                  ))
                : 'No matching files'
              : 'Loading files…'}
            {matches && matches.length > limit && (
              <button onClick={() => setLimit(limit + 100)}>Show more</button>
            )}
          </div>
        </>
      )}
      {dirty && <p>Save or discard your draft before removing library files.</p>}
      {confirm && (
        <p>
          Remove this version, its library ZIP and its unshared files? Your original ZIP outside
          Atrium stays in place.
        </p>
      )}
      {error && <p role="alert">{error}</p>}
      <div className="actions">
        <button disabled={busy} onClick={close}>
          {confirm ? 'Cancel' : 'Close'}
        </button>
        {!profiles.length && !dirty && (
          <button
            disabled={busy}
            className={confirm ? 'danger' : ''}
            onClick={() => (confirm ? void remove() : setConfirm(true))}
          >
            <Trash2 />
            {confirm ? 'Confirm removal' : 'Remove version'}
          </button>
        )}
      </div>
    </Modal>
  )
}

type Props = {
  api: LibraryApi
  dispatch: Dispatch
  data: Workspace
  update: (next: Workspace) => void
  dirty: boolean
  lock: (active: boolean) => void
  queue: Offer[]
  setQueue: (update: (queue: Offer[]) => Offer[]) => void
  children: (inspect: (item: Variant) => void) => ReactNode
}
export function LibraryPanel({
  api,
  data,
  dispatch,
  update,
  dirty,
  lock,
  queue,
  setQueue,
  children,
}: Props) {
  const [links, setLinks] = useState(false)
  const [adding, setAdding] = useState(false)
  const [bookmark, setBookmark] = useState<Bookmark>()
  const [item, setItem] = useState<Variant>()
  const [error, setError] = useState('')
  const [copied, setCopied] = useState('')
  const [working, setWorking] = useState(false)
  const refresh = async () => {
    const latest = await dispatch({ type: 'load' })
    update(latest)
    return latest
  }
  useEffect(() => {
    if (queue.length) {
      setLinks(false)
      setError('')
    }
  }, [queue])
  async function perform(task: () => Promise<void>) {
    if (working) return
    setWorking(true)
    setError('')
    try {
      await task()
    } catch (e) {
      setError(reason(e))
    } finally {
      setWorking(false)
    }
  }
  const choose = () =>
    void perform(async () => {
      const chosen = await api.choose()
      setQueue((queue) => [...queue, ...chosen])
    })
  const close = () => {
    setBookmark(undefined)
    setAdding(false)
    setError('')
  }
  return (
    <>
      <div className="library-bar">
        <button
          aria-pressed={!links}
          onClick={() => {
            setLinks(false)
            setError('')
          }}
        >
          <Archive />
          Archives
        </button>
        <button
          aria-pressed={links}
          onClick={() => {
            setLinks(true)
            setError('')
          }}
        >
          <Link2 />
          Bookmarks ({data.bookmarks.length})
        </button>
        {links ? (
          <button
            className="right primary"
            onClick={() => {
              setError('')
              setAdding(true)
            }}
          >
            <BookmarkPlus /> Save link
          </button>
        ) : (
          <button className="right primary" onClick={choose} disabled={working}>
            <Upload />
            Import ZIP
          </button>
        )}
      </div>
      {error && !adding && !bookmark && <div role="alert">{error}</div>}
      {!links ? (
        <>
          {data.variants.length ? (
            <>
              <small>Drop ZIPs anywhere to import. Select a mod name to inspect its files.</small>
              {children(setItem)}
            </>
          ) : (
            <button className="drop-area" disabled={working} onClick={choose}>
              <FileArchive />
              <b>Drop ZIP archives here</b>
              <span>or choose files from your computer</span>
              <small>Keep one local copy and share it across profiles.</small>
            </button>
          )}
        </>
      ) : (
        <div className="bookmarks">
          {data.bookmarks.length === 0 ? (
            <section className="empty">
              <Link2 />
              <h2>Save mods for later</h2>
              <p>Bookmark a mod page or download URL without downloading the file.</p>
            </section>
          ) : (
            data.bookmarks.map((b) => (
              <section className="bookmark" key={b.id}>
                <Link2 />
                <div>
                  <b>{b.title}</b>
                  <small title={b.url}>{b.url}</small>
                </div>
                <button
                  className="icon"
                  title="Copy link"
                  aria-label={'Copy ' + b.title}
                  onClick={() =>
                    void perform(async () => {
                      await navigator.clipboard.writeText(b.url)
                      setCopied(b.id)
                      setTimeout(() => setCopied(''), 1800)
                    })
                  }
                >
                  {copied === b.id ? <Check /> : <Copy />}
                </button>
                <button
                  aria-label={'Open ' + b.title}
                  onClick={() => void perform(() => api.open(b.id))}
                >
                  <ExternalLink /> Open
                </button>
                <button
                  className="icon remove"
                  aria-label={'Remove ' + b.title}
                  onClick={() => {
                    setError('')
                    setBookmark(b)
                  }}
                >
                  <X />
                </button>
              </section>
            ))
          )}
        </div>
      )}
      {queue.length > 0 && (
        <ImportDialog
          key={queue[0].token}
          offer={queue[0]}
          remaining={queue.length - 1}
          api={api}
          data={data}
          lock={lock}
          close={() => setQueue(() => [])}
          advance={() => setQueue((queue) => queue.slice(1))}
          refresh={refresh}
        />
      )}
      {item && (
        <Details
          key={item.id}
          item={item}
          inspect={setItem}
          data={data}
          api={api}
          close={() => setItem(undefined)}
          dirty={dirty}
          lock={lock}
          refresh={refresh}
        />
      )}
      {(adding || bookmark) && (
        <Modal close={close} locked={working}>
          <form
            onSubmit={(e) => {
              e.preventDefault()
              const form = new FormData(e.currentTarget)
              void perform(async () => {
                update(
                  await dispatch(
                    bookmark
                      ? { type: 'unbookmark', id: bookmark.id }
                      : {
                          type: 'bookmark',
                          title: String(form.get('title')),
                          url: String(form.get('url')),
                        },
                  ),
                )
                close()
              })
            }}
          >
            <h2 id="library-title">{bookmark ? 'Remove bookmark?' : 'Save a link'}</h2>
            {bookmark ? (
              <p>{bookmark.title}</p>
            ) : (
              <>
                <label>
                  Mod name
                  <input name="title" required maxLength={120} />
                </label>
                <label>
                  Link
                  <input name="url" type="url" placeholder="https://…" required maxLength={4096} />
                </label>
                <small>
                  Use a permanent mod page when possible. Links are stored locally, including any
                  query parameters.
                </small>
              </>
            )}
            {error && <p role="alert">{error}</p>}
            <div className="actions">
              <button type="button" disabled={working} onClick={close}>
                Cancel
              </button>
              <button disabled={working} className={bookmark ? 'danger' : 'primary'}>
                {bookmark ? 'Remove' : 'Save bookmark'}
              </button>
            </div>
          </form>
        </Modal>
      )}
    </>
  )
}
