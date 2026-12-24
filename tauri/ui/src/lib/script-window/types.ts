export interface ScriptProblem {
  /** From 0, as `column`, which counts UTF-16 units. */
  line: number
  column: number
  message: string
}

/** A file as a script. */
export interface ScriptText {
  file: number
  name: string
  /** Of the document. */
  version: number
  text: string
  /** Why the script doesn't give this very file back, so that it is only to be read. */
  inexact: string | null
  warnings: readonly ScriptProblem[]
}

/** What was typed over a script. */
export interface ScriptEdit {
  file: number
  text: string
  /** Of the document, when it was typed. */
  version: number
  /** It was typed over the script that was applied just before, too. */
  follows: boolean
}

export interface AppliedScript {
  state: 'Applied' | 'Unchanged' | 'Refused'
  /** Of the document, afterwards. */
  version: number
  problem: ScriptProblem | null
}
