<!-- A copy of an effect with an id of its own (`DisplayDuplicatePopup`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { Dialog, t } from '$lib/kit'
  import type { FxIdInfo } from '../../../bindings/ed-fx/ui_list'
  import BinderTicks, { ticked } from './BinderTicks.svelte'
  import type { AskedOf } from './dialogs'
  import IdField from './IdField.svelte'
  import type { Effects } from './shared.svelte'

  let { effects, asked, onclose }: { effects: Effects; asked: AskedOf<'duplicate'>; onclose: () => void } = $props()

  let open = $state(true)
  let id = $state(untrack(() => asked.id))
  let info = $state.raw<FxIdInfo>()
  let ticks = $state.raw(untrack(() => Object.fromEntries(asked.binders.map((path) => [path, 1]))))
  const blocked = $derived.by(() => {
    if (!info) return t('FX_List_No_Number')
    if (info.isTaken) return t('FX_EffectTree_Extract_Taken')
    return ticked(ticks).length ? false : t('FX_EffectList_Binders_None')
  })
  $effect(() => {
    if (!open) onclose()
  })
</script>

<Dialog
  bind:open
  title={t('FX_EffectList_Duplicate')}
  apply={t('FX_EffectList_Duplicate_Confirm')}
  cancel={t('FX_EffectTree_Cancel')}
  {blocked}
  onapply={() =>
    effects.api.call('fx/effects/duplicate', {
      view: effects.view.view,
      doc: asked.effect.doc,
      id,
      binders: ticked(ticks),
    })}
>
  <div class="fields">
    <p>{t('FX_EffectList_Duplicate_Explain', asked.effect.name)}</p>
    <IdField bind:id bind:info wants="free" />
    <span>{t('FX_EffectList_Duplicate_Binders')}</span>
    <BinderTicks bind:ticks total={1} />
  </div>
</Dialog>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }

  p {
    margin: 0;
  }
</style>
