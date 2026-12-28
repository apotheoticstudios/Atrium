const UNITS = ['B', 'KB', 'MB', 'GB', 'TB']

/** Counts in steps of 1,024, as Windows does. */
export function bytes(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return '0 B'
  let unit = 0
  // 999.5 and up would display as "1000", so move to the next unit first.
  while (n >= 999.5 && unit < UNITS.length - 1) {
    n /= 1024
    unit += 1
  }
  return `${unit > 1 && n < 99.95 ? Number(n.toFixed(1)) : Math.round(n)} ${UNITS[unit]}`
}

// A bare trailing number may be a year or part of the title, so it needs a "v" prefix or a dot.
const TRAILING_VERSION = /^(.*[^\s_-])[\s_-]+(?:v|(?=\d+\.\d))(\d+(?:\.\d+)*)$/i
// Nexus Mods adds the mod ID, the version with dashes for dots, and the upload time.
const NEXUS = /^(.+?)-(\d+)-v?(\d[\w.]*(?:-[\w.]+)*)-\d{10}$/i
// The library counts code points and refuses longer values.
const clamp = (text: string, length: number) => [...text].slice(0, length).join('').trim()

function parts(filename: string) {
  const stem = filename
    .trim()
    .replace(/\.zip$/i, '')
    .trim()
  // Browsers number a repeated download, as in "Oak 1.2 (1)".
  const download = stem.replace(/ ?\(\d+\)$/, '')
  return { stem, download, nexus: NEXUS.exec(download) }
}

export function inferMetadata(filename: string): { name: string; version: string } {
  const { stem, download, nexus } = parts(filename)
  const [, name = stem, version = '1.0'] = nexus
    ? [nexus[0], nexus[1], nexus[3]]
    : (TRAILING_VERSION.exec(download) ?? [])
  return { name: clamp(name, 64), version: clamp(version.replaceAll('-', '.'), 40) }
}

/** The page of a mod, from the number in the name of a file that Nexus Mods sent. */
export function nexusPage(filename: string): string | undefined {
  const id = parts(filename).nexus?.[2]
  return id && 'https://www.nexusmods.com/skyrimspecialedition/mods/' + id
}
