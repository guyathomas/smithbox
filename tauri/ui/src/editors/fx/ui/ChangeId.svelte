<!-- Another id for an effect, also in the effects that start it (`DisplayChangeIdPopup`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, Checkbox, Dialog, ErrorPanel, t } from '$lib/kit'
  import { navigate } from '$lib/shell'
  import type { FxIdInfo } from '../../../bindings/ed-fx/ui_list'
  import type { AskedOf } from './dialogs'
  import IdField from './IdField.svelte'
  import Scan from './Scan.svelte'
  import { run, type Effects } from './shared.svelte'

  let { effects, asked, onclose }: { effects: Effects; asked: AskedOf<'change-id'>; onclose: () => void } = $props()

  let open = $state(true)
  let id = $state(untrack(() => asked.id))
  let info = $state.raw<FxIdInfo>()
  let updatesCallers = $state(true)
  const uses = resource(async () => {
    void effects.shared.lookups.round
    return (await effects.api.call('fx/effects/uses', { docs: [asked.effect.doc] }))[0]
  })
  const isScanned = $derived(!!uses.value?.startedBy)
  const params = $derived(uses.value?.params ?? [])
  const blocked = $derived.by(() => {
    if (!info) return t('FX_List_No_Number')
    if (info.isTaken) return t('FX_EffectTree_Extract_Taken')
    return updatesCallers && !isScanned && t('FX_EffectList_Scan_Needed')
  })
  $effect(() => {
    if (!open) onclose()
  })

  function show(command: string) {
    open = false
    run(navigate(command, effects.api.id))
  }
</script>

<Dialog
  bind:open
  title={t('FX_EffectList_Change_Id')}
  apply={t('FX_EffectList_Change_Id_Confirm')}
  cancel={t('FX_EffectTree_Cancel')}
  {blocked}
  onapply={() =>
    effects.api.call('fx/effects/change-id', { view: effects.view.view, doc: asked.effect.doc, id, updatesCallers })}
>
  <div class="fields">
    <p>{t('FX_EffectList_Change_Id_Explain', asked.effect.name, uses.value?.binders ?? 0)}</p>
    <IdField bind:id bind:info wants="free" />
    <Checkbox checked={updatesCallers} onchange={(on) => void (updatesCallers = on)}>
      {t('FX_EffectList_Change_Id_Proxies', uses.value?.startedBy?.length ?? 0)}
    </Checkbox>
    <Scan {effects} />
    {#if uses.error}<ErrorPanel error={uses.error} compact onretry={uses.refresh} />{/if}
    {#if params.length}
      <p class="warning">{t('FX_EffectList_Change_Id_Params', params.length)}</p>
      <ul>
        {#each params as { param, row, rowName, field, command }, at (at)}
          <li><Button plain onclick={() => show(command)}>{param} {row} {rowName} : {field}</Button></li>
        {/each}
      </ul>
    {/if}
    {#if asked.effect.alias}<p class="muted">{t('FX_EffectList_Change_Id_Alias')}</p>{/if}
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

  ul {
    max-height: 9rem;
    margin: 0;
    padding: 0.2rem;
    border: 1px solid var(--kit-line);
    overflow-y: auto;
    list-style: none;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
