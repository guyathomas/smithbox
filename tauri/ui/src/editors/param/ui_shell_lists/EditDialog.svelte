<!-- The ID and the name of the selected rows. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { Dialog, NumberField, t, TextField } from '$lib/kit'

  interface Props {
    /** Whose values are there at first. Without one the dialog is closed. */
    row: ListRow | undefined
    count: number
    onclose: () => void
    /** Only what was changed. */
    onapply: (values: { id?: string; name?: string }) => Promise<unknown>
  }

  let { row, count, onclose, onapply }: Props = $props()

  let id = $state('')
  let name = $state('')
  $effect.pre(() => {
    if (row) [id = '', name = ''] = row.cells
  })

  async function apply() {
    const [oldId, oldName] = row?.cells ?? []
    await onapply({ ...(id !== oldId && { id }), ...(name !== oldName && { name }) })
    onclose()
  }
</script>

<Dialog
  bind:open={() => !!row, (open) => !open && onclose()}
  title={t('PARAM_RowWindow_Edit_Row_Title', count)}
  onapply={apply}
>
  <p>{t('PARAM_RowWindow_Edit_Row_Hint')}</p>
  <label>
    <span>{t('PARAM_RowWindow_Col_ID')}</span>
    <NumberField value={id} oncommit={(text) => (id = text)} />
  </label>
  {#if count > 1 && id !== row?.cells[0]}
    <p class="warning" role="alert">{t('PARAM_RowWindow_Context_Same_ID_Warning', count)}</p>
  {/if}
  <label>
    <span>{t('PARAM_RowWindow_Col_Name')}</span>
    <TextField value={name} oncommit={(text) => (name = text)} />
  </label>
</Dialog>

<style>
  p {
    margin: 0 0 0.5rem;
  }

  label {
    display: grid;
    grid-template-columns: 5rem 1fr;
    align-items: baseline;
    gap: 0.5rem;
    margin-bottom: 0.4rem;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
