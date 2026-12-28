import { useState } from 'react'
import { Icon } from '../icons'
import type { Action, Bookmark } from '../types'
import { Empty } from './Empty'
import { failure } from './failure'
import type { Page } from './Sidebar'

/** Links from earlier versions of Atrium stay here until Browse shows Nexus Mods itself. */
export function Browse({
  links,
  open,
  perform,
  go,
}: {
  links: Bookmark[]
  open?: (id: string) => Promise<void>
  perform: (action: Action) => Promise<unknown>
  go: (page: Page) => void
}) {
  const [error, setError] = useState('')
  const attempt = (task: Promise<unknown> | undefined) => {
    setError('')
    void task?.catch((err) => setError(failure(err).message))
  }
  return (
    <Empty text="Atrium cannot show Nexus Mods yet. Download a mod in your browser, then import its ZIP file.">
      <div className="at-links">
        <button className="at-btn t-strong primary" onClick={() => go('library')}>
          Open Library
        </button>
        {links.length > 0 && (
          <ul className="at-facts" aria-label="Saved links">
            {links.map(({ id, title, url }) => (
              <li key={id}>
                <button className="at-link" title={url} onClick={() => attempt(open?.(id))}>
                  <span className="t-strong">{title}</span>
                </button>
                <button
                  className="at-tool"
                  aria-label={'Remove ' + title}
                  title="Remove"
                  onClick={() => attempt(perform({ type: 'unbookmark', id }))}
                >
                  <Icon name="cross" />
                </button>
              </li>
            ))}
          </ul>
        )}
        {error && (
          <p className="t-small blocked" role="alert">
            {error}
          </p>
        )}
      </div>
    </Empty>
  )
}
