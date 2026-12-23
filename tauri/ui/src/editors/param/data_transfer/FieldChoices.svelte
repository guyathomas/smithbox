<!-- Which fields an export has. The name of the row is one of them. -->
<script lang="ts">
  import { Button, Checkbox, Rows, t } from '$lib/kit'
  import type { FieldChoice } from '../../../bindings/ed-param/data_transfer'
  import Section from './Section.svelte'
  import { NAME, type CsvDraft } from './state.svelte'

  let { draft, fields }: { draft: CsvDraft; fields: FieldChoice[] } = $props()

  const all = $derived([{ path: NAME, label: t('PARAM_DataTransfer_Export_Row_Name') }, ...fields])
  const title = t('PARAM_DataTransfer_Header_Field_Selector')

  function set(path: string, on: boolean) {
    if (on) draft.leftOut.delete(path)
    else draft.leftOut.add(path)
  }
</script>

<Section {title} tip={t('PARAM_DataTransfer_Header_Field_Selector_TT')} bind:open={draft.showFields}>
  <div class="buttons">
    <Button onclick={() => draft.leftOut.clear()}>{t('PARAM_DataTransfer_FieldSelector_Toggle_All')}</Button>
    <Button onclick={() => all.forEach(({ path }) => set(path, false))}>
      {t('PARAM_DataTransfer_FieldSelector_Clear_All')}
    </Button>
  </div>
  <div class="list">
    <Rows count={all.length} key={(index) => all[index]!.path} rowHeight={1.6} role="group" aria-label={title}>
      {#snippet row(index)}
        {const field = $derived(all[index]!)}
        <span class="field">
          <Checkbox checked={!draft.leftOut.has(field.path)} onchange={(on) => set(field.path, on)}>
            {field.label}
          </Checkbox>
        </span>
      {/snippet}
    </Rows>
  </div>
</Section>

<style>
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .list {
    display: flex;
    flex-direction: column;
    height: 14rem;
    border: 1px solid var(--kit-line);
  }

  .field {
    padding-left: 0.4rem;
  }
</style>
