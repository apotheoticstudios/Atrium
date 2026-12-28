export type Failure = { code?: string; message: string }

/** What the desktop answers when something fails, or any other error. */
export function failure(err: unknown): Failure {
  const { code, message } = (err ?? {}) as Partial<Failure>
  return { code, message: message || 'Atrium did not answer. Try again.' }
}
