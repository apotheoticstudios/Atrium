let last: Promise<unknown> = Promise.resolve()

// The desktop rejects a library call while another one runs, so send them one at a time.
export function queued<T>(call: () => Promise<T>): Promise<T> {
  const next = last.then(call)
  last = next.catch(() => {})
  return next
}

/** For short calls that cannot wait for the library. Only the calls after them wait. */
export function ahead<T>(call: () => Promise<T>): Promise<T> {
  const own = call()
  last = Promise.allSettled([last, own])
  return own
}
