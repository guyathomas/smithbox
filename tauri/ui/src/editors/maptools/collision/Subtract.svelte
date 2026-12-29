<script lang="ts">
  import { ApiError } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, Section, t } from '$lib/kit'
  import type { Cutter, Impact, Layer } from '../../../bindings/ed-maptools/collision'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import Point from '../nav/Point.svelte'
  import { c, label, tip, useBindings, type Panel } from './state.svelte'
  const { page, update, send }: Panel = $props()
  const { api, view } = useMaps()
  const keys = useBindings()
  const box = $derived(page.cutter)
  const placing = $derived(page.display.mode === 'Subtract')
  let preview = $state.raw<Impact>()
  let error = $state.raw<ApiError>()
  let retry = $state(0)
  const impact = $derived(preview?.version === page.version ? preview : undefined)
  const change = (patch: Partial<Cutter>) => send({ kind: 'SetBox', cutter: { ...box, ...patch } })
  const toggle = (layer: Layer, checked: boolean) =>
    change({ layers: checked ? [...box.layers, layer] : box.layers.filter((l) => l !== layer) })
  // The same version is used by the box, the preview task and the final cut.
  // Superseded jobs can be expensive on maps with many layers.
  $effect(() => {
    const version = page.version
    void retry
    error = undefined
    if (page.stale || !box.position || !box.layers.length) return
    const task = api.startTask('map/collision/subtract', { view: view.view })
    let current = true
    void task.done.then(
      (value) => {
        if (current && value.version === version) preview = value
      },
      (reason) => {
        if (current) error = ApiError.from(reason)
      },
    )
    return () => {
      current = false
      run(task.cancel())
    }
  })
</script>

<Section title={c('Subtract_Box_Header')} tip={tip('Subtract_Box_Header')}>
  <div class="actions">
    <Button onclick={() => update({ mode: placing ? 'Off' : 'Subtract' })} tip={tip('Subtract_Place')}>
      {c(placing ? 'Subtract_Place_Stop' : 'Subtract_Place')}
    </Button>
    <Button onclick={() => send({ kind: 'PlaceBox', ray: null })} tip={tip('Subtract_Place_Selection')}>
      {c('Subtract_Place_Selection')}
    </Button>
    <Button disabled={!box.position} onclick={() => change({ position: null })} tip={tip('Subtract_Clear')}>
      {c('Subtract_Clear')}
    </Button>
  </div>
  {#if placing}
    <p>{c('Mode_Subtract_Placing', keys.pick)}</p>
  {:else if box.position && box.gizmo}
    <p>{c('Mode_Subtract_Gizmo')}</p>
  {/if}
  {#if box.position}
    <Checkbox checked={box.gizmo} onchange={(gizmo) => change({ gizmo })} tip={tip('Subtract_Gizmo')}>
      {c('Subtract_Gizmo')}
    </Checkbox>
    <p>{c('Subtract_Position_Header')} · X / Y / Z</p>
    <Point label={c('Subtract_Position_Header')} value={box.position} onchange={(position) => change({ position })} />
    <p>{c('Subtract_Rotation_Header')} · X / Y / Z</p>
    <Point label={c('Subtract_Rotation_Header')} value={box.angles} onchange={(angles) => change({ angles })} />
  {:else}
    <p>{c('Subtract_No_Box')}</p>
  {/if}
  <p>{c('Subtract_Size_Header')} · X / Y / Z</p>
  <Point label={c('Subtract_Size_Header')} value={box.size} onchange={(size) => change({ size })} />
</Section>
<Section title={c('Subtract_Layers_Header')} tip={tip('Subtract_Layers_Header')}>
  <div class="actions">
    {#each page.layers as layer}
      <Checkbox checked={box.layers.includes(layer)} onchange={(checked) => toggle(layer, checked)}>
        {label(layer)}
      </Checkbox>
    {/each}
  </div>
  {#if !box.layers.length}<p class="warning">{c('Subtract_No_Layers')}</p>{/if}
</Section>
{#if box.position && box.layers.length}
  <Section title={c('Subtract_Preview_Header')} tip={tip('Subtract_Preview_Header')}>
    {#if error}
      <ErrorPanel {error} onretry={() => retry++} />
    {:else if !impact}<p role="status">{t('KIT_Loading')}</p>
    {:else if !impact.targets.length}<p>{c('Subtract_Preview_None')}</p>
    {:else}
      <div class="items">
        {#each impact.targets as row}
          <p>{c('Subtract_Preview_File', row.file, row.removed, row.cut)}</p>
          {#if row.shared}<p class="warning">{c('Subtract_Shared_File', row.shared, row.file)}</p>{/if}
        {/each}
      </div>
      {#each impact.blocked as name}<p class="warning">{c('Subtract_Blocked', name)}</p>{/each}
    {/if}
  </Section>
{/if}
<Button
  disabled={!impact?.targets.length || !!impact.blocked.length || !!error}
  onclick={() => send({ kind: 'Subtract' })}
  tip={tip('Subtract_Apply')}
>
  {c('Subtract_Apply')}
</Button>
