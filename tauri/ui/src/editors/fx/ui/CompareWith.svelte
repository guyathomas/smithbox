<!-- With which effect one is compared (`DisplayCompareWithPopup`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { Dialog, t } from '$lib/kit'
  import type { FxIdInfo } from '../../../bindings/ed-fx/ui_list'
  import type { AskedOf, Side } from './dialogs'
  import IdField from './IdField.svelte'

  interface Props {
    asked: AskedOf<'compare-with'>
    oncompare: (doc: Side) => void
    onclose: () => void
  }
  let { asked, oncompare, onclose }: Props = $props()

  let open = $state(true)
  let id = $state(untrack(() => asked.effect.id))
  let info = $state.raw<FxIdInfo>()
  let chosen: Side | undefined
  $effect(() => {
    if (open) return
    if (chosen) oncompare(chosen)
    else onclose()
  })
</script>

<Dialog
  bind:open
  title={t('FX_EffectList_Compare_With')}
  apply={t('FX_EffectList_Compare')}
  cancel={t('FX_EffectTree_Cancel')}
  width={30}
  blocked={!info ? t('FX_List_No_Number') : info.doc === null ? t('FX_EffectList_Missing_Effect', info.name) : false}
  onapply={() => {
    if (info?.doc == null) return false
    chosen = { doc: info.doc, isVanilla: false, name: info.name }
    return true
  }}
>
  <IdField bind:id bind:info wants="effect" label={t('FX_EffectList_Compare_With_Explain', asked.effect.name)} />
</Dialog>
