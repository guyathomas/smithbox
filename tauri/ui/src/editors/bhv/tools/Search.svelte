<!-- Finds records by a field, a kind or bytes (`BhvSearchTool.cs`). -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, finishEdits, Section, Select, t, TextField } from '$lib/kit'
  import type { BhvSearchFor } from '../../../bindings/ed-havok/bhv_ui'
  import { toolsOf } from './state.svelte'
  import ToolPage from './ToolPage.svelte'

  const api = useProject()
  const tools = toolsOf(api.id)
  const { search } = tools
  const { searchFor } = $derived(tools)

  // They depend on the version and the kind of the file
  const fields = resource(() => api.call('bhv/search/fields'), {
    outdated: (event) =>
      event.kind === 'locale-changed' ||
      (event.kind === 'view-changed' &&
        event.project === api.id &&
        event.editor === 'behavior' &&
        event.change === 'Active'),
  })
  const known = $derived(fields.value)
  const field = $derived(known?.find(({ key }) => key === tools.field) ?? known?.[0])
  const missing = $derived(searchFor === 'Field' && known && !field ? t('BHV_SearchTool_Field_Needs_File') : false)

  const kinds = ['Field', 'ConditionType', 'StateId', 'StateKind', 'Bytes'] as const satisfies readonly BhvSearchFor[]
  const tip = $derived(t(searchFor === 'Bytes' ? 'BHV_SearchTool_Bytes_TT' : 'BHV_SearchTool_Value_TT'))

  function start() {
    // With the mouse the field may not have been left yet
    finishEdits()
    const { scope } = search
    const text = tools.texts[searchFor]
    if (!text.trim() || missing) return
    const args = { scope, searchFor, field: searchFor === 'Field' ? (field?.key ?? null) : null, text }
    void search.job.run((options) => api.startTask('bhv/search', args, options))
  }
</script>

<ToolPage tool={search} texts="BHV_SearchTool" scopes={['File', 'Binder', 'Modified', 'All']}>
  <Section title={t('BHV_SearchTool_Mode_Header')} tip={t('BHV_SearchTool_Mode_Header_TT')}>
    <Select
      value={searchFor}
      options={kinds.map((kind) => ({ value: kind, label: t(`BHV_SearchTool_Mode_${kind}`) }))}
      label={t('BHV_SearchTool_Mode_Header')}
      tip={t('BHV_SearchTool_Mode_TT')}
      onselect={(kind) => void (tools.searchFor = kind as BhvSearchFor)}
    />
  </Section>
  <Section title={t('BHV_SearchTool_Value_Header')} tip={t('BHV_SearchTool_Value_Header_TT')}>
    {#if missing}
      <p>{missing}</p>
    {:else}
      {#if searchFor === 'Field' && field}
        <Select
          value={field.key}
          options={(known ?? []).map(({ key, label }) => ({ value: key, label }))}
          label={t('BHV_Column_Field')}
          tip={t('BHV_SearchTool_Field_TT')}
          onselect={(key) => void (tools.field = key)}
        />
      {/if}
      <TextField
        value={tools.texts[searchFor]}
        target={searchFor}
        oncommit={(text, kind) => void (tools.texts[kind] = text)}
        label={t('BHV_SearchTool_Value_Header')}
        placeholder={tip}
      />
    {/if}
  </Section>
  {#snippet buttons(blocked)}
    <Button primary onclick={start} disabled={blocked || missing} tip={t('BHV_SearchTool_Find_TT')}>
      {t('BHV_SearchTool_Find')}
    </Button>
  {/snippet}
</ToolPage>

<style>
  p {
    margin: 0;
    color: var(--kit-muted);
  }
</style>
