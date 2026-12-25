<!-- How the main bone turns and moves, under the keys and on their axis (`AnimationCurveView.cs`). The keys of the active layer are
     handles that are dragged up and down. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Checkbox, ContextMenu, drag, t, tooltip, type MenuItem } from '$lib/kit'
  import type { Axis } from '$lib/timeline'
  import type { AnimationCurves, CurveKey } from '../../../bindings/ed-animation/keying'
  import type { Keys } from './keys.svelte'
  import { run, short, type Animations, type AnimationSettings } from './shared.svelte'

  interface Props {
    animations: Animations
    keys: Keys
    settings: AnimationSettings
    clip: number
    axis: Axis
    /** Where the track begins, in pixels. */
    left: number
  }
  const { animations, keys, settings, clip, axis, left }: Props = $props()
  const { api, shared } = $derived(animations)

  const CHANNELS = [
    { text: 'ANIM_Curves_Turn_X', color: 'rgb(242 89 89)' },
    { text: 'ANIM_Curves_Turn_Y', color: 'rgb(102 230 102)' },
    { text: 'ANIM_Curves_Turn_Z', color: 'rgb(102 153 255)' },
    { text: 'ANIM_Curves_Move_X', color: 'rgb(255 166 140)' },
    { text: 'ANIM_Curves_Move_Y', color: 'rgb(179 255 166)' },
    { text: 'ANIM_Curves_Move_Z', color: 'rgb(166 204 255)' },
  ]

  const offset = $derived(settings.values.Interface_AnimationEditor_Curves_Offset ?? false)
  const mask = $derived(settings.values.Interface_AnimationEditor_Curves_Channels ?? 63)
  const answer = resource<AnimationCurves | null>(() => api.call('animation/curves', { clip, offset }), {
    outdated: (event) => animations.keysOutdated(event),
  })
  const curves = $derived(answer.value ?? undefined)
  const isOn = (channel: number) => (mask & (1 << channel)) !== 0

  /** What is seen, with the place of its band in percent. Turns and moves have an axis each. */
  interface Shown {
    channel: number
    values: readonly number[]
    band: Band
  }
  interface Band {
    top: number
    bottom: number
    low: number
    high: number
    digits: number
  }

  let height = $state(0)
  let held = $state.raw<{ clip: number; channel: number; frame: number; start: number; value: number; band: Band }>()
  let y = 0

  const bands = $derived.by(() => {
    const groups = [
      [0, 1, 2],
      [3, 4, 5],
    ].map((group) => group.filter(isOn))
    const both = groups.every(({ length }) => length > 0)
    return groups.map((group, at): Band | undefined => {
      if (!group.length || !curves) return undefined
      const [top, bottom] = both ? (at ? [52, 97] : [3, 48]) : [3, 97]
      // It stays while a handle is dragged
      if (held && Math.floor(held.channel / 3) === at) return held.band
      let [low, high] = [Infinity, -Infinity]
      for (const channel of group)
        for (const value of curves.values[channel]!) [low, high] = [Math.min(low, value), Math.max(high, value)]
      if (low > high) [low, high] = [-1, 1]
      const pad = Math.max((high - low) * 0.08, at ? 0.005 : 1)
      return { top, bottom, low: low - pad, high: high + pad, digits: at ? 3 : 1 }
    })
  })
  const shown = $derived(
    CHANNELS.flatMap((_, channel): Shown[] => {
      const band = bands[Math.floor(channel / 3)]
      if (!curves || !band || !isOn(channel)) return []
      // The root only turns about the axis that points up
      if (curves.root && (channel === 0 || channel === 2)) return []
      return [{ channel, values: curves.values[channel]!, band }]
    }),
  )
  const toY = ({ top, bottom, low, high }: Band, value: number) =>
    bottom - ((value - low) / (high - low)) * (bottom - top)

  /** A point for each frame that is seen, and one more on both sides. */
  function points({ values, band }: Shown) {
    const first = Math.max(Math.floor(axis.view.start) - 1, 0)
    const last = Math.min(Math.ceil(axis.view.start + axis.view.span) + 1, values.length - 1)
    let text = ''
    for (let frame = first; frame <= last; frame++) text += `${axis.toX(frame)},${toY(band, values[frame]!)} `
    return text
  }
  const inSight = $derived(
    curves?.keys.filter(({ frame }) => frame >= axis.view.start && frame <= axis.view.start + axis.view.span) ?? [],
  )
  const valueAt = ({ channel, values }: Shown, frame: number) =>
    held?.channel === channel && held.frame === frame ? held.value : values[frame]!

  // Dragging

  function handleOf(target: EventTarget | null) {
    const name = (target as Element | null)?.closest<HTMLElement>('[data-handle]')?.dataset.handle
    if (!name) return undefined
    const [channel, frame] = name.split('/').map(Number) as [number, number]
    return { channel, frame }
  }
  const point = ({ channel, frame, value }: NonNullable<typeof held>) =>
    ({ kind: 'Curve', channel, frame, value, offset }) as const

  const handles = drag({
    threshold: 1,
    cursor: 'ns-resize',
    start: (event) => {
      const handle = handleOf(event.target)
      const of = shown.find(({ channel }) => channel === handle?.channel)
      if (!handle || !of) return false
      shared.clock.seek(handle.frame)
      if (curves!.weightless) return false
      const start = of.values[handle.frame]!
      held = { clip, ...handle, start, value: start, band: of.band }
      y = 0
    },
    move: ({ dy, event }) => {
      if (!held) return
      const { band, start } = held
      const perPixel = (band.high - band.low) / Math.max(((band.bottom - band.top) / 100) * height, 1)
      y = dy
      const value = start - dy * perPixel * (event.shiftKey ? 0.1 : 1)
      if (Math.abs(value - held.value) <= 1e-7) return
      held = { ...held, value }
      keys.live(held.clip, point(held))
    },
    end: () => void finish(),
    cancel: () => {
      held = undefined
      run(keys.cancel())
    },
  })

  async function finish() {
    const done = held
    if (!done) return
    keys.clear()
    try {
      if (y !== 0 && Math.abs(done.value - done.start) > 1e-6) await keys.edit(point(done), done.clip)
      else await keys.cancel()
    } finally {
      if (held === done) held = undefined
    }
  }

  const tipOf = ({ channel }: Shown, { frame }: CurveKey, value: number) =>
    t(
      curves?.weightless ? 'ANIM_Curves_Handle_Weightless_TT' : 'ANIM_Curves_Handle_TT',
      t(CHANNELS[channel]!.text),
      frame,
      short(value, channel < 3 ? 2 : 4),
    )

  /** The menu of the key, which is selected in the timeline for it. */
  function menu(event: MouseEvent): MenuItem[] {
    const handle = handleOf(event.target)
    const key = handle && curves?.keys.find(({ frame }) => frame === handle.frame)
    if (!key) return []
    run(api.call('animation/timeline/select-key', { clip, frame: key.frame }))
    return keys.menu({ count: 1, ease: { own: key.ease }, default: curves!.ease })
  }

  const setOffset = (offset: boolean) => settings.set({ Interface_AnimationEditor_Curves_Offset: offset })
</script>

<div class="curves" role="group" aria-label={t('ANIM_Timeline_Curves')}>
  <div class="head">
    {#if curves}<strong>{t('ANIM_Curves_Of', curves.name)}</strong>{/if}
    <label {@attach tooltip({ text: t('ANIM_Curves_Result_TT'), wide: true })}>
      <input type="radio" name="animation-curves" checked={!offset} onchange={() => setOffset(false)} />
      {t('ANIM_Curves_Result')}
    </label>
    <label {@attach tooltip({ text: t('ANIM_Curves_Offset_TT'), wide: true })}>
      <input type="radio" name="animation-curves" checked={offset} onchange={() => setOffset(true)} />
      {t('ANIM_Curves_Offset')}
    </label>
    {#each CHANNELS as { text, color }, channel (text)}
      <span style:color>
        <Checkbox
          checked={isOn(channel)}
          onchange={() => settings.set({ Interface_AnimationEditor_Curves_Channels: mask ^ (1 << channel) })}
        >
          {t(text)}
        </Checkbox>
      </span>
    {/each}
  </div>
  {#if answer.error}
    <p>{answer.error.message}</p>
  {:else if answer.value === null}
    <p>{t('ANIM_Curves_No_Bone')}</p>
  {:else if curves}
    <ContextMenu items={menu} label={t('ANIM_Timeline_Curves')}>
      <div class="plot" bind:clientHeight={height} {@attach handles}>
        {#each bands as band, at (at)}
          {#if band}
            {const unit = at ? '' : '°'}
            <span class="limit" style:top="{band.top}%">{short(band.high, band.digits)}{unit}</span>
            <span class="limit low" style:top="{band.bottom}%">{short(band.low, band.digits)}{unit}</span>
          {/if}
        {/each}
        <div class="track" style:left="{left}px" style:width="{axis.width}px">
          <svg viewBox="0 0 {axis.width} 100" preserveAspectRatio="none" aria-hidden="true">
            {#each bands as band, at (at)}
              {#if band && band.low < 0 && band.high > 0}
                <line class="zero" x1="0" x2={axis.width} y1={toY(band, 0)} y2={toY(band, 0)} />
              {/if}
            {/each}
            {#if bands[0] && bands[1]}<line class="zero" x1="0" x2={axis.width} y1="50" y2="50" />{/if}
            {#each shown as curve (curve.channel)}
              <polyline points={points(curve)} stroke={CHANNELS[curve.channel]!.color} />
            {/each}
          </svg>
        </div>
        {#each inSight as key (key.frame)}
          {#each shown as curve (curve.channel)}
            {const value = $derived(valueAt(curve, key.frame))}
            <span
              class={['handle', { hold: (key.ease ?? curves.ease) === 'Hold', fixed: curves.weightless }]}
              data-handle="{curve.channel}/{key.frame}"
              style:left="{left + axis.toX(key.frame)}px"
              style:top="{toY(curve.band, value)}%"
              style:background={CHANNELS[curve.channel]!.color}
              {@attach tooltip({ text: tipOf(curve, key, value), wide: true })}
            ></span>
          {/each}
        {/each}
      </div>
    </ContextMenu>
  {/if}
</div>

<style>
  .curves {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .head {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 0.6rem;
    padding: 0 0.3rem;
  }

  .head label {
    display: inline-flex;
    align-items: center;
    gap: 0.2rem;
  }

  p {
    margin: 0.3rem;
    color: var(--kit-muted);
  }

  .plot {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
    touch-action: none;
  }

  .track {
    position: absolute;
    height: 100%;
    overflow: hidden;
  }

  svg {
    display: block;
    width: 100%;
    height: 100%;
  }

  line,
  polyline {
    fill: none;
    vector-effect: non-scaling-stroke;
  }

  .zero {
    stroke: var(--kit-line);
  }

  polyline {
    stroke-width: 1.5;
  }

  .limit {
    position: absolute;
    left: 0.3rem;
    color: var(--kit-muted);
    font-size: var(--kit-small);
  }

  .low {
    transform: translateY(-100%);
  }

  .handle {
    position: absolute;
    width: 0.55rem;
    height: 0.55rem;
    border-radius: 50%;
    cursor: ns-resize;
    transform: translate(-50%, -50%);
  }

  .handle:hover {
    outline: 2px solid var(--kit-text);
  }

  .hold {
    border-radius: 0;
  }

  .fixed {
    cursor: default;
  }
</style>
