import type { Text } from '@codemirror/state'
import { t } from '$lib/kit'
import { NO_MATCHES, type Matches, type Query } from './find'
import type { SearchAnswer, SearchRequest } from './search.worker'

/** How long an expression may look for matches, in ms. */
const LIMIT = 1000

export interface Found {
  matches: Matches
  replacements?: string[]
  /** What is wrong with the expression. Empty: it took too long. */
  problem?: string
}

/** Finds by an expression in a worker, so that a slow one holds nothing up. Only the newest question gets an answer. */
export class Expressions {
  private worker?: Worker
  /** The text the worker has. */
  private text?: Text
  private id = 0
  private timer?: ReturnType<typeof setTimeout>
  private answer?: (found: Found | null) => void

  /** Null: another question came after it. */
  find(text: Text, query: Query, replacement?: string): Promise<Found | null> {
    // The one before may take its whole second
    if (this.answer) this.end()
    return new Promise((resolve) => {
      this.answer = resolve
      const worker = (this.worker ??= this.start())
      const request: SearchRequest = { id: ++this.id, query, replacement }
      if (this.text !== text) request.text = text.toString()
      this.text = text
      worker.postMessage(request)
    })
  }

  /** Stops the worker. The next question starts another. */
  end() {
    clearTimeout(this.timer)
    this.worker?.terminate()
    this.worker = this.text = undefined
    this.give(null)
  }

  private start(): Worker {
    const worker = new Worker(new URL('./search.worker.ts', import.meta.url), { type: 'module' })
    worker.onmessage = ({ data }: MessageEvent<SearchAnswer>) => {
      if (data.id !== this.id) return
      if (data.state === 'started') {
        this.timer = setTimeout(() => this.fail(''), LIMIT)
        return
      }
      clearTimeout(this.timer)
      if (data.state === 'invalid') this.give({ matches: NO_MATCHES, problem: data.message })
      else this.give({ matches: data, replacements: data.replacements })
    }
    // One that can't be loaded gives no message
    worker.onerror = (event) => this.fail(event.message || t('CODE_Find_Failed'))
    return worker
  }

  private fail(problem: string) {
    const { answer } = this
    this.answer = undefined
    this.end()
    answer?.({ matches: NO_MATCHES, problem })
  }

  private give(found: Found | null) {
    const { answer } = this
    this.answer = undefined
    answer?.(found)
  }
}
