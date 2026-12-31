/**
 * A button that waits for its own work is locked meanwhile, and then the browser takes the focus
 * from it without any event. This gives it back once the button can be pressed again.
 */
export function keepFocus() {
  let last: Element | null = null
  const came = (e: FocusEvent) => {
    last = e.target as Element
  }
  // Somebody who leaves it, or presses something else meanwhile, stays there.
  const went = (e: Event) => {
    if (e.type === 'focusout' || !last?.contains(e.target as Node)) last = null
  }
  const watch = new MutationObserver(() => {
    if (document.activeElement !== document.body) return
    if (last instanceof HTMLElement && !last.matches(':disabled'))
      last.focus({ preventScroll: true })
  })
  document.addEventListener('focusin', came)
  document.addEventListener('focusout', went)
  document.addEventListener('pointerdown', went, true)
  watch.observe(document.body, { subtree: true, attributeFilter: ['disabled'] })
  return () => {
    document.removeEventListener('focusin', came)
    document.removeEventListener('focusout', went)
    document.removeEventListener('pointerdown', went, true)
    watch.disconnect()
  }
}
