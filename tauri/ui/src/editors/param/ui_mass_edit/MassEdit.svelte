<!-- The mass edit tools of a view (`MassEditToolMenu.cs`): scripts, templates for them, and finding and editing without the
     language. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { t, Tabs } from '$lib/kit'
  import { useView } from '$lib/shell'
  import Palette from './Palette.svelte'
  import { pageOf } from './state.svelte'
  import Structured from './Structured.svelte'
  import Templates from './Templates.svelte'

  const api = useProject()
  const view = useView()
  const page = $derived(pageOf(api.id, view.view))
</script>

<Tabs
  label={t('PARAM_Tools_Header_Mass_Edit')}
  tabs={[
    { id: 'palette', label: t('PARAM_MassEdit_Tab_Command_Palette') },
    { id: 'templates', label: t('PARAM_MassEdit_Tab_Templates') },
    { id: 'structured', label: t('PARAM_MassEdit_Tab_Structured'), tip: t('PARAM_MassEdit_Tab_Structured_TT') },
  ]}
  bind:selected={page.tab}
>
  {#snippet children(tab)}
    {#if tab === 'palette'}
      <Palette {page} />
    {:else if tab === 'templates'}
      <Templates {page} />
    {:else}
      <Structured {page} />
    {/if}
  {/snippet}
</Tabs>
