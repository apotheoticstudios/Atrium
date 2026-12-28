import type { ReactNode } from 'react'

/** A screen with nothing in it: one line, and the way on. */
export function Empty({ text, children }: { text: string; children?: ReactNode }) {
  return (
    <div className="at-zero">
      <div className="at-off">
        <p className="t-body">{text}</p>
        {children && <div className="row">{children}</div>}
      </div>
    </div>
  )
}
