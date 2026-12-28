import { startAppTask, type Task } from '$lib/api'
import type { FontSlot, Settings } from '../../bindings/sb-settings/settings'

export const fontSlots = [
  'English_Font',
  'Arabic_Font',
  'Additional_Font_1',
  'Additional_Font_2',
  'Additional_Font_3',
  'Additional_Font_4',
  'Additional_Font_5',
] as const satisfies readonly FontSlot[]

// CSS loads bundled fonts on demand. In particular, don't send 16 MiB of CJK glyphs on every startup.
function bundled(slot: FontSlot, path: string) {
  const selected = path.replaceAll('\\', '/')
  if (slot === 'English_Font' && selected === 'Assets/Fonts/RobotoMono-Light.ttf') return 'Smithbox English'
  if (slot === 'Arabic_Font' && selected === 'Assets/Fonts/Vazirmatn-Regular.ttf') return 'Smithbox Arabic'
  if (slot === 'Additional_Font_1' && selected === 'Assets/Fonts/NotoSansCJKtc-Light.otf') return 'Smithbox CJK'
}

interface Selected {
  path: string
  family?: string
  request?: Task<ArrayBuffer>
  face?: FontFace
}

function release(font: Selected) {
  if (font.face) document.fonts.delete(font.face)
  void font.request?.cancel().catch(() => {})
}

export function fontPreferences() {
  const current = new Map<FontSlot, Selected>()

  function draw() {
    const style = document.documentElement.style
    const families = fontSlots.flatMap((slot) => {
      const name = current.get(slot)?.family
      return name ? ["'" + name + "'"] : []
    })
    for (const kind of ['font', 'mono']) {
      const property = '--kit-' + kind
      if (families.length) style.setProperty(property, [...families, 'var(--kit-default-' + kind + ')'].join(', '))
      else style.removeProperty(property)
    }
  }

  async function load(slot: FontSlot, selected: Selected) {
    try {
      selected.request = startAppTask('settings/font', slot)
      const bytes = await selected.request.done
      if (current.get(slot) !== selected || !bytes.byteLength) return
      const family = 'Smithbox ' + slot
      const descriptors: FontFaceDescriptors = {}
      if (slot === 'English_Font') descriptors.unicodeRange = 'U+0020-00FF'
      if (slot === 'Arabic_Font')
        descriptors.unicodeRange = 'U+0600-06FF,U+0750-077F,U+08A0-08FF,U+FB50-FDFF,U+FE70-FEFF,U+200C-200F'
      const face = await new FontFace(family, bytes, descriptors).load()
      if (current.get(slot) !== selected) return
      document.fonts.add(face)
      selected.face = face
      selected.family = family
      draw()
    } catch (error) {
      // Unreadable files and fonts the webview cannot decode leave the system fallback in place.
      if (current.get(slot) === selected) console.warn('Skipped font', slot, error)
    } finally {
      selected.request = undefined
    }
  }

  return {
    apply(values: Partial<Settings>) {
      let changed = false
      for (const key of fontSlots) {
        const path = values[key]
        const old = current.get(key)
        if (path === undefined || path === old?.path) continue
        if (old) release(old)
        const font = { path, family: bundled(key, path) }
        current.set(key, font)
        if (path.trim() && !font.family) void load(key, font)
        changed = true
      }
      if (changed) draw()
    },
    stop() {
      current.forEach(release)
      current.clear()
      draw()
    },
  }
}
