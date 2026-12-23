<!-- How a table group is duplicated. The answers are settings, which Ctrl+D uses too. -->
<script lang="ts">
  import { callApp } from '$lib/api'
  import { Checkbox, Dialog, NumberField, t } from '$lib/kit'
  import type { Settings } from '../../../bindings/sb-settings/settings'
  import { wholeNumber } from '../ui_shell_lists/shared'

  let { open = $bindable(), duplicate }: { open: boolean; duplicate: () => Promise<unknown> } = $props()

  const keys = [
    'Param_Toolbar_Duplicate_Offset',
    'Param_Toolbar_Duplicate_Amount',
    'Param_TableGroupView_AllowDuplicateInject',
  ] as const
  let offset = $state('')
  let amount = $state('')
  let joins = $state(false)
  $effect(() => {
    if (!open) return
    void callApp('settings/get', { keys: [...keys] }).then((values: Partial<Settings>) => {
      offset = String(values.Param_Toolbar_Duplicate_Offset ?? 1)
      amount = String(values.Param_Toolbar_Duplicate_Amount ?? 1)
      joins = values.Param_TableGroupView_AllowDuplicateInject ?? false
    })
  })

  const by = $derived(wholeNumber(offset))
  const times = $derived(wholeNumber(amount))
  const blocked = $derived(
    by === undefined || Math.abs(by) > 0x7fffffff || times === undefined || times < 1 || times > 0xffff
      ? t('PARAM_RowWindow_Duplicate_Invalid_Number')
      : false,
  )

  async function apply() {
    await callApp('settings/set', {
      values: {
        Param_Toolbar_Duplicate_Offset: by,
        Param_Toolbar_Duplicate_Amount: times,
        Param_TableGroupView_AllowDuplicateInject: joins,
      },
    })
    await duplicate()
  }
</script>

<Dialog
  bind:open
  title={t('PARAM_TableWindow_Context_Duplicate_Header')}
  apply={t('PARAM_TableWindow_Context_Duplicate_Header')}
  onapply={apply}
  {blocked}
>
  <label>
    <span>{t('PARAM_TableWindow_Duplicate_Offset')}</span>
    <NumberField value={offset} oncommit={(text) => (offset = text)} />
  </label>
  <p>{t('PARAM_TableWindow_Duplicate_Offset_TT')}</p>
  <label>
    <span>{t('PARAM_TableWindow_Duplicate_Amount')}</span>
    <NumberField value={amount} oncommit={(text) => (amount = text)} />
  </label>
  <p>{t('PARAM_TableWindow_Duplicate_Amount_TT')}</p>
  <Checkbox
    checked={joins}
    onchange={(on) => void (joins = on)}
    tip={t('PARAM_TableWindow_Duplicate_Toggle_Unrestricted_TT')}
  >
    {t('PARAM_TableWindow_Duplicate_Toggle_Unrestricted')}
  </Checkbox>
</Dialog>

<style>
  label {
    display: grid;
    grid-template-columns: 5rem 1fr;
    align-items: baseline;
    gap: 0.5rem;
  }

  p {
    margin: 0.4rem 0 0.8rem;
    color: var(--kit-muted);
    white-space: pre-line;
  }
</style>
