<!-- Moves a node to a new effect, which a Proxy node in its place starts. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Dialog, ErrorPanel, t } from '$lib/kit'
  import type { FxTreeEdit } from '../../../bindings/ed-fx/edits'
  import type { FxIdInfo } from '../../../bindings/ed-fx/ui_list'
  import type { FxTreeItem } from '../../../bindings/ed-fx/ui_tree'
  import IdField from '../ui/IdField.svelte'

  interface Props {
    item: FxTreeItem
    doc: number
    onapply: (edit: FxTreeEdit) => Promise<unknown>
    onclose: () => void
  }
  let { item, doc, onapply, onclose }: Props = $props()

  const api = useProject()
  let open = $state(true)
  let id = $state<number>()
  let known = $state.raw<FxIdInfo>()
  const info = resource(async () => {
    const [proxy, binders] = await Promise.all([
      api.call('fx/tree/proxy', { doc, item: item.item! }),
      api.call('fx/effects/in-binders', { docs: [doc] }),
    ])
    return { proxy, names: binders.map(({ path }) => path.split('/').at(-1)!) }
  })
  $effect(() => {
    if (info.value && id === undefined) id = info.value.proxy.freeId ?? 0
  })
  const blocked = $derived.by(() => {
    if (!info.value || !known) return t('FX_List_No_Number')
    return known.isTaken && t('FX_EffectTree_Extract_Taken')
  })
  $effect(() => {
    if (!open) onclose()
  })
</script>

<Dialog
  bind:open
  title={t('FX_EffectTree_Extract')}
  apply={t('FX_EffectTree_Extract_Confirm')}
  cancel={t('FX_EffectTree_Cancel')}
  width={34}
  {blocked}
  onapply={() => onapply({ kind: 'extract', node: item.item!, id: id! })}
>
  {#if info.error}
    <ErrorPanel error={info.error} compact />
  {:else if info.value}
    {const { proxy, names } = $derived(info.value)}
    <div class="lines">
      <p>{t('FX_EffectTree_Extract_Explain', item.name)}</p>
      {#if id !== undefined}
        <IdField bind:id bind:info={known} wants="free" label={t('FX_EffectTree_Extract_Id')} />
      {/if}
      <p>
        {t(
          'FX_EffectTree_Extract_Binders',
          names.length,
          names.slice(0, 4).join(', ') + (names.length > 4 ? ', ...' : ''),
        )}
      </p>
      {#each proxy.differences as difference (difference)}
        <p class="warning">{t(`FX_EffectTree_Proxy_Diff_${difference}`)}</p>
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
