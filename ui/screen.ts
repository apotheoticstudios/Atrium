import { read } from './kept'

/** Width and height in real pixels. */
export type Size = [width: number, height: number]
/** The choice in Settings. An own size stays there when another one is chosen. */
export type Resolution = { way: 'leave' | 'monitor' | 'own'; own?: Size }
/** What a start of Skyrim gets. The library reads the monitor itself, right before it. */
export type Screen = 'monitor' | { own: Size }

const LEAST: Size = [640, 480]
/** DirectX 11 cannot draw more. */
const MOST = 16384
export const NO_SIZE = `Type whole numbers: ${LEAST[0]} to ${MOST} wide and ${LEAST[1]} to ${MOST} high.`
/** Nothing if this is no size for Skyrim. */
export function sizeOf(width: string, height: string): Size | undefined {
  const [w, h] = [width, height].map((text) => (/^\d+$/.test(text) ? Number(text) : 0))
  return w >= LEAST[0] && h >= LEAST[1] && Math.max(w, h) <= MOST ? [w, h] : undefined
}
/** Nothing leaves Skyrim in the size that it has. */
export function screen(): Screen | undefined {
  const { way, own } = read<Resolution>('resolution', { way: 'leave' })
  if (way === 'monitor') return way
  return way === 'own' && own ? { own } : undefined
}
