export type Failure = { code?: string; message: string }

/** What the desktop answers when something fails, or any other error. */
export function failure(err: unknown): Failure {
  // The words of a TypeError and the like are for programmers.
  if (err instanceof Error && err.constructor !== Error)
    return { message: 'Something in Atrium went wrong. Try again.' }
  const { code, message } = (err ?? {}) as Partial<Failure>
  return { code, message: message || 'Atrium did not answer. Try again.' }
}
