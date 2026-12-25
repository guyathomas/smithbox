<!-- The selected record: its fields, what is known of its raw data, and the bytes (`BhvProperties.cs`). -->
<script lang="ts">
  import { EmptyState, ErrorPanel, IconButton, t, type MenuItem } from '$lib/kit'
  import { PropertyGrid } from '$lib/props'
  import { navigate } from '$lib/shell'
  import Header from './Header.svelte'
  import { onOff } from './menus'
  import { run, useBhv, useSettings } from './shared.svelte'

  const bhv = useBhv()
  const { api, view, answer } = bhv
  const settings = useSettings()
  const info = $derived(answer.value)
  const file = $derived(info?.file)
  const title = $derived(t('BHV_Window_Properties'))
  const object = $derived(info?.target?.object)
  const target = $derived(object === undefined ? undefined : { source: 'bhv/object', objects: [object] })

  const cog = (): MenuItem[] => [
    onOff(settings, 'BehaviorEditor_Properties_Show_Hex', 'BHV_View_Toggle_Hex'),
    '-',
    {
      label: t('BHV_StructureList_File'),
      tip: t('BHV_StructureList_File_TT'),
      onselect: () => file && bhv.select(file.doc),
    },
  ]
  let open = $state<string[]>([])
</script>

{#if answer.error && !info}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if info && (!file || !target)}
  <EmptyState title={t('BHV_Label_Select_File')} />
{:else if file && target}
  <div class="page">
    <Header {title} {cog}>
      <IconButton
        icon="Code"
        label={t('BHV_View_Toggle_Hex')}
        tip={t('BHV_View_Toggle_Hex_TT')}
        pressed={settings.values.BehaviorEditor_Properties_Show_Hex ?? false}
        onclick={() =>
          settings.set({ BehaviorEditor_Properties_Show_Hex: !settings.values.BehaviorEditor_Properties_Show_Hex })}
      />
      <span class="file kit-cut">{`${file.binder} / ${file.name}${file.isUnsaved ? '*' : ''}`}</span>
    </Header>
    {#if file.version !== 12}<p class="old">{t('BHV_Properties_Old_Version', file.version)}</p>{/if}
    <div class="grid">
      <PropertyGrid
        {target}
        history={view.history}
        label={title}
        onnavigate={(command) => run(navigate(command, api.id))}
        bind:open
      />
    </div>
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .file {
    align-self: center;
    min-width: 0;
    color: var(--kit-muted);
  }

  .old {
    margin: 0;
    padding: 0 0.5rem 0.3rem;
    color: var(--ImGui_Warning_Text_Color);
  }

  .grid {
    flex: 1 1 0;
    min-height: 0;
    border-top: 1px solid var(--kit-line);
  }
</style>
