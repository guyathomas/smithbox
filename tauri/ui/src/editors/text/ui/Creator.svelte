<!-- Makes a series of entries after the active one, such as those of a weapon's infusions (`TextEntryCreatorTool.cs`). -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import {
    Button,
    Checkbox,
    EmptyState,
    ErrorPanel,
    IconButton,
    Menu,
    NumberField,
    t,
    TextArea,
    TextField,
    tooltip,
  } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { CreatedTexts, TextCreator, TextTemplate } from '../../../bindings/ed-text/ui'
  import { panelOutdated } from './shared.svelte'

  const api = useProject()
  const view = useView()
  const answer = resource(() => api.call('text/creator', { view: view.view }), {
    outdated: (event, value) =>
      event.kind !== 'files-changed' && panelOutdated(api.id, () => view.view)(event, value ?? null),
  })
  const start = $derived(answer.value ?? undefined)
  const templates = resource(() => api.call('text/creator/templates'), {
    outdated: (event) => event.kind === 'locale-changed',
  })

  let first = $state('')
  let amount = $state('12')
  let spacing = $state('100')
  let follows = $state(true)
  let texts = $state<{ text: string; isMade: boolean }[]>([])

  let usesTemplate = $state(true)
  let isPrefix = $state(true)
  // Elden Ring's infusions, as in C#. The first one is the weapon without any
  let template = $state([
    ...['', 'Heavy ', 'Keen ', 'Quality ', 'Fire ', 'Flame Art ', 'Lightning ', 'Sacred ', 'Magic ', 'Cold '],
    ...['Poison ', 'Blood ', 'Occult '],
  ])

  let result = $state.raw<CreatedTexts>()
  let failure = $state.raw<unknown>()

  function take({ id, slots }: TextCreator) {
    first = String(id)
    texts = slots.map(({ text }) => ({ text, isMade: true }))
  }
  // With another entry, not with every change of this one
  let taken: number | undefined
  $effect(() => {
    if (!start || start.isNull || start.entry === taken) return
    const isFirst = taken === undefined
    taken = start.entry
    result = undefined
    if (follows || isFirst) take(start)
    // Another file can have other texts
    else texts = start.slots.map((slot, at) => texts[at] ?? { text: slot.text, isMade: true })
  })

  const whole = (text: string, least = -0x80000000) => {
    const number = /^\s*[+-]?\d+\s*$/.test(text) ? Number(text) : NaN
    return number >= least && number <= 0x7fffffff ? number : undefined
  }
  const numbers = $derived({ first: whole(first), amount: whole(amount, 0), spacing: whole(spacing) })
  const blocked = $derived(
    numbers.amount === undefined
      ? t('TEXT_Creator_Invalid_Amount')
      : numbers.first === undefined || numbers.spacing === undefined
        ? t('PROPS_Invalid_Number', numbers.first === undefined ? first : spacing)
        : false,
  )

  async function create() {
    result = failure = undefined
    try {
      result = await api.call('text/creator/create', {
        view: view.view,
        first: numbers.first ?? 0,
        amount: numbers.amount ?? 0,
        spacing: numbers.spacing ?? 0,
        texts: texts.map(({ text, isMade }) => (isMade ? text : null)),
        template: usesTemplate ? [...template] : [],
        is_prefix: isPrefix,
      })
    } catch (reason) {
      failure = reason
    }
  }

  function use(chosen: TextTemplate) {
    template = chosen.entries.length ? [...chosen.entries] : ['']
    isPrefix = chosen.isPrefix
    spacing = String(chosen.spacing)
    amount = String(chosen.amount)
  }
</script>

{#if answer.error && !start}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if answer.value !== undefined && (!start || start.isNull)}
  <EmptyState title={t(start ? 'TEXT_Creator_Select_Non_Null_First' : 'TEXT_Creator_Select_Entry_First')} />
{:else if start}
  <div class="tool">
    <Button primary disabled={blocked} tip={t('TEXT_Creator_Action_Create_Entries_TT')} onclick={create}>
      {t('TEXT_Creator_Action_Create_Entries')}
    </Button>
    {#if failure}<ErrorPanel error={failure} compact />{/if}
    <div role="status">
      {#if result}
        <p>{t('TEXT_Creator_Result', result.count)}</p>
        {#if result.taken.length}
          <p class="warning">{t('TEXT_Creator_Entries_ID_Collision', result.taken.join(', '))}</p>
        {/if}
      {/if}
    </div>

    <h3>{t('TEXT_Creator_Header_Parameters')}</h3>
    <label {@attach tooltip(t('TEXT_Creator_Header_Base_ID_TT'))}>
      <span>{t('TEXT_Creator_Header_Base_ID')}</span>
      <NumberField value={first} oncommit={(text) => (first = text)} />
    </label>
    <label {@attach tooltip(t('TEXT_Creator_Header_Amount_TT'))}>
      <span>{t('TEXT_Creator_Header_Amount')}</span>
      <NumberField value={amount} oncommit={(text) => (amount = text)} />
    </label>
    <label {@attach tooltip(t('TEXT_Creator_Header_ID_Spacing_TT'))}>
      <span>{t('TEXT_Creator_Header_ID_Spacing')}</span>
      <NumberField value={spacing} oncommit={(text) => (spacing = text)} />
    </label>
    <Checkbox
      checked={follows}
      onchange={(on) => void (follows = on)}
      tip={t('TEXT_Creator_Checkbox_Update_On_Selection_TT')}
    >
      {t('TEXT_Creator_Checkbox_Update_On_Selection')}
    </Checkbox>

    <h3>{t('TEXT_Creator_Header_Entries')}</h3>
    {#each start.slots as slot, at (at)}
      {const own = $derived(texts[at])}
      {const label = $derived(slot.label ?? t('TEXT_Creator_Header_Basic'))}
      {#if own}
        {#if slot.label !== null}
          <Checkbox
            checked={own.isMade}
            onchange={(on) => void (own.isMade = on)}
            tip={t('TEXT_Creator_Checkbox_Create_Slot_TT', slot.label)}
          >
            {t('TEXT_Creator_Checkbox_Create_Slot', slot.label)}
          </Checkbox>
        {:else}
          <span>{label}</span>
        {/if}
        <TextArea
          value={own.text}
          target={at}
          rows={2}
          {label}
          dir="auto"
          disabled={!own.isMade}
          oncommit={(text, at) => {
            const slot = texts[at]
            if (slot) slot.text = text
          }}
        />
      {/if}
    {/each}

    <h3>{t('TEXT_Creator_Header_Incremental_Template')}</h3>
    <p class="hint">{t('TEXT_Creator_Incremental_Template_Hint')}</p>
    <Checkbox
      checked={usesTemplate}
      onchange={(on) => void (usesTemplate = on)}
      tip={t('TEXT_Creator_Template_Enable_TT')}
    >
      {t('TEXT_Creator_Template_Enable')}
    </Checkbox>
    <Checkbox
      checked={isPrefix}
      onchange={(on) => void (isPrefix = on)}
      disabled={!usesTemplate}
      tip={t('TEXT_Creator_Template_Apply_Prefix_TT')}
    >
      {t('TEXT_Creator_Template_Apply_Prefix')}
    </Checkbox>
    <div class="buttons">
      <Menu
        label={t('TEXT_Creator_Template_Modal_Name')}
        items={() => (templates.value ?? []).map((one) => ({ label: one.name, onselect: () => use(one) }))}
      >
        {t('TEXT_Creator_Apply_Template')}
      </Menu>
      <IconButton icon="Plus" label={t('TEXT_Creator_Template_Add_TT')} onclick={() => template.push('')} />
      <IconButton
        icon="Minus"
        label={t('TEXT_Creator_Template_Remove_Action')}
        disabled={template.length < 2}
        onclick={() => template.pop()}
      />
      <Button onclick={() => (template = [''])}>{t('TEXT_Creator_Template_Reset_Action')}</Button>
    </div>
    {#if usesTemplate}
      <div class="template">
        {#each template as text, at (at)}
          <label {@attach tooltip(t('TEXT_Creator_Template_Entry_TT', at))}>
            <span>{at}</span>
            <TextField
              value={text}
              target={at}
              oncommit={(text, at) => (template[at] = text)}
              label={t('TEXT_Creator_Template_Entry_TT', at)}
            />
          </label>
        {/each}
      </div>
    {/if}
  </div>
{/if}

<style>
  .tool,
  .template {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .tool {
    padding: 0.4rem;
  }

  h3,
  p {
    margin: 0;
  }

  h3 {
    padding-top: 0.4rem;
    font-size: inherit;
  }

  label {
    display: grid;
    grid-template-columns: 6rem 1fr;
    align-items: baseline;
    gap: 0.5rem;
  }

  .template label {
    grid-template-columns: 1.5rem 1fr;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .hint {
    color: var(--kit-muted);
  }

  .warning {
    overflow-wrap: anywhere;
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
