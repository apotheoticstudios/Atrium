/** Goes through all pages and the four windows of the tools, and says what somebody could not read or use: buttons
 * without a name or outside the window, text that is cut off without a hint, squeezed or touches another one, and text
 * with too little contrast. It runs in the window, in the size that it has. */
export async function check({ press, sleep, wait, front }) {
  /** `rgb(1, 2, 3)` or `color(srgb 0.1 0.2 0.3 / 0.5)`, which are all that WebKit and WebView2 give for our colours. */
  function colour(text) {
    const [r, g, b, a = 1] = text.match(/[\d.e-]+(?=[\s,/)])/g).map(Number)
    if (text.startsWith('rgb')) return [r, g, b, a]
    if (text.startsWith('color(srgb ')) return [r * 255, g * 255, b * 255, a]
    throw new Error('A colour that this does not know: ' + text)
  }
  const over = (top, under) => [0, 1, 2].map((i) => top[i] * top[3] + under[i] * (1 - top[3]))
  function behind(element) {
    const all = []
    for (let one = element; one && all.at(-1)?.[3] !== 1; one = one.parentElement)
      all.push(colour(getComputedStyle(one).backgroundColor))
    return all.reduceRight((under, top) => over(top, under), [0, 0, 0])
  }
  // https://www.w3.org/TR/WCAG22/#dfn-relative-luminance
  function light(rgb) {
    const [r, g, b] = rgb.map((v) =>
      v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4,
    )
    return 0.2126 * r + 0.7152 * g + 0.0722 * b
  }
  function contrast(ink, ground) {
    const [more, less] = [light(over(ink, ground)), light(ground)].sort((a, b) => b - a)
    return (more + 0.05) / (less + 0.05)
  }
  const isSeen = (e) =>
    e.checkVisibility({ opacityProperty: true, visibilityProperty: true }) &&
    e.getBoundingClientRect().width > 1

  function faults(root) {
    const found = []
    for (const e of root.querySelectorAll('button, a, input, select, [role=slider]')) {
      const names = [e.ariaLabel, e.getAttribute('aria-labelledby'), e.textContent.trim()]
      if (isSeen(e) && ![...names, e.labels?.[0]?.textContent].some(Boolean))
        found.push('No name: ' + e.outerHTML.slice(0, 110))
      const { left, right } = e.getBoundingClientRect()
      if (isSeen(e) && (left < -1 || right > innerWidth + 1))
        found.push('Outside the window: ' + (names.find(Boolean) ?? e.outerHTML.slice(0, 110)))
    }
    const texts = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
    const place = document.createRange()
    /** The end of the text before. */
    let last
    while (texts.nextNode()) {
      const { data } = texts.currentNode
      const text = data.trim()
      const e = texts.currentNode.parentElement
      if (!text || !isSeen(e) || e.closest('svg, script, style')) continue
      place.selectNodeContents(texts.currentNode)
      const [first] = place.getClientRects()
      // A long name can have a place to break within a word.
      const isOneWord = texts.currentNode.previousSibling?.nodeName === 'WBR'
      const isBeside = !isOneWord && last && first && Math.abs(first.left - last.right) < 2
      if (isBeside && Math.abs(first.bottom - last.bottom) < 6 && /^\w/.test(data))
        found.push(`Touches the text before it: “${last.text.slice(-20)}${text.slice(0, 20)}”`)
      last = /[\w.,]$/.test(data) && [...place.getClientRects()].at(-1)
      if (last) last = { text, right: last.right, bottom: last.bottom }
      const what = `“${text.slice(0, 60)}” .${e.className}`
      const { color, overflow } = getComputedStyle(e)
      const strong = contrast(colour(color), behind(e))
      // What is off may be weak.
      if (strong < 4.5 && !e.closest(':disabled, [aria-disabled=true]'))
        found.push(`Contrast ${strong.toFixed(1)}: ${what}`)
      // The browser leaves rows out of sight as they were, so their sizes can be old.
      if (!e.checkVisibility({ contentVisibilityAuto: true })) continue
      const { width } = e.getBoundingClientRect()
      if (width < 20 && text.length > 4 && !e.closest('.sr')) found.push('Squeezed: ' + what)
      const isCut = overflow !== 'visible' && e.scrollWidth > e.clientWidth + 1
      if (isCut && !e.closest('[data-hint], [title]')) found.push('Cut off: ' + what)
    }
    if (document.documentElement.scrollWidth > innerWidth) found.push('Wider than the window')
    return found
  }

  const said = []
  const look = (where, root) =>
    said.push(...new Set(faults(root).map((fault) => `${where}: ${fault}`)))
  const shut = async () => {
    const all = [...front().querySelectorAll('button')]
    all
      .filter((b) => b.innerText === 'Close')
      .at(-1)
      ?.click()
    document.querySelector('.at-note [aria-label=Close]')?.click()
    await sleep(500)
  }
  await shut()
  let pages = 0
  for (const link of document.querySelectorAll('nav a')) {
    link.click()
    await sleep(900)
    look(link.innerText.split('\n')[0], document.body)
    pages++
  }
  for (const tool of ['NPC clothing', 'NPC looks', 'Outfit builder', 'Mod settings']) {
    await press('Tools', 'nav')
    await press('Run ' + tool)
    // While others compile, a window can take half a minute.
    await wait(tool, () => front().querySelector('.at-librail .ln'), 90)
    await sleep(1500)
    // shortcut: the first 40 lines, since the large world has 300 mods that look alike.
    const names = [...front().querySelectorAll('.at-librail .ln')].filter(isSeen).slice(0, 40)
    for (const name of names) {
      if (name.isConnected) name.click()
      await sleep(500)
      look(`${tool}, ${name.innerText.split('\n')[0]}`, front())
      pages++
    }
    await shut()
  }
  return [...new Set(said), `${pages} pages, ${said.length} faults`].join('\n')
}
