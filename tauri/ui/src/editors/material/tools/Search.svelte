<!-- Finds materials, and params and textures in them, and edits all that were found together (`MatSearchTool.cs`). -->
<script lang="ts">
  import { Button, Checkbox, onEnter, Progress, Rows, Section, Select, t, TextField, tooltip } from '$lib/kit'
  import type { Comparison, MassEdit, MaterialQuery, ValueOperation } from '../../../bindings/ed-material/analysis'
  import { run, SearchForm, useMaterials } from '../ui/shared.svelte'

  const materials = useMaterials()
  const { api, view } = materials
  const panel = $derived(materials.panel)
  const form = materials.shared.searchOf(view.view)
  const query = $derived(form.query)

  const scopes = [
    ['All', 'MAT_SearchTool_Scope_All'],
    ['Binder', 'MAT_SearchTool_Scope_Binder'],
  ] as const
  const comparisons: Comparison[] = ['contains', 'equals', 'lessThan', 'greaterThan']
  const operations: ValueOperation[] = ['set', 'add', 'multiply']
  const upper = (text: string) => text[0]!.toUpperCase() + text.slice(1)

  const hasBinder = $derived(panel?.binder != null)
  const hasAny = $derived(
    [query.material, query.shader, query.entry, query.value, query.path].some((text) => text.trim()),
  )
  const canSearch = $derived(hasAny && (form.scope === 'All' || hasBinder))

  /** Everything given to the last search, which is asked again after an edit. */
  let last: { binder: number | null; query: MaterialQuery } | undefined

  async function search(what = { binder: form.scope === 'All' ? null : (panel?.binder ?? null), query: { ...query } }) {
    last = what
    const { entry, value, path } = what.query
    const ofEntries = [entry, value, path].some((text) => text.trim() !== '')
    await form.job.run((options) => {
      const task = api.startTask('material/search', { view: view.view, ...what }, options)
      void task.done.then(
        (results) => (form.found = { ...results, ofEntries }),
        () => undefined,
      )
      return task
    })
  }
  function start() {
    if (!canSearch) return
    form.message = ''
    void search()
  }
  function clear() {
    form.job.cancel()
    form.query = SearchForm.blank()
    form.found = undefined
    form.message = ''
  }

  async function edited(done: Promise<MassEdit>) {
    const { changed, skipped } = await done
    form.message = t('MAT_SearchTool_Applied', changed, skipped)
    // The results show the new values
    if (last) await search(last)
  }
  const editValues = () =>
    run(
      edited(
        api.call('material/search/edit-values', { view: view.view, operation: form.operation, input: form.value }),
      ),
    )
  const editPaths = () =>
    run(edited(api.call('material/search/edit-paths', { view: view.view, find: form.find, replace: form.replace })))

  /** While it is typed: a button that needs the text must not wait until the field is left. */
  const typed = (set: (text: string) => void) => (event: Event) => set((event.target as HTMLInputElement).value)

  const hits = $derived(form.found?.hits ?? [])
  const isEditable = $derived(!!form.found?.ofEntries && !form.job.running)
</script>

{#snippet field(key: string, name: 'material' | 'shader' | 'entry' | 'value' | 'path')}
  <div
    {@attach tooltip({ text: t(`${key}_TT`), wide: true })}
    onkeydowncapture={onEnter(start)}
    oninput={typed((text) => void (query[name] = text))}
    role="presentation"
  >
    <TextField value={query[name]} label={t(key)} oncommit={(text) => void (query[name] = text)} />
  </div>
{/snippet}

{#snippet hit(at: number)}
  {const found = $derived(hits[at])}
  {#if found}
    <Button plain onclick={() => run(materials.show(found.file, found.entry))}>{found.label}</Button>
  {/if}
{/snippet}

<div class="page">
  <p class="muted">{t('MAT_SearchTool_Hint')}</p>
  <Section title={t('MAT_SearchTool_Scope_Header')} tip={t('MAT_SearchTool_Scope_Header_TT')}>
    <div class="scopes" role="radiogroup" aria-label={t('MAT_SearchTool_Scope_Header')}>
      {#each scopes as [value, text] (value)}
        <label>
          <input type="radio" name="material-search-{view.view}" {value} bind:group={form.scope} />
          {t(text)}
        </label>
      {/each}
    </div>
    {#if form.scope === 'Binder' && !hasBinder}<p>{t('MAT_SearchTool_No_Binder')}</p>{/if}
  </Section>

  {#each [['MAT_SearchTool_Material_Header', 'material'], ['MAT_SearchTool_Shader_Header', 'shader'], ['MAT_SearchTool_Entry_Header', 'entry']] as const as [key, name] (name)}
    <span class="name">{t(key)}</span>
    {@render field(key, name)}
  {/each}
  <span class="name">{t('MAT_SearchTool_Value_Header')}</span>
  <div {@attach tooltip(t('MAT_SearchTool_Comparison_TT'))}>
    <Select
      value={query.comparison}
      label={t('MAT_SearchTool_Comparison_TT')}
      options={comparisons.map((value) => ({ value, label: t(`MAT_SearchTool_Comparison_${upper(value)}`) }))}
      onselect={(value) => void (query.comparison = value as Comparison)}
    />
  </div>
  {@render field('MAT_SearchTool_Value_Header', 'value')}
  <span class="name">{t('MAT_SearchTool_Path_Header')}</span>
  {@render field('MAT_SearchTool_Path_Header', 'path')}
  <div {@attach tooltip(t('MAT_SearchTool_Exact_TT'))}>
    <Checkbox checked={query.exact} onchange={(on) => void (query.exact = on)}>{t('MAT_SearchTool_Exact')}</Checkbox>
  </div>
  <div class="actions">
    <Button tip={t('MAT_SearchTool_Search_TT')} disabled={!canSearch} onclick={start}>
      {t('MAT_SearchTool_Search')}
    </Button>
    <Button tip={t('MAT_SearchTool_Clear_TT')} onclick={clear}>{t('MAT_SearchTool_Clear')}</Button>
  </div>

  <Section title={t('MAT_SearchTool_Results_Header')} tip={t('MAT_SearchTool_Results_Header_TT')}>
    {#if form.job.running && !form.found}
      <Progress
        value={form.job.info?.progress ?? null}
        label={t('MAT_SearchTool_Search')}
        oncancel={() => form.job.cancel()}
      />
    {:else if form.job.error}
      <p class="error" role="alert">{form.job.error.message}</p>
    {:else if !form.found}
      <p class="muted">{t('MAT_SearchTool_Not_Run')}</p>
    {:else}
      <p>{t('MAT_SearchTool_Results_Summary', form.found.total, form.found.materials)}</p>
      {#if form.found.total > hits.length}<p>{t('MAT_SearchTool_Results_Capped', hits.length)}</p>{/if}
      {#if hits.length}
        <div class="hits">
          <Rows count={hits.length} row={hit} aria-label={t('MAT_SearchTool_Results_Header')} />
        </div>
      {/if}
    {/if}
  </Section>

  {#if isEditable && form.found?.params}
    <Section
      title={t('MAT_SearchTool_Edit_Values_Header', form.found.params)}
      tip={t('MAT_SearchTool_Edit_Values_Header_TT')}
    >
      <div class="fields" {@attach tooltip({ text: t('MAT_SearchTool_Operation_TT'), wide: true })}>
        <Select
          value={form.operation}
          label={t('MAT_SearchTool_Operation_Set')}
          options={operations.map((value) => ({ value, label: t(`MAT_SearchTool_Operation_${upper(value)}`) }))}
          onselect={(value) => void (form.operation = value as ValueOperation)}
        />
        <div oninput={typed((text) => void (form.value = text))}>
          <TextField
            value={form.value}
            label={t('MAT_SearchTool_Value_Header')}
            oncommit={(text) => void (form.value = text)}
          />
        </div>
      </div>
      <Button tip={t('MAT_SearchTool_Apply_Values_TT')} disabled={!form.value.trim()} onclick={editValues}>
        {t('MAT_SearchTool_Apply')}
      </Button>
    </Section>
  {/if}
  {#if isEditable && form.found?.paths}
    <Section
      title={t('MAT_SearchTool_Edit_Paths_Header', form.found.paths)}
      tip={t('MAT_SearchTool_Edit_Paths_Header_TT')}
    >
      <div class="fields">
        <span class="name">{t('MAT_SearchTool_Find')}</span>
        <div oninput={typed((text) => void (form.find = text))}>
          <TextField value={form.find} label={t('MAT_SearchTool_Find')} oncommit={(text) => void (form.find = text)} />
        </div>
        <span class="name">{t('MAT_SearchTool_Replace')}</span>
        <div oninput={typed((text) => void (form.replace = text))}>
          <TextField
            value={form.replace}
            label={t('MAT_SearchTool_Replace')}
            oncommit={(text) => void (form.replace = text)}
          />
        </div>
      </div>
      <Button tip={t('MAT_SearchTool_Apply_Paths_TT')} disabled={!form.find} onclick={editPaths}>
        {t('MAT_SearchTool_Apply')}
      </Button>
    </Section>
  {/if}
  {#if form.message}<p role="status">{form.message}</p>{/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.5rem;
    overflow-y: auto;
  }

  .scopes {
    display: flex;
    flex-wrap: wrap;
    gap: 0.2rem 1rem;
  }

  .name {
    margin-top: 0.2rem;
  }

  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
    margin-bottom: 0.4rem;
  }

  .actions {
    display: flex;
    gap: 0.4rem;
    margin: 0.3rem 0;
  }

  .hits {
    display: grid;
    height: 18rem;
    border: 1px solid var(--kit-line);
    resize: vertical;
    overflow: hidden;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .muted {
    color: var(--kit-muted);
  }

  .error {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
