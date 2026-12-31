import { Component, type ReactNode } from 'react'
import { Bench } from './Bench'
import { Empty } from './Empty'

type Props = {
  children: ReactNode
  /** The page that is open. The next one gets its own try. */
  page?: string
  /** Of a window that a tool has. */
  title?: string
  close?: () => void
  /** It is there while another page shows, which it must not take away. */
  hidden?: boolean
}
const LEFT = 'What you saved is not lost, and the rest of Atrium still works.'

/** What fails to draw, such as after an odd answer of a program, leaves the rest of Atrium as it
 * is. */
export class Guard extends Component<Props, { failed: boolean; page?: string }> {
  override state = { failed: false, page: this.props.page }
  static getDerivedStateFromError() {
    return { failed: true }
  }
  static getDerivedStateFromProps({ page }: Props, state: { page?: string }) {
    return page === state.page ? null : { page, failed: false }
  }
  override render() {
    const { title, close, page, hidden, children } = this.props
    if (!this.state.failed) return children
    if (hidden) return null
    const again = (
      <button className="at-btn t-strong primary" onClick={() => this.setState({ failed: false })}>
        Try again
      </button>
    )
    if (title && close)
      return (
        <Bench
          title={title}
          close={close}
          state={'Something in this window went wrong. ' + LEFT}
          buttons={again}
        />
      )
    if (page) return <Empty text={'Something on this page went wrong. ' + LEFT}>{again}</Empty>
    return (
      <div className="at-first">
        <Empty text="Something in Atrium went wrong. What you saved is not lost.">{again}</Empty>
      </div>
    )
  }
}
