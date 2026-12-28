<script lang="ts">
  import Measure from '$lib/collision/Measure.svelte'
  import { untrack } from 'svelte'
  import { ApiError, resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, HelpButton, IconButton, Section, Select, t } from '$lib/kit'
  import { isOf, useMaps } from '../../map/ui/shared.svelte'
  import type { Action, Mode, Owner } from '../../../bindings/ed-maptools/point-shape'
  import Point from '../nav/Point.svelte'
  import { c, tip } from '../collision/state.svelte'
  import { modes, pointSettings } from './options.svelte'
  const {
    owner,
    up = true,
    onchange,
  }: { owner: Owner; up?: boolean; onchange: (version: number, valid: boolean) => void } = $props()
  const { api, view } = useMaps()
  const prefs = pointSettings(() => owner)
  const shell = $derived(owner === 'LightShell')
  const options = $derived(prefs.read(up))
  const mode = $derived(options.mode)
  const heightTip = $derived(shell ? t('MAP_LightShell_Height_TT') : tip('User_Height_' + mode))
  const key = $derived(JSON.stringify(options))
  const target = $derived({ view: view.view, owner })
  const source = resource(
    async () => {
      const current = target
      return { current, page: await api.call('map/point-shape/page', current) }
    },
    { outdated: (e) => isOf(e, api.id, view.view) },
  )
  const ready = $derived(source.value?.current === target)
  const page = $derived(ready ? source.value?.page : undefined)
  let tried = $state('')
  let pending = $state(false)
  let failed = $state.raw<ApiError>()

  async function send(action: Action) {
    if (!ready || pending) return
    const requested = target
    pending = true
    failed = undefined
    try {
      await api.call('map/point-shape/action', { target: requested, version: page?.version ?? 0, action })
    } catch (reason) {
      if (target === requested) failed = ApiError.from(reason)
    } finally {
      if (target === requested) {
        pending = false
        source.refresh()
      }
    }
  }

  $effect(() => {
    const current = target
    return () =>
      untrack(() => {
        pending = false
        failed = undefined
        tried = ''
        void api.call('map/point-shape/hide', current).catch(() => {})
      })
  })
  $effect(() => {
    if (!prefs.ready || !ready || pending || source.loading || tried === key) return
    tried = key
    untrack(() => void send({ kind: 'Show', options }))
  })
  $effect(() => {
    const version = page?.version ?? 0
    const valid = !!page?.active && !page.problem && !failed
    untrack(() => onchange(version, valid))
  })
  function retry() {
    tried = ''
    failed = undefined
    source.refresh()
  }
  const choices = $derived(modes.map((value) => ({ value, label: c('User_Mode_' + value) })))
  const placements = $derived(['Raycast', 'Gizmo'].map((value) => ({ value, label: c('User_Placement_' + value) })))
  const minimum = $derived(mode === 'Plane' ? 3 : 2)
</script>

<div class="point-shape" aria-busy={pending}>
  {#if failed || source.error}<ErrorPanel error={failed ?? source.error!} onretry={retry} />{/if}
  {#if !shell}
    <div class="choice">
      <Select
        label={c('User_Outline_Header')}
        value={mode}
        options={choices}
        tip={tip('User_Mode_Input')}
        onselect={(value) => prefs.set({ mode: value as Mode })}
      />
      <HelpButton title={c('User_Mode_' + mode)} texts={[c('User_Mode_' + mode + '_TT')]} />
    </div>
  {/if}
  {#if mode !== 'Plane'}
    <div title={heightTip}>
      <Measure
        label={c('User_Height')}
        value={options.height}
        range={{ min: 0.01, step: 0.1 }}
        onchange={(height) => prefs.set({ height })}
      />
    </div>
  {/if}
  {#if mode === 'Line'}
    <Checkbox checked={options.closed} onchange={(closed) => prefs.set({ closed })} tip={tip('User_Closed')}>
      {c('User_Closed')}
    </Checkbox>
    <Checkbox checked={options.flip} onchange={(flip) => prefs.set({ flip })} tip={tip('User_Flip')}>
      {c('User_Flip')}
    </Checkbox>
  {/if}
  <Section title={c('User_Points_Header')} tip={tip('User_Points_Header')}>
    <Select
      label={c('User_Placement_Header')}
      value={options.gizmo ? 'Gizmo' : 'Raycast'}
      options={placements}
      tip={tip('User_Placement_Input')}
      onselect={(value) => prefs.set({ gizmo: value === 'Gizmo' })}
    />
    {#if options.gizmo}
      <div title={tip('User_Spawn_Spacing')}>
        <Measure
          label={c('User_Spacing')}
          value={options.spacing}
          range={{ min: 0, step: 0.5 }}
          onchange={(spacing) => prefs.set({ spacing })}
        />
      </div>
    {/if}
    {#if page?.active}
      {#if page.placing}<p>{c('User_Placing')}</p>
      {:else if page.selected !== null}<p>{c('Mode_Point_Gizmo', page.selected + 1)}</p>{/if}
      {#if page.missed}<p class="warning">{c('User_Nothing_Hit')}</p>{/if}
      <div class="point-actions" inert={pending}>
        {#if options.gizmo}
          <Button tip={tip('User_Add_Point')} onclick={() => send({ kind: 'Add' })}>{c('User_Add_Point')}</Button>
        {:else}
          {const title = $derived(page.placing ? 'User_Stop_Placing' : 'User_Place')}
          <Button tip={tip(title)} onclick={() => send({ kind: 'Place', on: !page?.placing })}>{c(title)}</Button>
        {/if}
        <Button
          disabled={!page.points.length}
          tip={tip('User_Remove_Last')}
          onclick={() => send({ kind: 'Remove', index: page!.points.length - 1 })}
        >
          {c('User_Remove_Last')}
        </Button>
        <Button disabled={!page.points.length} tip={tip('User_Clear')} onclick={() => send({ kind: 'Clear' })}>
          {c('User_Clear')}
        </Button>
      </div>
      <p>{c('User_Point_Count', page.points.length, minimum)}</p>
      {#if page.problem && page.points.length}<p class="warning">{page.problem}</p>{/if}
    {:else if page}
      <Button onclick={() => send({ kind: 'Show', options })}>{c('User_Resume')}</Button>
    {:else}<p role="status">{t('KIT_Loading')}</p>{/if}
  </Section>
  <Section
    title={c('User_Point_List_Header')}
    tip={tip('User_Point_List_Header')}
    bind:open={() => prefs.show, (open) => prefs.list(!!open)}
  >
    {#if page?.active && prefs.show && page.points.length}
      <div class="entries" inert={pending}>
        {#each page.points as value, i}
          {const selected = $derived(page.selected === i)}
          <div class="point-row">
            <IconButton
              plain
              pressed={selected}
              icon="Crosshairs"
              label={c(selected ? 'User_Point_Release_TT' : 'User_Point_Gizmo_TT') + ' ' + (i + 1)}
              onclick={() => send({ kind: 'Select', index: selected ? null : i })}
            />
            <Point label={String(i + 1)} {value} onchange={(point) => send({ kind: 'Move', index: i, point })} />
            <IconButton
              plain
              icon="Times"
              label={c('User_Point_Remove_TT') + ' ' + (i + 1)}
              onclick={() => send({ kind: 'Remove', index: i })}
            />
          </div>
        {/each}
      </div>
    {/if}
  </Section>
  <Section title={c('User_Display_Header')} tip={tip('User_Display_Header')}>
    <Measure
      label={c('User_Size')}
      value={options.pointSize}
      range={{ min: 0.01, step: 0.05 }}
      onchange={(pointSize) => prefs.set({ pointSize })}
    />
    <Checkbox
      checked={options.preview}
      onchange={(preview) => prefs.set({ preview })}
      tip={shell ? t('MAP_LightShell_Show_Preview_TT') : tip('User_Show_Preview')}
    >
      {c('User_Show_Preview')}
    </Checkbox>
  </Section>
</div>

<style>
  .point-shape,
  .entries {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }
  .point-shape p {
    margin: 0;
  }
  .entries {
    max-height: 14rem;
    overflow: auto;
  }
  .choice,
  .point-actions {
    display: flex;
    gap: 0.25rem;
    align-items: center;
  }
  .point-actions {
    flex-wrap: wrap;
  }
  .choice > :global(:first-child),
  .point-actions > :global(*) {
    flex: 1;
  }
  .point-row {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 0.25rem;
    align-items: center;
  }
  .point-row :global(.points) {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.2rem;
  }
  .warning {
    color: var(--kit-warning, var(--ImGui_PlotHistogram));
  }
</style>
