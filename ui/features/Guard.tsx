import { Component, type ReactNode } from 'react'
import { Bench } from './Bench'

type Props = { title: string; close: () => void; children: ReactNode }
/** A window that fails, such as after an odd answer of its program, leaves the rest of Atrium as
 * it is. */
export class Guard extends Component<Props, { failed: boolean }> {
  override state = { failed: false }
  static getDerivedStateFromError() {
    return { failed: true }
  }
  override render() {
    const { title, close, children } = this.props
    if (!this.state.failed) return children
    return (
      <Bench
        title={title}
        close={close}
        state="Something in this window went wrong. What you saved is not lost, and the rest of Atrium still works."
        buttons={
          <button
            className="at-btn t-strong primary"
            onClick={() => this.setState({ failed: false })}
          >
            Try again
          </button>
        }
      />
    )
  }
}
