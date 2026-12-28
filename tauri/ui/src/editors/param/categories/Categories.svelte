<!-- Project categories and their positions in the Param list. -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, Combo, confirm, ErrorPanel, finishEdits, IconButton, Select, t, TextField } from '$lib/kit'
  import type { ParamCategoryItem, ParamCategoryPosition } from '../../../bindings/ed-param/categories'
  import Section from '../finders_compare/Section.svelte'
  import { categories } from './state.svelte'

  const state = categories(useProject())
  const panel = $derived(state.panel)
  const selected = $derived(panel?.items.find((item) => item.key === state.selected))
  const positions = $derived([
    { value: 'Top', label: t('PARAM_ListCat_Checkbox_Force_Top') },
    { value: 'Normal', label: t('PARAM_Category_Normal') },
    { value: 'Bottom', label: t('PARAM_ListCat_Checkbox_Force_Bottom') },
  ])

  void state.load()

  const nameOf = (entry: ParamCategoryItem) => entry.name || entry.key
  async function remove(entry: ParamCategoryItem) {
    if (!panel) return
    const revision = panel.revision
    const title = t('PARAM_ListCat_Action_Delete_Entry')
    if (
      await confirm({ title, text: t('PARAM_Category_Confirm_Delete', nameOf(entry)), accept: title, danger: true })
    ) {
      await state.run({ kind: 'Delete', key: entry.key }, revision)
    }
  }
  async function replace(kind: 'Restore' | 'Import') {
    if (!panel) return
    const revision = panel.revision
    const restore = kind === 'Restore'
    const title = restore ? t('PARAM_ListCat_Action_Restore') : t('PARAM_Category_Import')
    const text = restore
      ? t('PARAM_Category_Confirm_Restore', panel.projectFiles)
      : t('PARAM_Category_Confirm_Import', panel.legacy.length, panel.legacy.filter((item) => item.custom).length)
    if (await confirm({ title, text, accept: title, danger: true })) await state.run({ kind }, revision)
  }
  function save() {
    finishEdits()
    void state.save()
  }
</script>

<div class="categories" aria-busy={state.busy}>
  {#if state.error}
    <ErrorPanel error={state.error} compact />
  {/if}
  {#if !panel}
    {#if !state.busy}
      <Button onclick={state.load}>{t('PARAM_Category_Reload')}</Button>
    {:else}
      <p role="status">{t('PARAM_Category_Loading')}</p>
    {/if}
  {:else if state.draft}
    {const draft = $derived(state.draft)}
    <Section title={draft.key === null ? t('PARAM_ListCat_NewEntry_Header') : t('PARAM_ListCat_EditEntry_Header')}>
      <span>{t('PARAM_Category_Name', panel.language)}</span>
      <TextField
        label={t('PARAM_Category_Name', panel.language)}
        value={draft.name}
        maxlength={255}
        disabled={state.busy}
        oncommit={(name) => (draft.name = name)}
      />
      <span>{t('PARAM_Category_Position')}</span>
      <Select
        value={draft.position}
        label={t('PARAM_Category_Position')}
        options={positions}
        disabled={state.busy}
        onselect={(value) => (draft.position = value as ParamCategoryPosition)}
      />
    </Section>
    <Section title={t('PARAM_ListCat_Entry_Header_Parameters')}>
      <Combo
        value=""
        label={t('PARAM_Find_Target_Add')}
        placeholder={t('PARAM_Find_Target_Add')}
        typed={(name) => ({ value: name, label: t('PARAM_Category_Use_Name', name) })}
        options={async () =>
          panel.params.filter((name) => !draft.params.includes(name)).map((name) => ({ value: name, label: name }))}
        disabled={state.busy}
        onselect={(name) => {
          if (!draft.params.includes(name)) draft.params.push(name)
        }}
      />
      {#if draft.params.length}
        <ul class="targets">
          {#each draft.params as param, index}
            <li>
              <span class="kit-cut">{param}</span>
              <IconButton
                plain
                icon="Times"
                label={t('PARAM_Find_Target_Remove', param)}
                disabled={state.busy}
                onclick={() => draft.params.splice(index, 1)}
              />
            </li>
          {/each}
        </ul>
      {:else}
        <p>{t('PARAM_Category_No_Params')}</p>
      {/if}
      <div class="actions">
        <Button primary onclick={save} disabled={state.busy} tip={t('PARAM_ListCat_Action_Save_TT')}>
          {t('PARAM_ListCat_Action_Save')}
        </Button>
        <Button
          disabled={state.busy}
          onclick={() => {
            state.draft = undefined
            void state.load()
          }}
        >
          {t('INTERFACE_Message_Box_Cancel')}
        </Button>
      </div>
    </Section>
  {:else}
    <p>{t('PARAM_ListCat_Hint')}</p>
    {#if !panel.additions}<p class="notice">{t('PARAM_Category_Additions_Disabled')}</p>{/if}
    {#if panel.overrides}<p class="notice">{t('PARAM_Category_Overrides')}</p>{/if}
    {#if !panel.display}<p class="notice">{t('PARAM_Category_Display_Disabled')}</p>{/if}
    <Section title={t('PARAM_ListCat_Header_List')}>
      {#if panel.items.length}
        <div class="choices">
          {#each panel.items as entry (entry.key)}
            <Button
              plain
              aria-pressed={entry.key === state.selected}
              onclick={() => (state.selected = entry.key)}
              tip={entry.key}
            >
              <span class="kit-cut">{nameOf(entry)}</span>
              <span class="count">{entry.params.length}</span>
            </Button>
          {/each}
        </div>
        {#if selected}
          <p>
            {selected.custom ? t('PARAM_Category_Custom') : t('PARAM_Category_Bundled')} · {positions.find(
              (p) => p.value === selected.position,
            )?.label}
          </p>
          {#if selected.params.length}
            <p class="preview">{selected.params.join(', ')}</p>
          {:else}
            <p>{t('PARAM_Category_No_Params')}</p>
          {/if}
        {/if}
      {:else}
        <p>{t('PARAM_ListCat_No_Categories')}</p>
      {/if}
      <div class="actions">
        <Button primary disabled={state.busy || !panel.additions} onclick={() => state.edit()}>
          {t('PARAM_ListCat_Action_Create_Entry')}
        </Button>
        {#if selected}
          {const entry = $derived(selected)}
          <Button disabled={state.busy || !panel.additions} onclick={() => state.edit(entry)}>
            {t('PARAM_ListCat_Action_Edit_Entry')}
          </Button>
          <Button disabled={state.busy || !panel.additions} onclick={() => remove(entry)}>
            {t('PARAM_ListCat_Action_Delete_Entry')}
          </Button>
        {/if}
      </div>
    </Section>
    {#if panel.legacyProblem}
      <ErrorPanel error={t('PARAM_Category_Legacy_Problem', panel.legacyProblem)} compact />
    {:else if panel.legacy.length}
      <Section title={t('PARAM_Category_Legacy')}>
        <p>{t('PARAM_Category_Import_Hint')}</p>
        <p class="preview">{panel.legacy.map(nameOf).join(', ')}</p>
        <Button disabled={state.busy || !panel.additions} onclick={() => replace('Import')}>
          {t('PARAM_Category_Import')}
        </Button>
      </Section>
    {/if}
    <Section title={t('PARAM_ListCat_Header_Actions')}>
      <div class="actions">
        <Button disabled={state.busy} onclick={state.load}>{t('PARAM_Category_Reload')}</Button>
        <Button
          disabled={state.busy || !panel.projectFiles}
          tip={t('PARAM_ListCat_Action_Restore_TT')}
          onclick={() => replace('Restore')}
        >
          {t('PARAM_ListCat_Action_Restore')}
        </Button>
      </div>
    </Section>
  {/if}
</div>

<style>
  .categories {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
    min-width: 0;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
  .choices,
  .targets {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    overflow: auto;
    max-height: 15rem;
    list-style: none;
    padding: 0;
    margin: 0;
  }
  .choices :global(button),
  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
    min-width: 0;
  }
  .choices :global(button[aria-pressed='true']) {
    background: var(--kit-selected);
  }
  p,
  .count {
    margin: 0;
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }
  .preview {
    max-height: 5.5rem;
    overflow: auto;
  }
  .notice {
    color: var(--kit-warning);
  }
</style>
