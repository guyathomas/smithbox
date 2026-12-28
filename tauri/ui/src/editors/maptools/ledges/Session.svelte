<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, NumberField, Section } from '$lib/kit'
  import type { Action, Mode, Stamp } from '../../../bindings/ed-maptools/ledges'
  import { useMaps, run, isOf } from '../../map/ui/shared.svelte'
  import { checked, l, hint, type Point } from './shared'
  import Display from '$lib/edges/Display.svelte'
  import Entries from '$lib/edges/Entries.svelte'

  let { wall = false }: { wall?: boolean } = $props()
  const { api, view } = useMaps()
  const source = resource(() => api.call('map/ledges/page', view.view), {
    outdated: (event) =>
      isOf(event, api.id, view.view) ||
      (event.kind === 'doc-changed' && event.project === api.id) ||
      (event.kind === 'settings-changed' &&
        (!event.keys.length || event.keys.some((k) => k.includes('Edge') || k.includes('Wall')))),
  })
  const hover = resource(() => api.call('map/ledges/hover', view.view))
  const page = $derived(source.value)
  const file = $derived(page?.file)
  const hit = $derived(hover.value)
  const modes = $derived<Mode[]>(
    wall
      ? ['Wall', 'NotWall', 'Remove', 'NoJump', 'AllowJump', 'Off']
      : ['Select', 'AddGrapple', 'DrawHang', 'DrawHug', 'Off'],
  )
  const mode = $derived(page?.mode ?? 'Off')
  const placing = $derived(mode === 'AddGrapple' || mode === 'DrawHang' || mode === 'DrawHug')
  let position = $state<Point>([0, 0, 0])
  let busy = $state(false)

  $effect(() => {
    const id = view.view
    return () => {
      void api.call('map/ledges/hide', id).catch(() => {})
    }
  })
  $effect(() => {
    if (mode === 'Off') return
    const timer = setInterval(hover.refresh, 200)
    return () => clearInterval(timer)
  })
  async function edit(action: Action, stamp: Stamp | undefined = page?.stamp) {
    if (!stamp || busy) return
    busy = true
    try {
      await api.call('map/ledges/action', { stamp, action })
    } finally {
      busy = false
      source.refresh()
    }
  }
</script>

<Display {wall} />
{#if source.error}
  <ErrorPanel error={source.error} onretry={source.refresh} />
{:else if page}
  <Section title={l('Viewport_Header')} tip={wall ? hint('WallHint') : l('Editing_TT')}>
    {#if wall}<p>{hint('WallHint')}</p>{/if}
    <div class="row">
      {#each modes as item (item)}
        <Button
          primary={mode === item}
          aria-pressed={mode === item}
          disabled={busy || mode === item}
          tip={!wall && item !== 'Off' ? l('Mode_' + item + '_TT') : undefined}
          onclick={() => run(edit({ kind: 'Mode', mode: item }))}
        >
          {wall ? hint(item) : item === 'Off' ? l('Stop_Editing') : l('Mode_' + item)}
        </Button>
      {/each}
    </div>
    <p>{hint('SurfaceCount', wall ? page.ready : page.surfaces, page.collisions)}</p>
    {#if wall && !page.ready}<p>{hint('Missing')}</p>{/if}
    {#if mode !== 'Off'}
      {#if hit}
        <p>{hit.part} · {hit.model} · {hit.position.map((v) => v.toFixed(2)).join(', ')}</p>
        {#if wall && hit.key !== null}
          <p>
            {hint('Face', hit.wall ?? hint('NoCell'), '0x' + hit.key.toString(16))}
            {hit.no_jump ? ' · ' + hint('Blocked') : ''}
          </p>
        {:else if hit.entry !== null}<p>{l('Entry_Header', hit.entry)}</p>{/if}
      {:else}
        <p>{l('Hovered_None')}</p>
      {/if}
    {/if}
    {#if page.message}<p class="problem" role="alert">{page.message}</p>{/if}
  </Section>
  {#if !wall}
    <Section title={l('Collision_Header')} tip={l('Hint')}>
      {#if file}
        <strong>{file.part} · {file.model}</strong>
        <p>{file.name}</p>
        {#if file.modified}<p>{l('Modified')}</p>{/if}
        {#if file.entries === null}
          <p>{l('No_File', file.model)}</p>
          <Button disabled={busy} tip={l('Create_File_TT')} onclick={() => run(edit({ kind: 'Create' }))}>
            {l('Create_File')}
          </Button>
        {/if}
      {:else}
        <p>{l('Select_Collision')}</p>
      {/if}
    </Section>
    {#if placing}
      <Section title={l('Mode_' + mode)} tip={hint('Tip')}>
        {#if mode !== 'AddGrapple'}<p>
            {l(page.drawing ? (file?.selected == null ? 'Drawing_First' : 'Drawing_Next') : 'Drawing_Start')}
          </p>{/if}
        {#if file}
          <p>{hint('Local')}</p>
          <div class="coordinates">
            {#each position as component, axis (axis)}
              <NumberField
                label={hint('Local') + ' ' + 'XYZ'[axis]}
                value={String(component)}
                target={axis}
                oncommit={(text, i) => {
                  position[i] = checked(text)
                }}
              />
            {/each}
          </div>
          <div class="row">
            <Button primary disabled={busy} onclick={() => run(edit({ kind: 'Place', position: [...position] }))}>
              {hint('Place')}
            </Button>
            {#if page.drawing}
              <Button disabled={busy} onclick={() => run(edit({ kind: 'Finish' }))}>{l('Finish_Drawing')}</Button>
            {/if}
          </div>
        {/if}
      </Section>
    {/if}
    {#if file && file.entries}
      <Entries {edit} {file} stamp={page.stamp} />
    {/if}
    <p>{l('Save_Note')}</p>
  {/if}
{/if}

<style>
  .row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.35rem;
    margin: 0.4rem 0;
  }
  .coordinates {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.3rem;
  }
  p {
    overflow-wrap: anywhere;
    margin: 0.35rem 0;
  }
  .problem {
    white-space: pre-wrap;
    color: var(--kit-error);
  }
</style>
