import { useId, useState, type FormEvent } from 'react'
import { BESIDE, type LaunchAction, type Tool as Program } from '../launcher'
import { Dialog } from './Dialog'
import { failure } from './failure'
import { hint } from './Hint'
import { Tool } from './Toolbar'

const NAME = 64
const COMMAND = 1000
const again = 'Not possible yet. Add the program again, then remove this one.'

/** Name and command line of a tool. */
export function ToolEdit({
  tool,
  act,
  remove,
  close,
}: {
  tool: Program
  act: (action: LaunchAction) => Promise<unknown>
  remove: () => Promise<unknown>
  close: () => void
}) {
  const id = useId()
  const [name, setName] = useState(tool.name)
  const [command, setCommand] = useState(tool.arguments)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  async function attempt(work: () => Promise<unknown>) {
    if (busy) return
    setBusy(true)
    setError('')
    try {
      // Nothing comes back from a file dialog that was cancelled.
      if ((await work()) === null) setBusy(false)
      else close()
    } catch (err) {
      setError(failure(err).message)
      setBusy(false)
    }
  }
  function submit(e: FormEvent) {
    e.preventDefault()
    if (!name.trim()) return
    void attempt(async () => {
      if (name.trim() !== tool.name) await act({ type: 'renameTool', id: tool.id, name })
      if (command.trim() !== tool.arguments)
        await act({ type: 'setArguments', id: tool.id, arguments: command })
    })
  }
  /** It is a part of Atrium, so there is nothing to choose about its program. */
  const own = !!tool.kind && tool.kind in BESIDE
  const folder = tool.path.replace(/[\\/][^\\/]*$/, '')
  return (
    <Dialog title={'Edit ' + tool.name} className="at-tooledit" locked={busy} close={close}>
      <form noValidate onSubmit={submit}>
        <div className="at-form">
          <label className="t-small" htmlFor={id}>
            Name
          </label>
          <input
            className="t-body"
            id={id}
            maxLength={NAME}
            autoComplete="off"
            spellCheck={false}
            value={name}
            onChange={(e) => setName(e.currentTarget.value)}
          />
          {!own && (
            <>
              <span className="label t-small">Program</span>
              <div className="at-pick" role="group" aria-label="Program">
                <output className="t-path">{tool.path}</output>
                <Tool off={again}>Auto-find</Tool>
                <Tool
                  off={tool.status === 'missing' ? undefined : again}
                  onClick={() => void attempt(() => act({ type: 'findTool', id: tool.id }))}
                >
                  Browse
                </Tool>
              </div>
              {tool.status === 'missing' && (
                <p className="at-fail2 t-small">
                  This program was moved or deleted. Browse for where it is now.
                </p>
              )}
              <label className="t-small" htmlFor={id + 'command'}>
                Command line
              </label>
              <div className="at-pick">
                <input
                  className="t-path"
                  id={id + 'command'}
                  maxLength={COMMAND}
                  autoComplete="off"
                  spellCheck={false}
                  placeholder="None"
                  value={command}
                  {...hint(
                    tool.suggested.includes('{backups}')
                      ? 'Atrium fills in the folders for {game}, {data}, {plugins}, {output} and {backups}'
                      : 'Atrium fills in the folders for {game}, {data}, {plugins} and {output}',
                  )}
                  onChange={(e) => setCommand(e.currentTarget.value)}
                />
                {tool.suggested && command.trim() !== tool.suggested && (
                  <Tool title={tool.suggested} onClick={() => setCommand(tool.suggested)}>
                    Use suggested
                  </Tool>
                )}
              </div>
              <span className="label t-small">Start in</span>
              <div className="at-pick" role="group" aria-label="Start in">
                <output className="t-path none">{folder}</output>
                <Tool off="Not possible yet. Tools start in their own folder.">Browse</Tool>
              </div>
            </>
          )}
        </div>
        {error && (
          <p className="at-fail2 t-small" role="alert">
            {error}
          </p>
        )}
        <footer>
          <button
            type="button"
            className="at-btn t-strong quiet"
            disabled={busy}
            {...hint('Take it off the list. The program stays on this PC.')}
            onClick={() => void attempt(remove)}
          >
            Remove
          </button>
          <button
            type="button"
            className="at-btn t-strong quiet cancel"
            disabled={busy}
            onClick={close}
          >
            Cancel
          </button>
          <button className="at-btn t-strong primary" disabled={busy || !name.trim()}>
            Save
          </button>
        </footer>
      </form>
    </Dialog>
  )
}
