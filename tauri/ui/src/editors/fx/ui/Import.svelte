<!-- An effect from a file, as a new one or in place of another's contents (`DisplayImportPopup`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { Checkbox, Dialog, t } from '$lib/kit'
  import type { FxIdInfo } from '../../../bindings/ed-fx/ui_list'
  import BinderTicks, { ticked } from './BinderTicks.svelte'
  import type { AskedOf } from './dialogs'
  import IdField from './IdField.svelte'
  import type { Effects } from './shared.svelte'

  interface Props {
    effects: Effects
    asked: AskedOf<'import'>
    /** `.fxr` */
    extension: string
    onclose: () => void
  }
  let { effects, asked, extension, onclose }: Props = $props()

  let open = $state(true)
  let id = $state(untrack(() => asked.info.id))
  let info = $state.raw<FxIdInfo>()
  let wantsReplace = $state(untrack(() => asked.info.exists))
  let ticks = $state.raw(untrack(() => Object.fromEntries(asked.info.binders.map((path) => [path, 1]))))
  const exists = $derived(!!info && info.doc !== null)
  // The fields stay as they are while a number is looked up
  let replaces = $state(untrack(() => asked.info.exists))
  $effect(() => {
    if (info) replaces = exists && wantsReplace
  })
  const blocked = $derived.by(() => {
    if (asked.info.isRefused) return asked.info.warning ?? ''
    if (!info) return t('FX_List_No_Number')
    if (replaces) return !exists && t('FX_EffectList_Missing_Effect', info.name)
    if (info.isTaken) return t('FX_EffectTree_Extract_Taken')
    return ticked(ticks).length ? false : t('FX_EffectList_Binders_None')
  })
  $effect(() => {
    if (!open) onclose()
  })
</script>

<Dialog
  bind:open
  title={t('FX_EffectList_Import', extension)}
  apply={t('FX_EffectList_Import_Confirm')}
  cancel={t('FX_EffectTree_Cancel')}
  {blocked}
  onapply={() =>
    effects.api.startTask('fx/import/run', {
      view: effects.view.view,
      path: asked.path,
      id,
      replaces,
      binders: ticked(ticks),
    }).done}
>
  <div class="fields">
    <p>{t('FX_EffectList_Import_Explain', asked.info.name)}</p>
    {#if asked.info.warning}<p class="warning" role="alert">{asked.info.warning}</p>{/if}
    {#if exists}
      <Checkbox checked={replaces} onchange={(on) => void (wantsReplace = on)}>
        {t('FX_EffectList_Import_Replace')}
      </Checkbox>
    {/if}
    <IdField bind:id bind:info wants={replaces ? 'effect' : 'free'} />
    {#if replaces}
      {#if info}<p>{t('FX_EffectList_Import_Replace_Explain', info.name)}</p>{/if}
    {:else}
      <span>{t('FX_EffectList_Duplicate_Binders')}</span>
      <BinderTicks bind:ticks total={1} />
    {/if}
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
    overflow-wrap: anywhere;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
