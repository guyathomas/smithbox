/** Runs expressions beside the page, because one that takes for ever can only be ended from outside. */
import { findRegex, type Query } from './find'

export interface SearchRequest {
  id: number
  /** Left out: the same as last time. */
  text?: string
  query: Query
  replacement?: string
}

export type SearchAnswer = { id: number } &
  /** The time counts from here, not from when the worker was made. */
  (
    | { state: 'started' }
    | { state: 'done'; from: Uint32Array; to: Uint32Array; replacements: string[] }
    | { state: 'invalid'; message: string }
  )

let text = ''
const answer = (message: SearchAnswer) => postMessage(message)

onmessage = ({ data }: MessageEvent<SearchRequest>) => {
  const { id, query, replacement } = data
  text = data.text ?? text
  answer({ id, state: 'started' })
  try {
    const { from, to, replacements } = findRegex(text, query, replacement)
    answer({ id, state: 'done', from: Uint32Array.from(from), to: Uint32Array.from(to), replacements })
  } catch (error) {
    answer({ id, state: 'invalid', message: (error as Error).message })
  }
}
