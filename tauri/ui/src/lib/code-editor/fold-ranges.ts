/** Which lines start a fold, and what it hides (CodeFolding.cs). Lines count from 0. */
import type { EditorState, Text } from '@codemirror/state'
import { viewOf } from './text'
import { tokensOf } from './tokens'

export class FoldRanges {
  private readonly doc: Text
  private readonly tabSize: number
  /** From the language. Null: its blocks don't balance. Undefined: it has no rule of its own. */
  private readonly regions: ReadonlyMap<number, number> | null | undefined
  private readonly indents: (number | undefined)[] = []

  constructor(state: EditorState) {
    this.doc = state.doc
    this.tabSize = state.tabSize
    const tokens = state.field(tokensOf)
    this.regions = tokens.language?.folds?.(viewOf(state.doc), (line) => tokens.of(line))
  }

  /** The language has a rule, but can't tell right now. Folds that exist are kept as they are until it can. */
  get unsure() {
    return this.regions === null
  }

  /** In columns of the screen. Null for a blank line. */
  indentOf(line: number): number | null {
    let known = this.indents[line]
    if (known === undefined) {
      const text = this.doc.line(line + 1).text
      known = 0
      let at = 0
      for (; at < text.length; at++) {
        if (text[at] === ' ') known++
        else if (text[at] === '\t') known += this.tabSize - (known % this.tabSize)
        else break
      }
      if (at === text.length) known = -1
      this.indents[line] = known
    }
    return known < 0 ? null : known
  }

  canFold(line: number): boolean {
    if (this.regions) return this.regions.has(line)
    const own = this.indentOf(line)
    if (own === null) return false
    for (let next = line + 1; next < this.doc.lines; next++) {
      const indent = this.indentOf(next)
      if (indent !== null) return indent > own
    }
    return false
  }

  /** The last line a fold hides. Null when none starts here. */
  endOf(line: number): number | null {
    if (this.regions) return this.regions.get(line) ?? null
    const own = this.indentOf(line)
    if (own === null) return null
    let end: number | null = null
    for (let next = line + 1; next < this.doc.lines; next++) {
      const indent = this.indentOf(next)
      if (indent === null) continue
      if (indent <= own) break
      end = next
    }
    return end
  }

  /** The innermost fold that holds a line, which may be the one it starts. */
  headerFor(line: number): number | null {
    if (this.regions) return this.innermost(line, Infinity)
    if (this.canFold(line)) return line
    // A blank line belongs to the next one that isn't
    let indent = this.indentOf(line)
    for (let next = line + 1; indent === null && next < this.doc.lines; next++) indent = this.indentOf(next)
    if (!indent) return null
    const header = this.above(line, indent)
    return header !== null && (this.endOf(header) ?? -1) >= line ? header : null
  }

  /** The fold around the one that starts at a line. */
  around(header: number): number | null {
    if (this.regions) return this.innermost(header, header)
    const indent = this.indentOf(header)
    return indent ? this.above(header, indent) : null
  }

  /**
   * Every line that isn't blank with its path: the texts of the lines it is inside of, and its own. The same path may come
   * again, so they are counted. By this a fold is found again in a text that was written anew.
   */
  *paths(): Generator<{ line: number; path: string }> {
    const stack: { indent: number; path: string }[] = []
    const counts = new Map<string, number>()
    for (let line = 0; line < this.doc.lines; line++) {
      const indent = this.indentOf(line)
      if (indent === null) continue
      while (stack.length && stack.at(-1)!.indent >= indent) stack.pop()
      const path = `${stack.at(-1)?.path ?? ''}\n${this.doc.line(line + 1).text}`
      stack.push({ indent, path })
      const count = counts.get(path) ?? 0
      counts.set(path, count + 1)
      yield { line, path: `${count}${path}` }
    }
  }

  private above(line: number, indent: number): number | null {
    for (let at = line - 1; at >= 0; at--) {
      const own = this.indentOf(at)
      if (own !== null && own < indent) return at
    }
    return null
  }

  private innermost(line: number, before: number): number | null {
    let best = -1
    for (const [header, end] of this.regions!) {
      if (header <= line && header < before && end >= line && header > best) best = header
    }
    return best < 0 ? null : best
  }
}
