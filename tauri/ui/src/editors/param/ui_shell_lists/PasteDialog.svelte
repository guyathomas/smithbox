<!-- Where the copied rows go (`ParamPasteMenu.cs`). They only fit the param they were copied from. -->
<script lang="ts">
  import { Button, Checkbox, Dialog, NumberField, t } from '$lib/kit'
  import type { ClipboardInfo, PastePlace } from '../../../bindings/ed-param/edit_core'
  import { settingsOf, wholeNumber } from './shared'

  interface Shown {
    param: number | null
    paramName: string
    /** A stay param that is shown instead. */
    stay?: string | null
    /** How many rows are selected. */
    selected: number
  }

  interface Props {
    open: boolean
    /** What was copied. Null when nothing was. */
    clipboard: ClipboardInfo | null
    panel: Shown | undefined
    paste: (place: PastePlace, select: boolean) => Promise<unknown>
    /** Left out: the param that the rows are of can't be shown here. */
    show?: (param: number) => Promise<unknown>
  }

  let { open = $bindable(), clipboard, panel, paste, show }: Props = $props()

  const settings = settingsOf(['Param_PasteAfterSelection', 'Param_PasteThenSelect'])
  const after = $derived(settings.values.Param_PasteAfterSelection ?? false)
  const select = $derived(settings.values.Param_PasteThenSelect ?? true)

  /** As it was typed. The ID is this plus the lowest one that was copied. */
  let offset = $state('0')
  let row = $state('0')
  let last: ClipboardInfo | null = null
  $effect.pre(() => {
    // The offset stays for the next paste of the same rows
    if (clipboard && JSON.stringify(clipboard) !== JSON.stringify(last)) {
      offset = '0'
      row = String(clipboard.minId)
    }
    last = clipboard
  })

  function setRow(text: string) {
    row = text
    const number = wholeNumber(text)
    if (number !== undefined && clipboard) offset = String(number - clipboard.minId)
  }

  function setOffset(text: string) {
    offset = text
    const number = wholeNumber(text)
    if (number !== undefined && clipboard) row = String(clipboard.minId + number)
  }

  const fits = $derived(!!clipboard && panel?.param === clipboard.param)
  const ids = $derived.by(() => {
    const by = wholeNumber(offset)
    if (!clipboard || by === undefined || wholeNumber(row) === undefined) return undefined
    return { first: clipboard.minId + by, last: clipboard.maxId + by }
  })
  const problem = $derived.by(() => {
    if (after) return panel?.selected ? undefined : t('PARAM_PasteMenu_No_Selection_Exists')
    if (!ids) return t('PARAM_PasteMenu_Invalid_Number')
    if (ids.first < -0x80000000 || ids.last > 0x7fffffff) return t('PARAM_PasteMenu_ID_Out_Of_Range')
    return undefined
  })

  const apply = () =>
    paste(after ? { kind: 'AfterSelection' } : { kind: 'Offset', offset: String(wholeNumber(offset)) }, select)
</script>

<Dialog
  bind:open
  title={t('PARAM_Menubar_Action_Paste')}
  apply={t('PARAM_PasteMenu_Action_Submit')}
  onapply={fits ? apply : undefined}
  blocked={problem}
>
  {#if !clipboard}
    <p>{t('PARAM_PasteMenu_Clipboard_Empty')}</p>
  {:else}
    <p>{t('PARAM_PasteMenu_Target', clipboard.count, clipboard.name)}</p>
    {#if !fits}
      <p class="warning">
        {t('PARAM_PasteMenu_Different_Param', clipboard.name, panel?.stay ?? (panel?.paramName || '-'))}
      </p>
      {#if show}
        <Button onclick={() => show(clipboard.param)}>{t('PARAM_PasteMenu_Action_Go_To_Param', clipboard.name)}</Button>
      {/if}
    {:else}
      <div>
        <Checkbox checked={select} onchange={(on) => settings.set({ Param_PasteThenSelect: on })}>
          {t('PARAM_PasteMenu_Checkbox_Select_New_Rows')}
        </Checkbox>
      </div>
      <div>
        <Checkbox checked={after} onchange={(on) => settings.set({ Param_PasteAfterSelection: on })}>
          {t('PARAM_PasteMenu_Checkbox_Paste_After_Selection')}
        </Checkbox>
      </div>
      {#if !after}
        <label>
          <span>{t('PARAM_PasteMenu_Row_Title')}</span>
          <NumberField value={row} oncommit={setRow} />
        </label>
        <label>
          <span>{t('PARAM_PasteMenu_Offset_Title')}</span>
          <NumberField value={offset} oncommit={setOffset} />
        </label>
      {/if}
      {#if problem}
        <p class="warning" role="alert">{problem}</p>
      {:else if ids && !after}
        <p role="status">
          {ids.first === ids.last
            ? t('PARAM_PasteMenu_Resulting_ID', ids.first)
            : t('PARAM_PasteMenu_Resulting_IDs', ids.first, ids.last)}
        </p>
      {/if}
    {/if}
  {/if}
</Dialog>

<style>
  p {
    margin: 0.4rem 0;
  }

  label {
    display: grid;
    grid-template-columns: 5rem 1fr;
    align-items: baseline;
    gap: 0.5rem;
    margin-top: 0.4rem;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
