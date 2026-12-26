const UNITS = ['B', 'KiB', 'MiB', 'GiB', 'TiB']

export function bytes(n: number): string {
  if (!Number.isFinite(n) || n <= 0) return '0 B'
  let unit = 0
  // 1023.95 and up would display as "1024.0", so move to the next unit first.
  while (n >= 1023.95 && unit < UNITS.length - 1) {
    n /= 1024
    unit += 1
  }
  return `${unit === 0 ? Math.round(n) : n.toFixed(1)} ${UNITS[unit]}`
}

// A bare trailing number may be a year or part of the title, so it needs a "v" prefix or a dot.
const TRAILING_VERSION = /^(.*[^\s_-])[\s_-]+(?:v|(?=\d+\.\d))(\d+(?:\.\d+)*)$/i
// Nexus Mods adds the mod ID, the version with dashes for dots, and the upload time.
const NEXUS = /^(.+?)-\d+-v?(\d[\w.]*(?:-[\w.]+)*)-\d{10}$/i
// The library counts code points and refuses longer values.
const clamp = (text: string, length: number) => [...text].slice(0, length).join('').trim()

export function inferMetadata(filename: string): { name: string; version: string } {
  const stem = filename
    .trim()
    .replace(/\.zip$/i, '')
    .trim()
  // Browsers number a repeated download, as in "Oak 1.2 (1)".
  const download = stem.replace(/ ?\(\d+\)$/, '')
  const [, name = stem, version = '1.0'] =
    NEXUS.exec(download) ?? TRAILING_VERSION.exec(download) ?? []
  return { name: clamp(name, 64), version: clamp(version.replaceAll('-', '.'), 40) }
}
