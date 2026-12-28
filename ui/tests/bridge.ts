import { execFileSync } from 'node:child_process'
import { resolve } from 'node:path'
import type { PreviewApi, Report } from '../preview'

/** Asks the real storage code. Every call reopens the library, as a restart would. */
export function bridge(request: unknown, ...args: string[]) {
  const binary = process.platform === 'win32' ? 'bridge.exe' : 'bridge'
  const out = execFileSync(resolve('target/debug/examples', binary), args, {
    encoding: 'utf8',
    input: JSON.stringify(request),
  })
  const result = JSON.parse(out)
  if (result.Err) throw result.Err
  return result.Ok
}

/** Checks a library in `dir`. The desktop keeps the result, but here each question repeats it. */
export function previewOf(dir: string): PreviewApi {
  let checked: Parameters<PreviewApi['inspect']>[0]
  const ask = (part?: unknown) => bridge({ preview: checked, part }, dir, 'library')
  return {
    inspect: async (request) => {
      checked = request
      return ask() as Report
    },
    files: async (_, query, archives) => ask(archives ? { archives: query } : { files: query }),
    archives: async () => ask({ archives: null }),
    // The bridge has no plugins, and the mods in these tests have none either.
    plugins: async () => [],
  }
}
