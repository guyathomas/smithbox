<!-- Which binders some effects are in (`DisplayBindersPopup`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { Dialog, t } from '$lib/kit'
  import BinderTicks, { ticked } from './BinderTicks.svelte'
  import type { AskedOf } from './dialogs'
  import type { Effects } from './shared.svelte'

  let { effects, asked, onclose }: { effects: Effects; asked: AskedOf<'binders'>; onclose: () => void } = $props()

  let open = $state(true)
  let ticks = $state.raw(untrack(() => asked.ticks))
  const total = $derived(asked.effects.length)
  $effect(() => {
    if (!open) onclose()
  })

  const apply = () =>
    effects.api.call('fx/effects/set-binders', {
      view: effects.view.view,
      docs: asked.effects.map(({ doc }) => doc),
      all: ticked(ticks).filter((path) => ticks[path] === total),
      kept: ticked(ticks).filter((path) => ticks[path] !== total),
    })
</script>

<Dialog
  bind:open
  title={t('FX_EffectList_Binders')}
  apply={t('FX_EffectList_Apply')}
  cancel={t('FX_EffectTree_Cancel')}
  blocked={ticked(ticks).length ? false : t('FX_EffectList_Binders_None')}
  onapply={apply}
>
  <div class="fields">
    <p>
      {total === 1
        ? t('FX_EffectList_Binders_Explain', asked.effects[0]?.name)
        : t('FX_EffectList_Binders_Explain_Many', total)}
    </p>
    <BinderTicks bind:ticks {total} />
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
