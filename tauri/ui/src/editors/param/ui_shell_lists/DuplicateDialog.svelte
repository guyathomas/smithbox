<!-- How rows are duplicated. The answers are settings, which Ctrl+D uses too. -->
<script lang="ts">
  import { callApp } from '$lib/api'
  import { Checkbox, Dialog, NumberField, t } from '$lib/kit'
  import type { DuplicateOptions } from '../../../bindings/ed-param/edit_core'
  import type { Settings } from '../../../bindings/sb-settings/settings'
  import { wholeNumber } from './shared'

  interface Props {
    open: boolean
    /** Without them it says nothing about references. */
    options?: DuplicateOptions
    duplicate: () => Promise<unknown>
  }

  let { open = $bindable(), options, duplicate }: Props = $props()

  const kinds = ['Attack', 'Bullet', 'Behavior', 'SpEffect', 'Source'] as const
  type Kind = (typeof kinds)[number]
  const settingOf = (kind: Kind) => `Param_Toolbar_Duplicate_Affect${kind}Field` as const

  let offset = $state('')
  let amount = $state('')
  let moved = $state<Partial<Record<Kind, boolean>>>({})

  $effect(() => {
    if (!open) return
    const keys = ['Param_Toolbar_Duplicate_Offset', 'Param_Toolbar_Duplicate_Amount', ...kinds.map(settingOf)] as const
    void callApp('settings/get', { keys: [...keys] }).then((values: Partial<Settings>) => {
      offset = String(values.Param_Toolbar_Duplicate_Offset ?? 1)
      amount = String(values.Param_Toolbar_Duplicate_Amount ?? 1)
      moved = Object.fromEntries(kinds.map((kind) => [kind, values[settingOf(kind)] ?? false]))
    })
  })

  const there = $derived(kinds.filter((kind) => options?.fields.some((field) => field.kinds.includes(kind))))
  const fields = $derived(options?.fields.filter((field) => field.kinds.some((kind) => moved[kind as Kind])) ?? [])
  const by = $derived(wholeNumber(offset))
  const times = $derived(wholeNumber(amount))
  const blocked = $derived(
    by === undefined || Math.abs(by) > 0x7fffffff || times === undefined || times < 1 || times > 0xffff
      ? t('PARAM_RowWindow_Duplicate_Invalid_Number')
      : false,
  )

  async function apply() {
    await callApp('settings/set', {
      values: {
        Param_Toolbar_Duplicate_Offset: by,
        Param_Toolbar_Duplicate_Amount: times,
        ...Object.fromEntries(kinds.map((kind) => [settingOf(kind), moved[kind] ?? false])),
      },
    })
    await duplicate()
  }
</script>

<Dialog
  bind:open
  title={t('PARAM_RowWindow_Context_Duplicate_Header')}
  apply={t('PARAM_RowWindow_Context_Duplicate_Header')}
  onapply={apply}
  {blocked}
>
  <label>
    <span>{t('PARAM_RowWindow_Context_DuplicateOffset')}</span>
    <NumberField value={offset} oncommit={(text) => (offset = text)} />
  </label>
  <p class="hint">{t('PARAM_RowWindow_Context_DuplicateOffset_TT')}</p>
  <label>
    <span>{t('PARAM_RowWindow_Context_DuplicateAmount')}</span>
    <NumberField value={amount} oncommit={(text) => (amount = text)} />
  </label>
  <p class="hint">{t('PARAM_RowWindow_Context_DuplicateAmount_TT')}</p>
  {#if there.length}
    <p>{t('PARAM_Duplicate_Reference_Header')}</p>
    {#each there as kind (kind)}
      <div>
        <Checkbox checked={moved[kind] ?? false} onchange={(on) => void (moved[kind] = on)}>
          {t(`PARAM_Duplicate_Reference_${kind}`)}
        </Checkbox>
      </div>
    {/each}
    {#if fields.length}
      <p>
        {by ? t('PARAM_Duplicate_Reference_Preview', by) : t('PARAM_Duplicate_Reference_Offset_Zero')}
        {#if by}<br />{fields.map((field) => field.field).join(', ')}{/if}
      </p>
    {/if}
  {:else if options}
    <p class="hint">{t('PARAM_Duplicate_Reference_None')}</p>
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
    margin: 0.4rem 0;
  }

  .hint {
    color: var(--kit-muted);
    white-space: pre-line;
  }
</style>
