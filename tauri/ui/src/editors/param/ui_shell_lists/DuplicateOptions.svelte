<!-- The row and table editors share the settings used by the Duplicate shortcut. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { ApiError, callApp } from '$lib/api'
  import { Dialog, ErrorPanel, NumberField, t } from '$lib/kit'
  import type { SettingsChange } from '$lib/settings'
  import { wholeNumber } from './shared'

  interface Props {
    open: boolean
    table?: boolean
    keys: readonly (keyof SettingsChange)[]
    read: (settings: SettingsChange) => void
    changes: () => SettingsChange
    duplicate: () => Promise<unknown>
    children: Snippet<[number | undefined]>
  }

  let { open = $bindable(), table = false, keys, read, changes, duplicate, children }: Props = $props()
  let offset = $state('')
  let amount = $state('')
  let ready = $state(false)
  let error = $state.raw<ApiError>()
  let retry = $state(0)
  let first = $state<ReturnType<typeof NumberField>>()

  // Do not expose editable defaults until the request finishes. Opening a second
  // dialog must also invalidate the first one's answer, including a late error.
  $effect.pre(() => {
    ready = false
    error = undefined
    if (!open) return
    void retry
    let active = true
    const selected = ['Param_Toolbar_Duplicate_Offset', 'Param_Toolbar_Duplicate_Amount', ...keys]
    void callApp('settings/get', { keys: selected })
      .then((settings: SettingsChange) => {
        if (!active) return
        offset = String(settings.Param_Toolbar_Duplicate_Offset ?? 1)
        amount = String(settings.Param_Toolbar_Duplicate_Amount ?? 1)
        read(settings)
        ready = true
      })
      .catch((reason) => {
        if (active) error = ApiError.from(reason)
      })
    return () => {
      active = false
    }
  })

  $effect(() => first?.focus())

  const title = $derived(
    t(table ? 'PARAM_TableWindow_Context_Duplicate_Header' : 'PARAM_RowWindow_Context_Duplicate_Header'),
  )
  const offsetKey = $derived(table ? 'PARAM_TableWindow_Duplicate_Offset' : 'PARAM_RowWindow_Context_DuplicateOffset')
  const amountKey = $derived(table ? 'PARAM_TableWindow_Duplicate_Amount' : 'PARAM_RowWindow_Context_DuplicateAmount')
  const by = $derived(wholeNumber(offset))
  const times = $derived(wholeNumber(amount))
  const invalid = $derived(
    by === undefined || by < -0x80000000 || by > 0x7fffffff || times === undefined || times < 1 || times > 0xffff,
  )

  async function apply() {
    if (!ready || invalid) return false
    await callApp('settings/set', {
      values: {
        ...changes(),
        Param_Toolbar_Duplicate_Offset: by,
        Param_Toolbar_Duplicate_Amount: times,
      },
    })
    await duplicate()
  }
</script>

<Dialog
  bind:open
  {title}
  apply={title}
  onapply={ready ? apply : undefined}
  cancel={t('INTERFACE_Message_Box_Cancel')}
  blocked={invalid && t('PARAM_RowWindow_Duplicate_Invalid_Number')}
>
  {#if error}
    <ErrorPanel {error} onretry={() => retry++} />
  {:else if !ready}
    <p role="status">{t('KIT_Loading')}</p>
  {:else}
    <label>
      <span>{t(offsetKey)}</span>
      <NumberField bind:this={first} value={offset} oncommit={(text) => (offset = text)} />
    </label>
    <p>{t(offsetKey + '_TT')}</p>
    <label>
      <span>{t(amountKey)}</span>
      <NumberField value={amount} oncommit={(text) => (amount = text)} />
    </label>
    <p>{t(amountKey + '_TT')}</p>
    {@render children(by)}
  {/if}
</Dialog>

<style>
  label {
    display: grid;
    grid-template-columns: 5rem 1fr;
    align-items: baseline;
    gap: 0.5rem;
  }

  p {
    margin: 0.4rem 0 0.8rem;
    color: var(--kit-muted);
    white-space: pre-line;
  }
</style>
