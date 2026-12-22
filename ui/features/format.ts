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

export function inferMetadata(filename: string): { name: string; version: string } {
  const stem = filename
    .trim()
    .replace(/\.zip$/i, '')
    .trim()
  const match = TRAILING_VERSION.exec(stem)
  return match?.[1] && match[2]
    ? { name: match[1], version: match[2] }
    : { name: stem, version: '1.0' }
}
