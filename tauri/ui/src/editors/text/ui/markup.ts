/** The markup in the texts of the games: `<font color="#FF0000">...</font>`, `<?keyicon@31?>` (`TextMarkupPreview.cs`). */
import { t } from '$lib/kit'

const tags = /<[^<>]*>/g
const fontOpen = /^<\s*font\b/i
const fontClose = /^<\s*\/\s*font\s*>$/i
const fontColor = /^<\s*font\b[^>]*\bcolou?r\s*=\s*["']?#?([0-9a-f]{6})/i

export interface Piece {
  text: string
  /** A tag is shown dimmed. */
  isTag: boolean
  /** Undefined: that of all text. */
  color?: string
}

/** The text in pieces of one colour. */
export function pieces(text: string): Piece[] {
  const found: Piece[] = []
  const colors: string[] = []
  let position = 0
  const plain = (end: number) => {
    if (end > position) found.push({ text: text.slice(position, end), isTag: false, color: colors.at(-1) })
  }
  for (const { 0: tag, index } of text.matchAll(tags)) {
    plain(index)
    found.push({ text: tag, isTag: true })
    const color = fontColor.exec(tag)
    if (color) colors.push(`#${color[1]}`)
    else if (fontClose.test(tag)) colors.pop()
    position = index + tag.length
  }
  plain(text.length)
  return found
}

/** What is wrong with the tags. Unknown ones are fine, as each game has others. */
export function warnings(text: string): string[] {
  if (!text.includes('<')) return []
  const all = text.match(tags) ?? []
  let open = 0
  let stray = 0
  for (const tag of all) {
    if (fontOpen.test(tag)) open++
    else if (fontClose.test(tag)) open ? open-- : stray++
  }
  // A whole tag has exactly one
  const unclosed = text.split('<').length - 1 - all.length
  return [
    ...(open ? [t('TEXT_Markup_Warning_Unclosed_Font', open)] : []),
    ...(stray ? [t('TEXT_Markup_Warning_Stray_Font_Close', stray)] : []),
    ...(unclosed ? [t('TEXT_Markup_Warning_Unclosed_Tag', unclosed)] : []),
  ]
}
