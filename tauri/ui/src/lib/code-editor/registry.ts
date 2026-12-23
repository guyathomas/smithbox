/** The script editors that are on the page. */
import type { CommitResult } from './types'

interface Mounted {
  key(): string
  pending(): boolean
  refused(): string | undefined
  flush(): Promise<CommitResult> | undefined
}

const mounted = new Set<Mounted>()

export function register(editor: Mounted): () => void {
  mounted.add(editor)
  return () => mounted.delete(editor)
}

/**
 * Applies what is typed in every `CodeEditor`, also what was refused before, or only in those whose key fits. The API is called
 * before this returns, so that a command after it finds the edits applied. The keyboard stays where it is.
 */
export function flushCodeEditors(match: (key: string) => boolean = () => true): Promise<CommitResult[]> {
  const sent = [...mounted].filter((editor) => match(editor.key())).map((editor) => editor.flush())
  return Promise.all(sent.filter((result) => result !== undefined))
}

/** Text that only the page has, for `defineDrafts`: typed and not sent yet, on its way, or refused with this message. */
export const pendingCodeEdits = (): { key: string; refused?: string }[] =>
  [...mounted].filter((editor) => editor.pending()).map((editor) => ({ key: editor.key(), refused: editor.refused() }))
