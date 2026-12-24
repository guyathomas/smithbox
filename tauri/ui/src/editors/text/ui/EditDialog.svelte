<!-- Changes the texts of all selected entries at once (`TextBulkEditPopup.cs`). -->
<script lang="ts">
  import type { ProjectApi } from '$lib/api'
  import { Checkbox, Dialog, Select, t, TextArea, TextField } from '$lib/kit'
  import type { BulkTextEdit } from '../../../bindings/ed-text/ui'

  interface Props {
    open: boolean
    api: ProjectApi
    view: number
    selected: number
  }

  let { open = $bindable(), api, view, selected }: Props = $props()

  const modes = ['Set', 'Prefix', 'Suffix', 'Replace'] as const
  // They stay for the next time
  let mode = $state<(typeof modes)[number]>('Set')
  let text = $state('')
  let replacement = $state('')
  let ignoresCase = $state(false)

  const label = $derived(
    {
      Set: 'TEXT_BulkEdit_Label_Text',
      Prefix: 'TEXT_BulkEdit_Label_Prefix',
      Suffix: 'TEXT_BulkEdit_Label_Suffix',
      Replace: 'TEXT_BulkEdit_Label_Find',
    }[mode],
  )
  const edit = (): BulkTextEdit =>
    mode === 'Replace' ? { kind: mode, find: text, with: replacement, ignore_case: ignoresCase } : { kind: mode, text }
</script>

<Dialog
  bind:open
  title={t('TEXT_BulkEdit_Header', selected)}
  apply={t('TEXT_BulkEdit_Apply')}
  cancel={t('TEXT_BulkEdit_Cancel')}
  blocked={mode === 'Replace' && !text && t('TEXT_BulkEdit_Find_Empty')}
  onapply={() => api.call('text/selection/edit', { view, with: edit() })}
>
  <div class="fields">
    <Select
      value={mode}
      options={modes.map((value) => ({ value, label: t(`TEXT_BulkEdit_Mode_${value}`) }))}
      onselect={(value) => void (mode = value as typeof mode)}
      label={t('TEXT_BulkEdit_Header', selected)}
    />
    <span>{t(label)}</span>
    {#if mode === 'Set'}
      <TextArea value={text} oncommit={(now) => (text = now)} label={t(label)} dir="auto" />
    {:else}
      <TextField value={text} oncommit={(now) => (text = now)} label={t(label)} dir="auto" />
    {/if}
    {#if mode === 'Replace'}
      <span>{t('TEXT_BulkEdit_Label_Replace')}</span>
      <TextField
        value={replacement}
        oncommit={(now) => (replacement = now)}
        label={t('TEXT_BulkEdit_Label_Replace')}
        dir="auto"
      />
      <Checkbox checked={ignoresCase} onchange={(on) => void (ignoresCase = on)}>
        {t('TEXT_BulkEdit_Ignore_Case')}
      </Checkbox>
    {/if}
  </div>
</Dialog>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }
</style>
