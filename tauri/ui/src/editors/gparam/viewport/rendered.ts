/** Keys match the renderer exactly. Localized labels and list order can change. */
export function readKeys(fields: [string, string][], group?: string) {
  if (group === undefined) return new Set(fields.map(([key]) => key))
  return new Set(fields.filter(([key]) => key === group).map(([, field]) => field))
}

export function partTip(description: string | undefined, rendered: string | undefined) {
  const text = [description, rendered].filter(Boolean).join('\n\n')
  return text ? { text, wide: true } : undefined
}
