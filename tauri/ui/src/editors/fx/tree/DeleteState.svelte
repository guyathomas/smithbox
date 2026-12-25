<!-- What is lost with a state, before it is deleted. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Dialog, t } from '$lib/kit'
  import type { FxTreeEdit } from '../../../bindings/ed-fx/edits'
  import type { FxTreeItem } from '../../../bindings/ed-fx/ui_tree'

  interface Props {
    item: FxTreeItem
    doc: number
    isOlder: boolean
    onapply: (edit: FxTreeEdit) => Promise<unknown>
    onclose: () => void
  }
  let { item, doc, isOlder, onapply, onclose }: Props = $props()

  const api = useProject()
  let open = $state(true)
  const own = $derived(isOlder ? 'FX_Dlse_State' : 'FX_EffectTree_State')
  const into = resource(() => api.call('fx/tree/exits-into', { doc, item: item.item! }))
  const later = $derived(item.count - item.index - 1)
  $effect(() => {
    if (!open) onclose()
  })
</script>

<Dialog
  bind:open
  title={t('FX_EffectTree_State_Delete')}
  apply={t('FX_EffectTree_State_Delete')}
  cancel={t('FX_EffectTree_Cancel')}
  danger
  width={28}
  onapply={() => onapply({ kind: 'delete', item: item.item! })}
>
  <div class="lines">
    <p>{t('FX_EffectTree_State_Delete_Confirm', item.index)}</p>
    {#if into.value}<p class="warning">{t(`${own}_Delete_Into`, into.value, item.index)}</p>{/if}
    {#if later > 0}<p>{t(`${own}_Delete_Renumber`, item.index + 1, item.count - 1)}</p>{/if}
    {#if item.index === 0}<p class="warning">{t('FX_EffectTree_State_Delete_Start')}</p>{/if}
  </div>
</Dialog>

<style>
  .lines {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  p {
    margin: 0;
  }

  .warning {
    color: var(--kit-warning);
  }
</style>
