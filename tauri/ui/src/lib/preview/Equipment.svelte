<!-- A CharaInit row or one model in each slot. All editors retain both sets of choices. -->
<script lang="ts">
  import { ApiError, resource, useProject, type Choice } from '$lib/api'
  import { Button, Combo, ErrorPanel, Select, Tabs, t } from '$lib/kit'
  import Part from '$lib/viewport/panels/Part.svelte'
  import type { Dressing, NamedPart } from '../../bindings/ed-preview/wardrobe'

  interface Props {
    choices: Dressing
    parts: NamedPart[]
    onchange: (value: Dressing) => Promise<unknown>
    sexNote?: string
  }
  let { choices, parts, onchange, sexNote }: Props = $props()
  const api = useProject()
  const catalog = resource(() => api.call('preview/wardrobe/options', null))
  const names = ['Head', 'Body', 'Arms', 'Legs', 'Right', 'Left']
  const tabs = $derived([
    { id: 'row', label: 'CharaInitParam' },
    { id: 'parts', label: t('PREVIEW_Equipment_Individual') },
  ])
  function label(part: NamedPart) {
    return part.alias ? part.name + ' ‹' + part.alias + '›' : part.name
  }
  const rows = $derived<Choice[]>([
    { value: '', label: t('PREVIEW_Equipment_No_Row') },
    ...(catalog.value?.rows ?? []).map(({ id, name }) => ({ value: String(id), label: '[' + id + '] ' + name })),
  ])
  const slots = $derived(
    catalog.value?.slots.map((items) => [
      { value: '', label: t('PREVIEW_Equipment_Empty_Slot') },
      ...items.map((part) => ({ value: part.name, label: label(part) })),
    ]),
  )

  let failure = $state.raw<ApiError>()
  let pending = $state(false)
  async function change(edit: Partial<Dressing>) {
    if (pending) return
    failure = undefined
    pending = true
    try {
      await onchange({ ...choices, ...edit })
    } catch (reason) {
      failure = ApiError.from(reason)
    } finally {
      pending = false
    }
  }
  function equip(slot: number, value: string) {
    const next = [...choices.parts] as Dressing['parts']
    next[slot] = value || null
    return change({ parts: next })
  }
</script>

<div class="equipment">
  <Part title={t('PREVIEW_Equipment_Parts')}>
    {#each parts as part}
      <span>{label(part)}</span>
    {:else}
      <span>{t('PREVIEW_Equipment_Empty')}</span>
    {/each}
  </Part>
  {#if failure}<ErrorPanel error={failure} />{/if}
  {#if catalog.error}
    <ErrorPanel error={catalog.error} onretry={catalog.refresh} />
  {:else if catalog.value}
    <Tabs
      {tabs}
      label={t('PREVIEW_Equipment_Tab')}
      selected={choices.individual ? 'parts' : 'row'}
      onselect={(id) => change({ individual: id === 'parts' })}
    >
      {#snippet children(tab)}
        <div class="page">
          {#if tab === 'row'}
            {#if !catalog.value?.rows}
              <span>{t('PREVIEW_Equipment_No_Param')}</span>
            {/if}
            <Combo
              label="CharaInitParam"
              value={String(choices.row ?? '')}
              options={rows}
              disabled={pending}
              onselect={(value) => change({ row: value ? Number(value) : null })}
            />
          {:else}
            {#if sexNote}
              <span>{sexNote}</span>
            {:else}
              <Select
                label={t('PREVIEW_Equipment_Sex')}
                value={choices.female ? 'f' : 'm'}
                options={[
                  { value: 'm', label: t('PREVIEW_Equipment_Male') },
                  { value: 'f', label: t('PREVIEW_Equipment_Female') },
                ]}
                disabled={pending}
                onselect={(value) => change({ female: value === 'f' })}
              />
            {/if}
            <Button
              disabled={pending || !choices.parts.some(Boolean)}
              onclick={() => change({ parts: [null, null, null, null, null, null] })}
            >
              {t('PREVIEW_Equipment_Clear')}
            </Button>
            {#each slots ?? [] as options, index}
              {const name = $derived(t('PREVIEW_Equipment_' + names[index]))}
              <div class="slot">
                <span>{name}</span>
                <Combo
                  label={name}
                  value={choices.parts[index] ?? ''}
                  {options}
                  disabled={pending}
                  onselect={(value) => equip(index, value)}
                />
              </div>
            {/each}
          {/if}
        </div>
      {/snippet}
    </Tabs>
  {/if}
</div>

<style>
  .equipment,
  .page,
  .slot {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 0.55rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .slot {
    gap: 0.2rem;
  }
  .page {
    padding: 0.5rem 0;
  }
  .slot > span {
    color: var(--kit-muted);
  }
</style>
