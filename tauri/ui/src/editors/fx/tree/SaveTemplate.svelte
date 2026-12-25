<!-- Saves a node with everything below it for this project. -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource, useProject } from '$lib/api'
  import { Dialog, t, TextField } from '$lib/kit'
  import type { FxTreeItem } from '../../../bindings/ed-fx/ui_tree'

  interface Props {
    item: FxTreeItem
    doc: number
    onsaved: () => Promise<void>
    onclose: () => void
  }
  let { item, doc, onsaved, onclose }: Props = $props()

  const api = useProject()
  let open = $state(true)
  let name = $state(untrack(() => item.name))
  const exists = resource(() =>
    name.trim() ? api.call('fx/templates/exists', { name: name.trim() }) : Promise.resolve(false),
  )
  $effect(() => {
    if (!open) onclose()
  })
</script>

<Dialog
  bind:open
  title={t('FX_EffectTree_Save_Template')}
  apply={t('FX_EffectTree_Save')}
  cancel={t('FX_EffectTree_Cancel')}
  width={26}
  blocked={!name.trim() && t('FX_EffectTree_Template_Name')}
  onapply={() => api.call('fx/templates/save', { doc, node: item.item!, name: name.trim() }).then(onsaved)}
>
  <!-- While it is typed, so that Save isn't disabled until the field is left -->
  <label oninput={(event) => (name = (event.target as HTMLInputElement).value)}>
    <span>{t('FX_EffectTree_Template_Name')}</span>
    <TextField value={name} oncommit={(typed) => void (name = typed)} />
  </label>
  {#if exists.value}<p class="warning">{t('FX_EffectTree_Template_Exists')}</p>{/if}
</Dialog>

<style>
  label {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .warning {
    margin: 0.5rem 0 0;
    color: var(--kit-warning);
  }
</style>
