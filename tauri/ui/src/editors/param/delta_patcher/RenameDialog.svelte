<!-- The name and the tag of a patch. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { Dialog, t, TextField } from '$lib/kit'

  interface Props {
    /** The one of the list. Without one the dialog is closed. */
    file: ListRow | undefined
    rename: (file: number, name: string, tag: string) => Promise<unknown>
    onclose: () => void
  }

  let { file, rename, onclose }: Props = $props()

  let name = $derived(file?.cells[1] ?? '')
  let tag = $derived(file?.cells[2] ?? '')
</script>

<Dialog
  bind:open={() => !!file, (open) => !open && onclose()}
  title={t('PARAM_DeltaPatcher_ImportContext_Header_Edit')}
  apply={t('PARAM_DeltaPatcher_ImportContext_Action_Update')}
  onapply={() => file && rename(file.id, name, tag)}
>
  <label>
    <span>{t('PARAM_DeltaPatcher_ImportContext_Name')}</span>
    <TextField value={name} oncommit={(text) => void (name = text)} />
  </label>
  <label>
    <span>{t('PARAM_DeltaPatcher_ImportContext_Tag')}</span>
    <TextField value={tag} oncommit={(text) => void (tag = text)} />
  </label>
</Dialog>

<style>
  label {
    display: grid;
    grid-template-columns: 5rem 1fr;
    align-items: baseline;
    gap: 0.5rem;
    margin-bottom: 0.4rem;
  }
</style>
