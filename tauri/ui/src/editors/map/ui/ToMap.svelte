<!-- Duplicates or moves the selected objects into another map (`DuplicateToMapAction.cs`, `MoveToMapAction.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { Checkbox, Dialog, Select, t } from '$lib/kit'
  import { askToClear } from './actions'
  import { isOf, useMaps, useSelection, useSettings } from './shared.svelte'

  let { how, onclose }: { how: 'duplicate' | 'move'; onclose: () => void } = $props()

  const { api, view } = useMaps()
  const settings = useSettings()
  let open = $state(true)
  $effect(() => {
    if (!open) onclose()
  })

  const ACTIVE = ''
  /** The name of a map, or that which the view shows. */
  let chosen = $state(ACTIVE)
  const answer = resource(
    async () => {
      const [maps, views] = await Promise.all([api.call('map/maps', { view: view.view }), api.call('map/views')])
      return { maps, active: views.find((one) => one.view === view.view)?.map ?? undefined }
    },
    { outdated: (event) => isOf(event, api.id) },
  )
  const loaded = $derived(answer.value?.maps.filter((map) => map.open) ?? [])
  const active = $derived(answer.value?.active)
  const map = $derived(loaded.find(({ name }) => name === (chosen || active))?.open?.doc)
  const selection = useSelection(api, () => view.view)
  const hasLights = $derived(selection.value?.hasLights ?? false)
  const files = resource(async () => (map === undefined ? [] : api.call('map/light-files', { map })))
  let file = $state<number>()
  // One of another map isn't there
  const node = $derived(files.value?.find((one) => one.node === file)?.node ?? null)

  const text = $derived(untrack(() => how) === 'duplicate' ? 'MAP_Actions_Duplicate_To_Map' : 'MAP_Actions_Move_To_Map')
  const blocked = $derived.by(() => {
    if (map === undefined) return t('MAP_Target_Picker_No_Map')
    return hasLights && node === null && t('MAP_Move_No_Target_BTL')
  })

  async function apply() {
    const objects = selection.value?.objects ?? []
    if (map === undefined || !objects.length) return
    if (how === 'duplicate') return api.call('map/object/duplicate', { objects, map, node, group: false })
    const clearReferences = await askToClear(await api.call('map/object/broken-references', { objects, map }))
    // The dialog stays
    if (clearReferences === undefined) return false
    return api.call('map/object/move', { objects, map, node, clearReferences })
  }
</script>

<Dialog bind:open title={t(text)} apply={t(text)} width={30} {blocked} onapply={apply}>
  <p>{t(`${text}_TT`)}</p>
  <div class="fields">
    <span>{t('MAP_Target_Picker_Map')}</span>
    <Select
      value={chosen}
      options={[
        {
          value: ACTIVE,
          label: active ? t('MAP_Target_Picker_Active_Map', active) : t('MAP_Target_Picker_Active_Map_None'),
        },
        ...loaded.map(({ name, alias }) => ({ value: name, label: alias ? `${name}: ${alias}` : name })),
      ]}
      label={t('MAP_Target_Picker_Map')}
      tip={t('MAP_Target_Picker_Active_Map_TT')}
      onselect={(value) => (chosen = value)}
    />
    {#if hasLights}
      <span>{t('MAP_Target_Picker_Lights')}</span>
      <Select
        value={node === null ? '' : String(node)}
        placeholder={t('MAP_Target_Picker_None')}
        options={(files.value ?? []).map(({ node, name }) => ({ value: String(node), label: name }))}
        label={t('MAP_Target_Picker_Lights')}
        onselect={(value) => (file = Number(value))}
      />
    {/if}
  </div>
  <Checkbox
    checked={settings.values.MapEditor_Keep_World_Position_Across_Maps ?? false}
    tip={t('MAP_Keep_World_Position_TT')}
    onchange={(checked) => settings.set({ MapEditor_Keep_World_Position_Across_Maps: checked })}
  >
    {t('MAP_Keep_World_Position')}
  </Checkbox>
</Dialog>

<style>
  p {
    margin: 0 0 0.6rem;
  }

  .fields {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.5rem 0.8rem;
    align-items: center;
    margin-bottom: 0.6rem;
  }
</style>
