<!-- The layers of keys on the selected clip (`AnimationLayersTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, latest, Section, Select, t, Table, TextField, tooltip, type TableColumn } from '$lib/kit'
  import type { AnimationLayers, LayerEdit, LayerMaskChange } from '../../../bindings/ed-animation/tools'
  import { run, useAnimations } from '../ui/shared.svelte'
  import Page from './Page.svelte'
  import Slider from './Slider.svelte'

  const animations = useAnimations()
  const { api } = animations
  const clip = $derived(animations.selected)
  const id = $derived(clip?.id)
  const answer = resource<AnimationLayers | undefined>(
    () => (id === undefined ? Promise.resolve(undefined) : api.startTask('animation/layers', { clip: id }).done),
    { outdated: animations.keysOutdated },
  )
  const now = $derived(answer.value?.clip === id ? answer.value : undefined)
  const active = $derived(now?.layers[now.active])

  const edit = (edit: LayerEdit) =>
    id === undefined ? Promise.resolve() : api.call('animation/layers/edit', { clip: id, edit })
  const act = (change: LayerEdit) => run(edit(change))
  const waiting = latest((clip: number, edit: LayerEdit) => api.call('animation/layers/live', { clip, edit }))
  function cancel() {
    waiting.clear()
    run(api.call('live/cancel', { editor: 'animation', view: 0 }))
  }

  const columns = $derived<TableColumn[]>([
    { id: 'name', label: t('ANIM_Layers_Name'), share: 5 },
    { id: 'mute', label: t('ANIM_Layers_Mute'), tip: t('ANIM_Layers_Mute_TT'), share: 1 },
    { id: 'solo', label: t('ANIM_Layers_Solo'), tip: t('ANIM_Layers_Solo_TT'), share: 1 },
    { id: 'weight', label: t('ANIM_Layers_Weight'), tip: t('ANIM_Layers_Weight_TT'), share: 6 },
    { id: 'keys', label: t('ANIM_Layers_Keys'), share: 2 },
  ])

  const mask = $derived(active?.mask ?? undefined)
  const maskTip = $derived(
    mask ? mask.names.join(', ') + (mask.count > mask.names.length ? ', ...' : '') : t('ANIM_Layers_Mask_TT'),
  )
  const change = (change: LayerMaskChange) => now && act({ kind: 'Mask', layer: now.active, change })
</script>

<Page {animations} clip>
  {#if answer.error && !now}
    <p class="warning">{answer.error.message}</p>
  {:else if now && active && clip}
    <Section title={t('ANIM_Layers_List_Header', clip.name)} tip={t('ANIM_Layers_List_Header_TT')}>
      <Table {columns} label={t('ANIM_Layers_List_Header', clip.name)} count={now.layers.length}>
        {#snippet cell(layer: number, { id: column }: TableColumn)}
          {const own = $derived(now.layers[layer])}
          {#if !own}{:else if column === 'name'}
            <button
              type="button"
              class={['name', { unused: !own.used }]}
              aria-pressed={layer === now.active}
              onclick={() => act({ kind: 'Activate', layer })}
              {@attach tooltip({ text: t('ANIM_Layers_Row_TT', layer + 1), wide: true })}
            >
              {own.name}{own.mask ? `  [${t('ANIM_Layers_Masked', own.mask.count)}]` : ''}
            </button>
          {:else if column === 'mute'}
            <Checkbox
              checked={own.mute}
              label={`${t('ANIM_Layers_Mute')} ${own.name}`}
              tip={t('ANIM_Layers_Mute_TT')}
              onchange={(on) => edit({ kind: 'Mute', layer, on })}
            />
          {:else if column === 'solo'}
            <Checkbox
              checked={own.solo}
              label={`${t('ANIM_Layers_Solo')} ${own.name}`}
              tip={t('ANIM_Layers_Solo_TT')}
              onchange={(on) => edit({ kind: 'Solo', layer, on })}
            />
          {:else if column === 'weight'}
            <Slider
              value={Number(own.weight.toFixed(2))}
              range={{ min: 0, max: 1.5, step: 0.01, perUnit: 100 }}
              label={`${t('ANIM_Layers_Weight')} ${own.name}`}
              live={(weight) => waiting.call(now.clip, { kind: 'Weight', layer, weight })}
              done={(weight) => {
                waiting.clear()
                return edit({ kind: 'Weight', layer, weight })
              }}
              {cancel}
            />
          {:else}
            {own.keys}
          {/if}
        {/snippet}
      </Table>
      <div class="line">
        <Button tip={t('ANIM_Layers_Add_TT')} onclick={() => act({ kind: 'Add' })}>{t('ANIM_Layers_Add')}</Button>
        <Button tip={t('ANIM_Layers_Duplicate_TT')} onclick={() => act({ kind: 'Duplicate', layer: now.active })}>
          {t('ANIM_Layers_Duplicate')}
        </Button>
        <Button
          tip={t(now.layers.length === 1 ? 'ANIM_Layers_Remove_Last_TT' : 'ANIM_Layers_Remove_TT')}
          onclick={() => act({ kind: 'Remove', layer: now.active })}
        >
          {t('ANIM_Layers_Remove')}
        </Button>
        <Button
          tip={t('ANIM_Layers_Earlier_TT')}
          disabled={now.active === 0}
          onclick={() => act({ kind: 'Move', layer: now.active, to: now.active - 1 })}
        >
          {t('ANIM_Layers_Earlier')}
        </Button>
        <Button
          tip={t('ANIM_Layers_Later_TT')}
          disabled={now.active === now.layers.length - 1}
          onclick={() => act({ kind: 'Move', layer: now.active, to: now.active + 1 })}
        >
          {t('ANIM_Layers_Later')}
        </Button>
      </div>
    </Section>

    <Section title={t('ANIM_Layers_Active_Header', active.name)} tip={t('ANIM_Layers_Active_Header_TT')}>
      <div class="named" {@attach tooltip({ text: t('ANIM_Layers_Name_TT'), wide: true })}>
        <span>{t('ANIM_Layers_Name')}</span>
        <TextField
          value={active.name}
          target={now.active}
          label={t('ANIM_Layers_Name')}
          oncommit={(name, layer) => edit({ kind: 'Rename', layer, name })}
        />
      </div>
    </Section>

    <Section title={t('ANIM_Layers_Mask_Header')} tip={t('ANIM_Layers_Mask_TT')}>
      <p class="muted" {@attach tooltip({ text: maskTip, wide: true })}>
        {mask ? t('ANIM_Layers_Mask_Some', mask.count - Number(mask.root)) : t('ANIM_Layers_Mask_All')}
      </p>
      <div class="line">
        {#each ['Set', 'Add', 'Remove'] as const as kind (kind)}
          <Button
            tip={t('ANIM_Layers_Mask_Selection_TT')}
            disabled={!now.selected || (kind === 'Remove' && !mask)}
            onclick={() => change({ kind })}
          >
            {t(`ANIM_Layers_Mask_${kind}`)}
          </Button>
        {/each}
        <Button tip={t('ANIM_Layers_Mask_Clear_TT')} disabled={!mask} onclick={() => change({ kind: 'Clear' })}>
          {t('ANIM_Layers_Mask_Clear')}
        </Button>
      </div>
      <div class="line sets">
        <Select
          value=""
          target={now.active}
          options={now.sets.map(({ name, count }, set) => ({
            value: String(set),
            label: `${name} (${count})`,
            disabled: !count,
          }))}
          label={t('ANIM_Layers_Mask_From_Set')}
          placeholder={t('ANIM_Layers_Mask_From_Set')}
          tip={t('ANIM_Layers_Mask_From_Set_TT')}
          disabled={!now.sets.length}
          onselect={(set, layer) => edit({ kind: 'Mask', layer, change: { kind: 'FromSet', set: Number(set) } })}
        />
      </div>
      {#if mask}
        <Checkbox
          checked={mask.root}
          tip={t('ANIM_Layers_Mask_Root_TT')}
          onchange={(on) => edit({ kind: 'Mask', layer: now.active, change: { kind: 'Root', on } })}
        >
          {t('ANIM_Layers_Mask_Root')}
        </Checkbox>
      {/if}
    </Section>
  {/if}
</Page>

<style>
  .name {
    width: 100%;
    overflow: hidden;
    padding: 0;
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    text-overflow: ellipsis;
    white-space: pre;
    cursor: pointer;
  }

  .name:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .name[aria-pressed='true'] {
    background: var(--ImGui_Selection);
  }

  .unused {
    color: var(--kit-muted);
  }

  .sets > :global(*) {
    flex: 1;
    min-width: 0;
  }
</style>
