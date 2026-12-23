/** The syntax of every search box, for what only the page has: `|` between any, `+` between all, `!` for not. */
export function matches(filter: string, text: string): boolean {
  if (!filter) return true
  const entry = text.trim().toLowerCase()
  const holds = (term: string) => {
    // A lone ! is text
    const isNot = term.length > 1 && term.startsWith('!')
    return entry.includes(isNot ? term.slice(1).trim() : term) !== isNot
  }
  const any = filter.trim().toLowerCase().split('|')
  return any.some((all) => all.split('+').every((term) => holds(term.trim())))
}

/** The quick commands on one page of those that the filter leaves. */
export function pageOfCommands(commands: readonly string[], filter: string, size: number, page: number) {
  const found = commands
    .map((command, index) => ({ command, index, label: command.split(';')[0]! }))
    .filter(({ label }) => matches(filter, label))
  const each = Math.max(1, size)
  const pages = Math.max(1, Math.ceil(found.length / each))
  const at = Math.min(page, pages - 1)
  return { entries: found.slice(at * each, (at + 1) * each), page: at, pages }
}
