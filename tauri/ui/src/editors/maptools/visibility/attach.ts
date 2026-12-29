import type { PatternSite } from '../../../bindings/ed-map/placement-rules'

export function groupSites(sites: PatternSite[]) {
  const choices = new Map<string, { id: string; attach: number; variation: number; patterns: Set<number> }>()
  for (const s of sites) {
    const id = `${s.attachRow}/${s.variation}`
    const entry = choices.get(id) ?? { id, attach: s.attachRow, variation: s.variation, patterns: new Set<number>() }
    entry.patterns.add(s.pattern)
    choices.set(id, entry)
  }
  return [...choices.values()].sort((a, b) => b.patterns.size - a.patterns.size)
}
