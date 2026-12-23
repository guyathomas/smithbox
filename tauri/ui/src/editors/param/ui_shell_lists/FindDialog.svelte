<!-- Goes to the row with an ID (`ParamFindMenu.cs`). -->
<script lang="ts">
  import { Dialog, NumberField, t } from '$lib/kit'
  import { wholeNumber } from './shared'

  let {
    open = $bindable(),
    find,
  }: {
    open: boolean
    /** Selects the row. False when there is none. */
    find: (id: number) => Promise<boolean>
  } = $props()

  let id = $state('')
  let missing = $state<number>()
  $effect.pre(() => {
    if (open) [id, missing] = ['', undefined]
  })

  async function go(text: string) {
    id = text
    const number = wholeNumber(text)
    missing = undefined
    if (number === undefined) return
    // No row can have it
    if (number < -0x80000000 || number > 0x7fffffff) return void (missing = number)
    if (await find(number)) open = false
    else missing = number
  }
  const problem = $derived.by(() => {
    if (missing !== undefined) return t('PARAM_RowWindow_Find_Row_Missing', missing)
    return id && wholeNumber(id) === undefined ? t('PARAM_RowWindow_Find_Row_Invalid') : undefined
  })
</script>

<!-- One field, so it goes there when the field is left -->
<Dialog bind:open title={t('PARAM_RowWindow_Find_Row')} width={22}>
  <NumberField value={id} oncommit={go} error={problem} label={t('PARAM_RowWindow_Col_ID')} />
</Dialog>
