import { useState, type MouseEvent, type ReactNode } from 'react'
import { hint } from './Hint'
import { Menu, type Item, type MenuAt } from './Dialog'

/** A small flat button in the row above a list. */
export function Tool({
  children,
  className = '',
  title,
  off,
  disabled,
  pressed,
  menu,
  label,
  onClick,
}: {
  children: ReactNode
  className?: string
  title?: string
  /** Why it cannot be used. */
  off?: string
  disabled?: boolean
  pressed?: boolean
  /** It opens a menu, which is open or not. */
  menu?: boolean
  /** Said by a screen reader in place of a sign. */
  label?: string
  onClick?: (e: MouseEvent<HTMLButtonElement>) => void
}) {
  return (
    <button
      type="button"
      className={'at-tool t-small ' + className}
      {...hint(off ?? title)}
      disabled={disabled || !!off}
      aria-pressed={pressed}
      aria-haspopup={menu === undefined ? undefined : 'menu'}
      aria-expanded={menu}
      aria-label={label}
      onClick={onClick}
    >
      {children}
    </button>
  )
}

/** Where a tool opens its menu: below itself, or below More if it is in there. */
export const below = ({ currentTarget: tool }: MouseEvent<HTMLElement>): MenuAt => ({
  anchor: tool.getClientRects().length
    ? tool
    : (tool.parentElement!.querySelector<HTMLElement>('.more') ?? tool),
})

/** Opens a menu with the buttons beside it that do not fit in a small window. */
export function More() {
  const [menu, setMenu] = useState<{ at: MenuAt; items: Item[] } | null>(null)
  return (
    <>
      <button
        className="at-tool t-small more"
        aria-haspopup="menu"
        aria-expanded={!!menu}
        onClick={(e) => {
          const anchor = e.currentTarget
          const beside = [...anchor.parentElement!.querySelectorAll<HTMLButtonElement>('.at-tool')]
          const hidden = beside.filter((b) => b !== anchor && !b.getClientRects().length)
          const items = hidden.map((b) => ({
            label: b.textContent!,
            title: b.dataset.hint,
            disabled: b.disabled,
            go: () => b.click(),
          }))
          setMenu(menu ? null : { at: { anchor }, items })
        }}
      >
        More
      </button>
      {menu && <Menu at={menu.at} label="More" items={menu.items} close={() => setMenu(null)} />}
    </>
  )
}
