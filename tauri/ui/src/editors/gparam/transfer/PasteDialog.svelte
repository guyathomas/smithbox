<!-- Paste Special, and Import: how the data goes into the selection, and what comes of it. -->
<script lang="ts">
  import { resource, type ProjectApi } from '$lib/api'
  import { Checkbox, Dialog, Select, t } from '$lib/kit'
  import type { GparamLoaded } from '../../../bindings/ed-gparam/transfer'
  import { panelOutdated, settingsOf } from '../ui/shared.svelte'
  import { apply } from './actions.svelte'
  import { modeOf, modeOptions, modeSettings, modeTip, saveMode } from './modes'
  import Result from './Result.svelte'
  import Section from '../search_massedit/Section.svelte'

  interface Props {
    api: ProjectApi
    view: number
    loaded: GparamLoaded
    /** From a file. */
    isImport: boolean
    onclose: () => void
  }

  let { api, view, loaded, isImport, onclose }: Props = $props()

  let open = $state(true)
  $effect(() => {
    if (!open) onclose()
  })

  const settings = settingsOf(modeSettings)
  /** Undefined as long as the user chose none. */
  let chosen = $state<number>()
  const mode = $derived(chosen ?? modeOf(loaded.kind, settings.values))
  let isDefault = $state(false)

  const check = resource(() => api.call('gparam/transfer/check', { view, place: 'Paste', mode }), {
    outdated: (event) => panelOutdated(api.id, () => view)(event, null),
  })

  async function paste() {
    // Not the answer for the mode before
    const now = await api.call('gparam/transfer/check', { view, place: 'Paste', mode })
    if (!(await apply(api, view, 'Paste', loaded, now, mode))) return false
    if (isDefault) await saveMode(loaded.kind, mode)
  }

  function cancel() {
    void api.call('gparam/transfer/clear', { view, place: 'Paste' }).catch(() => {})
  }
</script>

<Dialog
  bind:open
  title={t(isImport ? 'GPARAM_Transfer_Import_Title' : 'GPARAM_Transfer_Paste_Special_Title')}
  apply={t('GPARAM_Transfer_Paste_Special_Apply')}
  cancel={t('GPARAM_Transfer_Paste_Special_Cancel')}
  blocked={check.value?.error ?? false}
  onapply={paste}
  oncancel={cancel}
  width={34}
>
  <div class="parts">
    <Section
      title={t('GPARAM_Transfer_Paste_Special_Clipboard_Header')}
      tip={t('GPARAM_Transfer_Paste_Special_Clipboard_Header_TT')}
    >
      <p class="lines">{loaded.description}</p>
    </Section>
    <Section
      title={t('GPARAM_Transfer_Paste_Special_Mode_Header')}
      tip={t('GPARAM_Transfer_Paste_Special_Mode_Header_TT')}
    >
      <Select
        value={String(mode)}
        options={modeOptions(loaded.kind)}
        onselect={(mode) => void (chosen = Number(mode))}
        label={t('GPARAM_Transfer_Paste_Special_Mode_Header')}
        tip={modeTip(loaded.kind, mode)}
      />
      <Checkbox
        checked={isDefault}
        onchange={(on) => void (isDefault = on)}
        tip={t('GPARAM_Transfer_Paste_Special_Save_Default_TT')}
      >
        {t('GPARAM_Transfer_Paste_Special_Save_Default')}
      </Checkbox>
    </Section>
    <Section
      title={t('GPARAM_Transfer_Paste_Special_Result_Header')}
      tip={t('GPARAM_Transfer_Paste_Special_Result_Header_TT')}
    >
      <Result check={check.value} />
    </Section>
  </div>
</Dialog>

<style>
  .parts {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
  }

  .lines {
    white-space: pre-line;
  }
</style>
