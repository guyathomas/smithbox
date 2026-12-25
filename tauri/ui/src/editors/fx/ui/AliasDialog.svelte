<!-- The alias of an effect, which is saved at once (`DisplayAliasPopup`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { Dialog, t, TextField } from '$lib/kit'
  import type { AskedOf } from './dialogs'
  import type { Effects } from './shared.svelte'

  let { effects, asked, onclose }: { effects: Effects; asked: AskedOf<'alias'>; onclose: () => void } = $props()

  let open = $state(true)
  let name = $state(untrack(() => asked.effect.alias))
  $effect(() => {
    if (!open) onclose()
  })
</script>

<Dialog
  bind:open
  title={t('FX_EffectList_Edit_Alias')}
  apply={t('FX_EffectList_Alias_Save')}
  cancel={t('FX_EffectTree_Cancel')}
  width={28}
  onapply={() => effects.api.startTask('fx/effects/set-alias', { doc: asked.effect.doc, name: name.trim() }).done}
>
  <p>{t('FX_EffectList_Alias_Explain', asked.effect.name)}</p>
  <TextField value={name} label={t('FX_EffectList_Edit_Alias')} oncommit={(typed) => void (name = typed)} />
</Dialog>

<style>
  p {
    margin: 0 0 0.5rem;
  }
</style>
