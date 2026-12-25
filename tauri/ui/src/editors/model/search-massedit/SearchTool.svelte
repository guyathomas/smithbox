<!-- Finds models, and the objects in them, by their names, fields and values (`ModelSearchTool.cs`). -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { t, Tabs } from '$lib/kit'
  import { useView } from '$lib/shell'
  import Search from './Search.svelte'
  import { formsOf } from './state.svelte'

  const api = useProject()
  const view = useView()
  const forms = $derived(formsOf(api.id, view.view))
</script>

<Tabs
  label={t('EDITOR_Tool_Search')}
  tabs={[
    { id: 'Local', label: t('EDITOR_Search_Tab_Local') },
    { id: 'Global', label: t('EDITOR_Search_Tab_Global') },
  ]}
  bind:selected={() => forms.mode, (mode) => (forms.mode = mode as 'Local' | 'Global')}
>
  {#snippet children(mode)}
    <Search {forms} form={forms.searches[mode as 'Local' | 'Global']} />
  {/snippet}
</Tabs>
