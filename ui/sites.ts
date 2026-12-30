import { useKept } from './kept'

/** A website that the user added. */
export type Site = {
  /** Without "www.". Its subdomains belong to it too. */
  host: string
  name: string
}
export type SiteAction =
  | { type: 'status' | 'signOut' }
  /** Brings Atrium to the front if the window of a site is there. */
  | { type: 'front' }
  /** Opens the window of a site, or brings it to the front. */
  | { type: 'open'; host: string; page?: string }
  /** Opens the page of a file on Nexus Mods, where a free account begins its download. */
  | { type: 'file'; modId: number; fileId: number }
  /** No page of a file is needed any more. */
  | { type: 'done' }
/** Says whether these windows saved anything, such as a sign-in. */
export type SitesApi = (action: SiteAction) => Promise<{ used: boolean }>

const bare = (host: string) => host.replace(/^www\.(?=.+\.)/, '')
/** Names that are only ever in the network at home. */
const LOCAL = /\.(local|localhost|internal|lan|home\.arpa)$/
/** The host of what somebody typed, if it is the address of a website. */
export function hostOf(text: string): string | undefined {
  const rest = text.trim().replace(/^https?:\/\//i, '')
  try {
    const { hostname, username, password, port } = new URL('https://' + rest)
    const host = bare(hostname)
    // The end is never a number, which an IP address has there.
    const good = /^([a-z\d-]+\.)+[a-z][a-z\d-]*$/.test(host) && !LOCAL.test(host)
    return good && !username && !password && !port ? host : undefined
  } catch {
    return undefined
  }
}

/** The page that somebody else links to, always encrypted, if the user could add its site. */
export function linkOf(text: string): { host: string; page: string } | undefined {
  const host = hostOf(text)
  return host === undefined
    ? undefined
    : { host, page: 'https://' + text.trim().replace(/^https?:\/\//i, '') }
}

export type Sites = ReturnType<typeof useSites>

/** The sites that the user added, and their windows. */
export function useSites(api: SitesApi | undefined, fail: (err: unknown) => void) {
  const [list, setList] = useKept<Site[]>('sites', [])
  const open = async (host: string, page?: string) => {
    try {
      await api!({ type: 'open', host, page })
    } catch (err) {
      fail(err)
    }
  }
  return {
    api,
    list,
    setList,
    open,
    /** Opens the page that a mod came from, also after its site was removed. */
    openPage(page: string) {
      const host = bare(new URL(page).hostname)
      const own = list.find((site) => host === site.host || host.endsWith('.' + site.host))
      return open(own?.host ?? host, page)
    },
  }
}
