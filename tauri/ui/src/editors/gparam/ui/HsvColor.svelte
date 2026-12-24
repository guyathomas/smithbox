<!-- A colour whose numbers are hue, saturation and value. The parts of the value in Rust are red, green, blue and alpha. -->
<script lang="ts">
  import { ColorField, fromHsv, NumberField, toHsv, type Color } from '$lib/kit'
  import type { PartProps, Place } from '$lib/props'

  let { row, cell, place, edit, live, cancel }: PartProps = $props()

  type ColorPlace = Place & { start: string[] }

  const at = $derived({ ...place, start: cell.text } as ColorPlace)
  const color = $derived.by((): Color => {
    const [r = 0, g = 0, b = 0, a = 1] = cell.text.map(Number)
    return { r, g, b, a }
  })
  const hsv = $derived(toHsv(color))
  const labels = ['H', 'S', 'V', 'A'] as const
  /** The hue from 0 to 360, the others from 0 to 1. */
  const shown = $derived([hsv.h, hsv.s, hsv.v, color.a].map((part, at) => String(Number(part.toFixed(at ? 4 : 2)))))

  const print = (part: number) => String(Number(part.toFixed(6)))
  /** A part that stays isn't sent, or it would be rounded. */
  const texts = ({ r, g, b, a }: Color, start: string[]) =>
    [r, g, b, a].map((part, at) => (print(part) === print(Number(start[at])) ? null : print(part)))

  async function type(part: number, text: string, place: ColorPlace) {
    const number = Number(text.trim().replace(',', '.'))
    // Rust says what is wrong with it
    if (!text.trim() || !Number.isFinite(number)) return edit([text, null, null, null], place)
    const [r = 0, g = 0, b = 0, a = 1] = place.start.map(Number)
    if (part === 3) return edit([null, null, null, print(number)], place)
    const now = toHsv({ r, g, b, a })
    const next = [now.h, now.s, now.v].map((old, at) => (at === part ? number : old))
    const [h = 0, s = 0, v = 0] = next
    return edit(
      texts(fromHsv({ h: ((h % 360) + 360) % 360, s: Math.max(0, Math.min(s, 1)), v }, a), place.start),
      place,
    )
  }
</script>

<span class="parts">
  <ColorField
    value={color}
    alpha
    target={at}
    label={row.label}
    oncommit={(color, place) => edit(texts(color, place.start), place)}
    onlive={(color, place) => live(texts(color, place.start), place)}
    oncancel={(place) => void cancel(place)}
  />
  {#each labels as label, part (label)}
    <label>
      <span>{label}</span>
      <NumberField
        value={shown[part] ?? ''}
        target={at}
        label="{row.label} {label}"
        oncommit={(text, place) => type(part, text, place)}
      />
    </label>
  {/each}
</span>

<style>
  .parts {
    display: flex;
    flex: 1;
    gap: 0.3rem;
    min-width: 0;
  }

  label {
    display: flex;
    flex: 1 1 3rem;
    gap: 0.2rem;
    min-width: 0;
  }

  label span {
    flex: none;
    line-height: var(--kit-control);
    color: var(--kit-muted);
    font-size: var(--kit-small);
  }
</style>
