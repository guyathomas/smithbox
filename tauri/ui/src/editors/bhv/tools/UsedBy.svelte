<!-- Finds what refers to an animation or a row of a param (`BhvUsedByTool.cs`). -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, finishEdits, NumberField, Section, Select, t } from '$lib/kit'
  import type { BhvReference, BhvRefKind } from '../../../bindings/ed-havok/bhv_ui'
  import { toolsOf } from './state.svelte'
  import ToolPage from './ToolPage.svelte'

  const api = useProject()
  const tools = toolsOf(api.id)
  const { usedBy } = tools

  const selected = resource(() => api.call('bhv/used-by/selected'), {
    outdated: (event) =>
      (event.kind === 'doc-changed' && event.project === api.id) ||
      (event.kind === 'view-changed' && event.project === api.id && event.editor === 'behavior'),
  })

  const kinds = ['TaeAnimation', 'ChangeStateMatrixParam', 'SpEffectParam'] as const satisfies readonly BhvRefKind[]

  function setId(text: string) {
    const id = Number(text)
    if (!text.trim() || !Number.isInteger(id) || Math.abs(id) > 0x7fffffff) {
      throw new Error(t('PROPS_Invalid_Value', text))
    }
    tools.id = id
  }

  function find(reference: BhvReference) {
    const { scope } = usedBy
    void usedBy.job.run((options) => api.startTask('bhv/used-by', { scope, reference }, options))
  }
  function start() {
    // With the mouse the field may not have been left yet
    finishEdits()
    find({ kind: tools.reference, id: tools.id })
  }
  function findSelected() {
    const reference = selected.value
    if (!reference) return
    tools.reference = reference.kind
    tools.id = reference.id
    find(reference)
  }
</script>

<ToolPage tool={usedBy} texts="BHV_UsedByTool" scopes={['File', 'Binder', 'All']}>
  <Section title={t('BHV_UsedByTool_Reference_Header')} tip={t('BHV_UsedByTool_Reference_Header_TT')}>
    <Select
      value={tools.reference}
      options={kinds.map((kind) => ({ value: kind, label: t(`BHV_UsedByTool_Kind_${kind}`) }))}
      label={t('BHV_UsedByTool_Reference_Header')}
      tip={t('BHV_UsedByTool_Kind_TT')}
      onselect={(kind) => void (tools.reference = kind as BhvRefKind)}
    />
    <NumberField
      value={String(tools.id)}
      oncommit={async (text) => setId(text)}
      label={t('BHV_Properties_ID')}
      placeholder={t('BHV_UsedByTool_Value_TT')}
    />
  </Section>
  {#snippet buttons(blocked)}
    <Button primary onclick={start} disabled={blocked} tip={t('BHV_UsedByTool_Find_TT')}>
      {t('BHV_UsedByTool_Find')}
    </Button>
    <Button onclick={findSelected} disabled={blocked || !selected.value} tip={t('BHV_UsedByTool_From_Selection_TT')}>
      {t('BHV_UsedByTool_From_Selection')}
    </Button>
  {/snippet}
</ToolPage>
