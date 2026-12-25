<!-- Puts the nodes of the effect that a Proxy node starts in its place. First what plays otherwise then. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Dialog, ErrorPanel, t } from '$lib/kit'
  import type { FxTreeEdit } from '../../../bindings/ed-fx/edits'
  import type { FxTreeItem } from '../../../bindings/ed-fx/ui_tree'

  interface Props {
    item: FxTreeItem
    doc: number
    onapply: (edit: FxTreeEdit) => Promise<unknown>
    onclose: () => void
  }
  let { item, doc, onapply, onclose }: Props = $props()

  const api = useProject()
  let open = $state(true)
  const info = resource(() => api.call('fx/tree/proxy', { doc, item: item.item! }))
  $effect(() => {
    if (!open) onclose()
  })
</script>

<Dialog
  bind:open
  title={t('FX_EffectTree_Inline_Proxy')}
  apply={t('FX_EffectTree_Inline_Proxy')}
  cancel={t('FX_EffectTree_Cancel')}
  width={34}
  blocked={!info.value && t('KIT_Loading')}
  onapply={() => onapply({ kind: 'inlineProxy', node: item.item! })}
>
  {#if info.error}
    <ErrorPanel error={info.error} compact />
  {:else if info.value}
    <div class="lines">
      <p>{t('FX_EffectTree_Inline_Confirm', item.proxy?.name ?? '', info.value.nodes)}</p>
      {#each info.value.differences as difference (difference)}
        <p class="warning">{t(`FX_EffectTree_Proxy_Diff_${difference}`)}</p>
      {:else}
        <p>{t('FX_EffectTree_Inline_Same')}</p>
      {/each}
    </div>
  {/if}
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
