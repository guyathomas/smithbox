<!-- Which field to follow, and whether to append to or replace a name. -->
<script lang="ts">
  import { Checkbox, Combo, t, TextField } from '$lib/kit'
  import type { FieldChoice } from '../../../bindings/ed-param/data_transfer'
  import Section from './Section.svelte'
  import { targetOf, type NamesDraft } from './state.svelte'

  let { draft, fields }: { draft: NamesDraft; fields?: FieldChoice[] } = $props()
</script>

{#if fields?.length}
  <Section title={t('PARAM_RowNameManip_TargetField')} tip={t('PARAM_RowNameManip_TargetField_TT')}>
    <Combo
      value={targetOf(draft, fields)}
      label={t('PARAM_RowNameManip_TargetField')}
      options={fields.map(({ path, label }) => ({ value: path, label }))}
      onselect={(field) => void (draft.target = field)}
    />
  </Section>
{/if}
<div>
  <Checkbox
    checked={draft.append}
    tip={t('PARAM_RowNameManip_AppendName_TT')}
    onchange={(on) => void (draft.append = on)}
  >
    {t('PARAM_RowNameManip_AppendName')}
  </Checkbox>
</div>
{#if draft.append}
  <Section title={t('PARAM_RowNameManip_AppendPrefix')} tip={t('PARAM_RowNameManip_AppendPrefix_TT')}>
    <TextField
      value={draft.prefix}
      label={t('PARAM_RowNameManip_AppendPrefix')}
      oncommit={(text) => void (draft.prefix = text)}
    />
  </Section>
{/if}
