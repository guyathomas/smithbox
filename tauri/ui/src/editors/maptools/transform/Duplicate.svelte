<script lang="ts">
  import { Button, ErrorPanel, Section, Select, Tabs, t } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import { run, useMaps, useSelection } from '../../map/ui/shared.svelte'
  import { actionsOf } from '../../map/ui/actions'
  import ToMap from '../../map/ui/ToMap.svelte'
  import { axes, l, title, replicate } from './shared'
  import NumberSetting from './NumberSetting.svelte'
  import Toggle from './Toggle.svelte'
  import Pattern from './Pattern.svelte'

  const { api, view, shared } = useMaps()
  const selection = useSelection(api, () => view.view)
  const disabled = $derived(!selection.value?.objects.length && l('Select'))
  const config = liveSettings()
  const cfg = $derived(config.value)
  const tabs = $derived(['Tab_Here', 'Tab_To_Map', 'Replicate'].map((id) => ({ id, label: title(id) })))
  let tab = $state('Tab_Here')
  const prefix = $derived(tab === 'Replicate' ? 'Replicator' : 'Toolbar_Duplicate')
  let open = $state(false)
  let pick = $state(false)
  const actions = actionsOf(
    api,
    () => view.view,
    () => (pick = true),
  )
</script>

{#if config.error}
  <ErrorPanel error={config.error} />
{:else if cfg}
  <div class="tool">
    <Tabs {tabs} label={title('Duplicate')} selected={tab} onselect={(value) => (tab = value)} />
    {#if tab === 'Replicate'}
      <Pattern {config} />
    {:else if tab === 'Tab_Here'}
      <Toggle {config} field="Toolbar_Duplicate_Place_at_List_End" label={l('End')} />
    {:else}
      <Toggle {config} field="MapEditor_Keep_World_Position_Across_Maps" label={t('MAP_Keep_World_Position')} />
      <Toggle {config} field="MapEditor_Paste_At_Placement_Orb" label={l('Orb')} />
    {/if}
    <Section title={l('Identity')} bind:open>
      <div class="options">
        <Toggle {config} field={`${prefix}_Increment_Entity_ID`} label={l('Increment')} />
        <Toggle {config} field={`${prefix}_Increment_InstanceID`} label={l('Instance')} />
        <Toggle {config} field={`${prefix}_Increment_PartNames`} label={l('PartNames')} />
        <Toggle {config} field={`${prefix}_Clear_Entity_ID`} label={l('ClearEntityId')} />
        <Toggle {config} field={`${prefix}_Clear_Entity_Group_IDs`} label={l('ClearEntityGroupIds')} />
      </div>
    </Section>
    {#if tab === 'Replicate'}
      <Button primary {disabled} onclick={() => run(replicate(api, view.view))}>{title('Replicate')}</Button>
    {:else}
      <Toggle {config} field="Toolbar_Duplicate_Randomise_Rotation" label={l('Random')} />
      {#if cfg.Toolbar_Duplicate_Randomise_Rotation}
        <Select
          label={l('Axis')}
          value={String(cfg.Toolbar_Duplicate_Randomise_Rotation_Dir)}
          options={axes.map((label, i) => ({ label, value: String(i) }))}
          onselect={(v) => run(config.change({ Toolbar_Duplicate_Randomise_Rotation_Dir: Number(v) }))}
        />
        <span>{l('Range')}</span>
        <NumberSetting {config} field="Toolbar_Duplicate_Randomise_Rotation_Range" min={0} label={l('Range')} />
      {/if}
      {#if tab === 'Tab_Here'}
        <Button primary {disabled} onclick={actions.duplicate}>{title('Duplicate')}</Button>
      {:else}
        <Button primary {disabled} onclick={() => actions.toMap('duplicate')}>
          {t('MAP_Actions_Duplicate_To_Map')}
        </Button>
        <Button {disabled} onclick={actions.copy}>{l('Copy')}</Button>
        <Button disabled={!shared.clipboard.count} onclick={actions.pasteBack}>{l('PasteBack')}</Button>
      {/if}
    {/if}
  </div>
  {#if pick}
    <ToMap how="duplicate" onclose={() => (pick = false)} />
  {/if}
{/if}

<style>
  .tool,
  .options {
    display: grid;
    gap: 0.42rem;
    grid-template-columns: minmax(0, 1fr);
  }
</style>
