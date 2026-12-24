<!-- Copies of the selected entries at IDs that are higher by an offset (`TextDuplicatePopup.cs`). -->
<script lang="ts">
  import type { ProjectApi } from '$lib/api'
  import { Checkbox, Dialog, NumberField, t, tooltip } from '$lib/kit'

  let { open = $bindable(), api, view }: { open: boolean; api: ProjectApi; view: number } = $props()

  // They stay for the next time
  let offset = $state('')
  let amount = $state('1')
  let adjusts = $state(true)

  const whole = (text: string) => (/^\s*[+-]?\d+\s*$/.test(text) ? Number(text) : undefined)
  const by = $derived(whole(offset))
  const count = $derived(whole(amount))
</script>

<Dialog
  bind:open
  title={t('TEXT_Duplicate_By_Action')}
  apply={t('TEXT_DuplicateModal_Action_Submit')}
  blocked={by === undefined || Math.abs(by) > 0x7fffffff
    ? t('TEXT_DuplicateModal_Invalid_Offset')
    : count === undefined
      ? t('PROPS_Invalid_Number', amount)
      : false}
  onapply={() =>
    api.call('text/selection/duplicate-by', { view, offset: by ?? 0, amount: Math.max(1, count ?? 1), adjusts })}
>
  <label {@attach tooltip(t('TEXT_DuplicateModal_Offset_Input_TT'))}>
    <span>{t('TEXT_DuplicateModal_Offset_Input')}</span>
    <NumberField value={offset} oncommit={(text) => (offset = text)} />
  </label>
  <label {@attach tooltip(t('TEXT_DuplicateModal_Amount_Input_TT'))}>
    <span>{t('TEXT_DuplicateModal_Amount_Input')}</span>
    <NumberField value={amount} oncommit={(text) => (amount = text)} />
  </label>
  <Checkbox
    checked={adjusts}
    onchange={(on) => void (adjusts = on)}
    tip={t('TEXT_DuplicateModal_Checkbox_Auto_Adjust_TT')}
  >
    {t('TEXT_DuplicateModal_Checkbox_Auto_Adjust')}
  </Checkbox>
</Dialog>

<style>
  label {
    display: grid;
    grid-template-columns: 6rem 1fr;
    align-items: baseline;
    gap: 0.5rem;
    margin-bottom: 0.4rem;
  }
</style>
