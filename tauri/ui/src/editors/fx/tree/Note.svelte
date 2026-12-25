<!-- The note of a node. Notes are kept with the project. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { useProject } from '$lib/api'
  import { Dialog, t, TextArea } from '$lib/kit'
  import type { FxTreeItem } from '../../../bindings/ed-fx/ui_tree'

  let { item, doc, onclose }: { item: FxTreeItem; doc: number; onclose: () => void } = $props()

  const api = useProject()
  let open = $state(true)
  let note = $state(untrack(() => item.note))
  $effect(() => {
    if (!open) onclose()
  })
</script>

<Dialog
  bind:open
  title={t('FX_EffectTree_Edit_Note')}
  apply={t('FX_EffectTree_Save')}
  cancel={t('FX_EffectTree_Cancel')}
  width={28}
  onapply={() => api.call('fx/notes/set', { doc, node: item.item!, text: note })}
>
  <TextArea
    value={note}
    label={t('FX_EffectTree_Edit_Note')}
    rows={6}
    maxlength={1024}
    oncommit={(typed) => void (note = typed)}
  />
  <p>{t('FX_EffectTree_Note_Hint')}</p>
</Dialog>

<style>
  p {
    margin: 0.5rem 0 0;
    color: var(--kit-muted);
  }
</style>
