<!-- Which field has the alias, and where its name goes. -->
<script lang="ts">
  import { Checkbox, Combo, t, TextField } from '$lib/kit'
  import type { FieldChoice } from '../../../bindings/ed-param/data_transfer'
  import Section from './Section.svelte'
  import { aliasOf, type NamesDraft } from './state.svelte'

  let { draft, fields }: { draft: NamesDraft; fields: FieldChoice[] } = $props()
</script>

<Section title={t('PARAM_RowNameManip_TargetField')} tip={t('PARAM_RowNameManip_TargetField_TT')}>
  {#if fields.length}
    <Combo
      value={aliasOf(draft, { aliasFields: fields })}
      label={t('PARAM_RowNameManip_TargetField')}
      options={fields.map(({ path, label }) => ({ value: path, label }))}
      onselect={(field) => void (draft.alias = field)}
    />
  {:else}
    <p>{t('PARAM_RowNames_No_Alias_Fields')}</p>
  {/if}
</Section>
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

<style>
  p {
    margin: 0;
  }
</style>
