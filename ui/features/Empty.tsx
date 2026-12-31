import type { ReactNode } from 'react'

/** A screen with nothing in it: one line, and the way on. */
export function Empty({
  text,
  late,
  children,
}: {
  text: string
  /** Something is on its way, so only say it when that takes longer. */
  late?: boolean
  children?: ReactNode
}) {
  return (
    <div className={'at-zero' + (late ? ' at-late' : '')}>
      <div className="at-off">
        <p className="t-body">{text}</p>
        {children && <div className="row">{children}</div>}
      </div>
    </div>
  )
}
