import { execFileSync } from 'node:child_process'
import { resolve } from 'node:path'
import type { Blocker, PreviewApi, PreviewFile, Report, Summary } from '../preview'
import type { Variant } from '../types'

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
  let compare = false
  const ask = (part?: unknown) => bridge({ preview: checked, compare, part }, dir, 'library')
  return {
    inspect: async (request) => {
      checked = request
      compare = false
      return ask() as Report
    },
    compare: async (target) => {
      checked = { target, draft: null }
      compare = true
      return ask() as Report
    },
    files: async (_, query) => ask({ files: query }),
    related: async (_, variantId) => ask({ related: variantId }),
  }
}

export type Result = {
  files: PreviewFile[]
  blockers?: Omit<Blocker, 'file'>[]
  variants: Variant[]
}
/** The same for a made-up result. */
export function resultOf({ files, blockers = [], variants }: Result) {
  const labels = Object.fromEntries(variants.map((v) => [v.id, v.name + ' ' + v.version]))
  const ask = (part: unknown) => bridge({ analysis: { files, blockers, labels }, part })
  const api: Pick<PreviewApi, 'files' | 'related'> = {
    files: async (_, query) => ask({ files: query }),
    related: async (_, variantId) => ask({ related: variantId }),
  }
  return { summary: ask('summary') as Summary, api }
}
