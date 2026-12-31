import { useEffect, useLayoutEffect, useRef, useState } from 'react'

/** Says more about a control, to everyone. Text that is only cut off needs just `data-hint`. */
export const hint = (text: string | undefined) => ({ 'data-hint': text, 'aria-description': text })

const NAME = 'at-hint'
const near = (target: EventTarget | null) =>
  target instanceof Element ? target.closest<HTMLElement>('[data-hint]') : null
/** Text that is there in full already needs no hint. */
const useful = (el: HTMLElement) => {
  const text = el.dataset.hint
  const cut = el.scrollWidth > el.clientWidth || el.scrollHeight > el.clientHeight + 2
  return !!text && (cut || text !== el.textContent?.trim())
}
/** Lets a path break after its slashes. */
const breaks = (text = '') => text.replace(/[\\/](?=\S)/g, '$&\u200b')

/**
 * Shows every `data-hint`, in place of the slow tooltips of the system. The style sheet starts an
 * animation on whatever the pointer rests on, and that event works on disabled buttons too, which
 * get none from the pointer.
 */
export function Hints() {
  const [of, setOf] = useState<HTMLElement | null>(null)
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    let pointed = false
    const hide = () => setOf(null)
    const start = (e: AnimationEvent) => {
      const el = e.animationName === NAME && near(e.target)
      if (!el || !useful(el)) return
      pointed = true
      // Something inside of it can say more already.
      setOf((now) => (now && now !== el && el.contains(now) ? now : el))
    }
    const move = () => pointed && setOf((now) => (now?.matches(':hover') ? now : null))
    const focus = (e: FocusEvent) => {
      const el = near(e.target)
      if (!el || el !== e.target || !el.matches(':focus-visible') || !useful(el)) return
      pointed = false
      setOf(el)
    }
    const key = (e: KeyboardEvent) => e.key === 'Escape' && hide()
    const root = document.documentElement
    document.addEventListener('animationstart', start)
    document.addEventListener('pointermove', move)
    root.addEventListener('pointerleave', move)
    document.addEventListener('focusin', focus)
    document.addEventListener('focusout', hide)
    document.addEventListener('pointerdown', hide, true)
    document.addEventListener('scroll', hide, true)
    window.addEventListener('resize', hide)
    // A menu or a dialog keeps this key to itself.
    document.addEventListener('keydown', key, true)
    return () => {
      document.removeEventListener('animationstart', start)
      document.removeEventListener('pointermove', move)
      root.removeEventListener('pointerleave', move)
      document.removeEventListener('focusin', focus)
      document.removeEventListener('focusout', hide)
      document.removeEventListener('pointerdown', hide, true)
      document.removeEventListener('scroll', hide, true)
      window.removeEventListener('resize', hide)
      document.removeEventListener('keydown', key, true)
    }
  }, [])
  // What it was about can go away or change while it shows.
  useEffect(() => {
    if (!of) return
    const watch = new MutationObserver(() => {
      const text = breaks(of.dataset.hint)
      if (!of.isConnected || !useful(of)) setOf(null)
      // Setting the same text again would call this again, forever.
      else if (box.current && box.current.textContent !== text) box.current.textContent = text
    })
    watch.observe(document.body, { childList: true, subtree: true, attributeFilter: ['data-hint'] })
    return () => watch.disconnect()
  }, [of])
  useLayoutEffect(() => {
    const el = box.current
    if (!of || !el) return
    // The press that brought the focus here can also have taken the hint away.
    if (!of.dataset.hint) return setOf(null)
    el.textContent = breaks(of.dataset.hint)
    // Above dialogs, and never cut off by a list.
    el.showPopover?.()
    const at = of.getBoundingClientRect()
    // Below a line of a list at the left, it would hide the next one.
    const beside = of.matches('.at-lograil .ln')
    const under = at.width < 60 ? at.left + (at.width - el.offsetWidth) / 2 : at.left
    const left = beside ? at.right + 6 : under
    const below = beside ? at.top : at.bottom + 6
    const top = below + el.offsetHeight <= innerHeight - 8 ? below : at.top - el.offsetHeight - 6
    el.style.left = Math.max(8, Math.min(left, innerWidth - el.offsetWidth - 8)) + 'px'
    el.style.top = Math.max(8, top) + 'px'
  }, [of])
  return of && <div ref={box} className="at-hint t-small" popover="manual" aria-hidden="true" />
}
