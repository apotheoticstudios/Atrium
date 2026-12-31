import { useMemo, useState, type MouseEvent, type ReactNode } from 'react'
import type { SetMod } from '../collections'
import { bytes } from './format'
import { hint } from './Hint'
import { Lines } from './Lines'
import { Tool } from './Toolbar'

/** One mod of a collection as a line of its table. */
export type ModLine = {
  key: number
  name: string
  version: string
  bytes?: number | null
  /** What there is of it here. */
  word: string
  /** What the person has to do or can know about it. */
  why?: string
  /** How `word` looks. Most lines are `muted`, so that the others are seen. */
  tone: 'warn' | 'bad' | 'muted' | ''
  step?: { label: string; title?: string; off?: string; go: () => void }
  menu?: (e: MouseEvent<HTMLElement>) => void
}
/** The mods of a collection: a search, a few filters and a table. */
export function ModTable({
  label,
  column,
  tabs,
  none = 'No mods.',
  children,
}: {
  label: string
  /** The head of the column with `word`. */
  column: string
  /** The first one has all mods. The others are only there if they have some. */
  tabs: [string, ModLine[]][]
  /** Stands there without any mods. */
  none?: string
  /** Stands behind the filters. */
  children?: ReactNode
}) {
  const [picked, setPicked] = useState('')
  const [text, setText] = useState('')
  const shown = tabs.filter(([, lines], i) => !i || lines.length)
  const [view, all] = shown.find(([name]) => name === picked) ?? shown[0]
  const wanted = text.trim().toLowerCase()
  const lines = wanted ? all.filter(({ name }) => name.toLowerCase().includes(wanted)) : all
  const heights = useMemo(() => Array<number>(lines.length).fill(32), [lines.length])
  return (
    <>
      <div className="at-tools at-logbar" role="toolbar" aria-label={label}>
        <div>
          <input
            className="t-small"
            type="search"
            placeholder="Search"
            aria-label="Search this collection"
            spellCheck={false}
            value={text}
            onChange={(e) => setText(e.currentTarget.value)}
          />
          {shown.map(([name, lines]) => (
            <Tool key={name} pressed={name === view} onClick={() => setPicked(name)}>
              {name} <b>{lines.length.toLocaleString('en-US')}</b>
            </Tool>
          ))}
          {children}
        </div>
      </div>
      <div
        className="at-sheet table at-mods at-colmods"
        role="table"
        aria-label="Mods"
        aria-rowcount={lines.length + 1}
      >
        <div role="row" className="at-mod-head t-small">
          {['Name', 'Version', 'Size', column].map((name) => (
            <span key={name} role="columnheader">
              {name}
            </span>
          ))}
          <span role="columnheader" aria-label="Change" />
        </div>
        <Lines heights={heights}>
          {(at, placed) => {
            const { key, name, version, bytes: size, word, why, tone, step, menu } = lines[at]
            return (
              <div
                key={key}
                role="row"
                className="at-mod"
                aria-rowindex={at + 2}
                onContextMenu={menu}
                {...placed}
              >
                <span role="cell" className="name t-strong">
                  {menu ? (
                    <button aria-haspopup="menu" data-hint={name} onClick={menu}>
                      {name}
                    </button>
                  ) : (
                    <span data-hint={name}>{name}</span>
                  )}
                </span>
                <span role="cell" className="t-small muted" data-hint={version}>
                  {version}
                </span>
                <span role="cell" className="t-small muted">
                  {size ? bytes(size) : ''}
                </span>
                <span
                  role="cell"
                  className="t-small"
                  data-hint={why && [word, why].filter(Boolean).join('. ')}
                >
                  {word && <span className={tone}>{word}</span>}
                  {why && <span className="muted">{why}</span>}
                </span>
                <span role="cell">
                  {step && (
                    <button
                      className="at-use t-small"
                      aria-label={`${step.label} ${name}`}
                      disabled={!!step.off}
                      {...hint(step.off ?? step.title)}
                      onClick={step.go}
                    >
                      {step.label}
                    </button>
                  )}
                </span>
              </div>
            )
          }}
        </Lines>
        {!lines.length && <p className="none t-small">{wanted ? 'No mods match.' : none}</p>}
      </div>
    </>
  )
}

/** The mods of a revision that is not in the library, with the optional ones at the end. */
export const listed = (mods: SetMod[], has: (mod: SetMod) => boolean, word = '') =>
  mods
    .map((mod, key) => {
      const { name, version, optional, modId } = mod
      const here = has(mod)
      return {
        ...{ key, name, version, optional, here, tone: 'muted' as const },
        word: here ? 'In library' : optional ? 'Optional' : word,
        why: modId === null ? 'Not on Nexus Mods' : undefined,
      }
    })
    .sort((a, b) => Number(a.optional) - Number(b.optional))
