import { ApiError } from './error'
import { transport, type Call } from './transport'

type Kind = 'query' | 'edit' | 'task'

const modules = import.meta.glob<Record<string, Kind>>('../../bindings/*/*.ts', { eager: true, import: 'kinds' })
const kinds: Record<string, Kind> = Object.assign({}, ...Object.values(modules))

export function kindOf(name: string): Kind | undefined {
  return kinds[name]
}

let edits: Promise<unknown> = Promise.resolve()

/**
 * Everything goes through here, which keeps the order: edits and the starts of tasks run one after another, and a query
 * waits for those issued before it.
 */
async function inOrder<T>(name: string, run: () => Promise<T>): Promise<T> {
  try {
    if (kindOf(name) === 'query') {
      await edits
      return await run()
    }
    const result = edits.then(run)
    edits = result.catch(() => {})
    return await result
  } catch (error) {
    throw ApiError.from(error)
  }
}

export function send(call: Call): Promise<unknown> {
  return inOrder(call.name, () => transport().call(call))
}

export function sendForBytes(call: Call): Promise<ArrayBuffer> {
  return inOrder(call.name, () => transport().bytes(call))
}
