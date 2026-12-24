<!-- The ID and the text of the active entry, with those that belong to it (`TextContents.cs`). -->
<script lang="ts">
  import { untrack } from 'svelte'
  import { ApiError, resource } from '$lib/api'
  import { Button, EmptyState, ErrorPanel, Menu, NumberField, t, tooltip } from '$lib/kit'
  import type { TextEntry } from '../../../bindings/ed-text/text_core'
  import { contentsCog, settingKeys } from './menus'
  import { run, settingsOf, useText } from './shared.svelte'
  import TextBox from './TextBox.svelte'

  const text = useText()
  const { api, view } = text
  const panel = $derived(text.panel)
  const settings = settingsOf(settingKeys)
  const active = $derived(panel?.active ?? null)

  const answer = resource(() => (active === null ? Promise.resolve(null) : api.call('text/entry', { entry: active })), {
    outdated: (event, value) =>
      event.kind === 'locale-changed' || (event.kind === 'doc-changed' && text.outdated(event, value)),
  })
  /** The one before stays until the next is there. */
  const details = $derived(active === null ? null : answer.value)
  const isGrouped = $derived(settings.values.TextEditor_Text_Entry_Enable_Grouped_Entries !== false)

  interface Slot {
    key: string
    label: string
    isTitle: boolean
    fmg: number
    entry: TextEntry | null
  }
  const slots = $derived.by<Slot[]>(() => {
    if (!details) return []
    if (isGrouped && details.group.length) {
      return details.group.map(({ fmg, meaning, label, entry }, at) => ({
        key: `${at}/${meaning}`,
        label,
        isTitle: meaning === 'Title',
        fmg,
        entry,
      }))
    }
    const label = t('TEXT_Contents_Column_Header_Text')
    return [{ key: 'own', label, isTitle: false, fmg: details.fmg, entry: details.entry }]
  })

  const hasReference = $derived(settings.values.TextEditor_Contents_Show_Reference ?? false)
  const reference = resource(
    () =>
      hasReference && active !== null ? api.call('text/view/reference', { view: view.view }) : Promise.resolve(null),
    // The other text can be of any file
    { outdated: (event) => text.outdated(event, null) },
  )
  let reading: number | undefined
  $effect(() => {
    const unread = reference.value?.unread
    if (unread == null || unread === reading) return
    reading = unread
    run(api.startTask('text/read', { containers: [unread] }).done.finally(() => untrack(reference.refresh)))
  })

  const languages = resource(() => api.call('text/languages'), {
    outdated: (event) => event.kind === 'locale-changed',
  })

  async function setId(typed: string, entry: number) {
    const id = Number(typed)
    if (!/^\s*[+-]?\d+\s*$/.test(typed) || Math.abs(id) > 0x7fffffff) {
      throw new ApiError({ code: 'Invalid', message: t('PROPS_Invalid_Number', typed), details: null })
    }
    await api.call('text/entry/set-id', { view: view.view, entry, id, grouped: null })
  }
  const setText = (text: string, entry: number) =>
    api.call('text/entry/set-text', { view: view.view, changes: [{ entry, text }] })
  const add = (fmg: number, id: number) =>
    run(api.call('text/entry/add', { view: view.view, entries: [{ fmg, id, text: '' }] }))
</script>

{#snippet other(entry: TextEntry)}
  {const source = $derived(reference.value?.source ?? '')}
  {const found = $derived(reference.value?.texts.find((text) => text.entry === entry.entry))}
  {#if found}
    <p class="reference" dir="auto" {@attach tooltip(t('TEXT_Reference_Cell_TT', source))}>{found.text ?? '<null>'}</p>
  {:else if reference.value && reference.value.unread === null}
    <p class="reference missing">{t('TEXT_Reference_Not_Found', source)}</p>
  {/if}
{/snippet}

{#if (answer.error && !answer.value) || (text.answer.error && !panel)}
  <ErrorPanel error={answer.error ?? text.answer.error} onretry={() => (answer.refresh(), text.answer.refresh())} />
{:else if panel}
  <div class="panel">
    <div class="top">
      <Menu
        icon="Cogs"
        label={t('TEXT_CogMenu_TT')}
        items={() => contentsCog(settings.values, settings.set, languages.value ?? [])}
      />
    </div>
    {#if active === null}
      <EmptyState title={t('TEXT_Contents_Choose_Entry')} />
    {:else if details}
      <div class={['fields', hasReference && 'with-reference']}>
        <span>{t('TEXT_Contents_Column_Header_ID')}</span>
        <NumberField
          value={String(details.entry.id)}
          target={details.entry.entry}
          oncommit={setId}
          label={t('TEXT_Contents_Column_Header_ID')}
        />
        {#if hasReference}<span></span>{/if}
        {#each slots as slot (slot.key)}
          <span>{slot.label}</span>
          {#if slot.entry}
            <TextBox
              entry={slot.entry}
              label={slot.label}
              rows={slot.isTitle ? 1 : 3}
              wraps={settings.values.TextEditor_Contents_Wrap_Text ?? false}
              previews={settings.values.TextEditor_Contents_Show_Text_Preview ?? false}
              oncommit={setText}
            />
            {#if hasReference}<div class="other">{@render other(slot.entry)}</div>{/if}
          {:else}
            <div>
              <Button icon="Plus" onclick={() => add(slot.fmg, details.entry.id)}>
                {t('TEXT_Contents_Add_Group_Entry', slot.label)}
              </Button>
            </div>
            {#if hasReference}<span></span>{/if}
          {/if}
        {/each}
      </div>
    {/if}
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .top {
    display: flex;
    padding: 0.3rem;
  }

  .fields {
    display: grid;
    flex: 1;
    grid-template-columns: max-content minmax(0, 1fr);
    align-content: start;
    align-items: start;
    gap: 0.5rem 0.6rem;
    min-height: 0;
    padding: 0.3rem 0.6rem 0.6rem;
    overflow: auto;
  }

  .fields > span {
    padding-top: 0.25rem;
  }

  .with-reference {
    grid-template-columns: max-content minmax(0, 1fr) minmax(0, 1fr);
  }

  .other {
    min-width: 0;
  }

  .reference {
    margin: 0;
    padding: 0.25rem 0;
    line-height: 1.35;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
    user-select: text;
  }

  .missing {
    color: var(--kit-muted);
  }
</style>
