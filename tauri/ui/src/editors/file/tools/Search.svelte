<!-- Find in Binders: which binders of the selected folder have an entry or a texture with a name
     (`FileBinderSearchTool.cs`). -->
<script lang="ts">
  import { resource, type Event } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, onEnter, Progress, Rows, SearchField, t, tooltip } from '$lib/kit'
  import type { FoundInBinder } from '../../../bindings/ed-files/search'
  import { run, useFiles } from '../ui/shared.svelte'

  const files = useFiles()
  const { api, view, shared } = files
  const form = $derived(shared.searchOf(view.view))
  const { job } = $derived(form)

  /** The results grow while it searches. */
  const isProgress = (event: Event) =>
    event.kind === 'task' && event.project === api.id && event.command === 'file/search'
  const answer = resource(
    () => {
      void job.round
      return api.call('file/search/state', { view: view.view })
    },
    { outdated: isProgress },
  )
  const last = $derived(answer.value)
  const results = $derived(last?.results ?? [])
  const folder = $derived(files.state?.folder ?? undefined)
  const blocked = $derived(
    !form.text.trim()
      ? t('FILE_BinderSearch_No_Query')
      : folder === undefined && t('FILE_BinderSearch_No_Folder_Selected'),
  )

  function search() {
    if (blocked || job.running) return
    const { text, exact, textures } = form
    void job.run((options) => api.startTask('file/search', { view: view.view, text, exact, textures }, options))
  }

  const textOf = ({ path, key, texture }: FoundInBinder) =>
    [path, ...(key?.split('|') ?? []), ...(texture === null ? [] : [texture])].join('  >  ')
  const open = ({ path, key }: FoundInBinder) => run(api.call('file/view/go', { view: view.view, path, key }))
</script>

{#snippet row(at: number)}
  {const found = $derived(results[at])}
  {#if found}
    <button
      type="button"
      class="kit-cut"
      onclick={() => open(found)}
      {@attach tooltip({ text: textOf(found), wide: true })}
    >
      {textOf(found)}
    </button>
  {/if}
{/snippet}

<div class="tool">
  <p>{t('FILE_BinderSearch_Hint')}</p>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div onkeydowncapture={onEnter(search)}>
    <SearchField
      value={form.text}
      exact={form.exact}
      onfilter={(text, exact) => void Object.assign(form, { text, exact })}
      label={t('FILE_BinderSearch_Name')}
    />
  </div>
  <Checkbox
    checked={form.textures}
    tip={t('FILE_BinderSearch_Include_Textures_TT')}
    onchange={(on) => void (form.textures = on)}
  >
    {t('FILE_BinderSearch_Include_Textures')}
  </Checkbox>
  <span class="muted">{t('FILE_BinderSearch_Scope', folder ?? t('FILE_BinderSearch_No_Folder'))}</span>
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t('FILE_Tools_Binder_Search_Header')}
      message={job.info?.message}
      oncancel={() => job.cancel()}
    />
  {:else}
    <Button primary disabled={blocked} tip={t('FILE_BinderSearch_Run_TT')} onclick={search}>
      {t('FILE_BinderSearch_Run')}
    </Button>
  {/if}
  {#if job.error ?? answer.error}<ErrorPanel error={(job.error ?? answer.error)!} compact />{/if}
  {#if last && (results.length || !job.running)}
    <span role="status">
      {results.length
        ? t('FILE_BinderSearch_Result_Count', results.length, last.folder)
        : t('FILE_BinderSearch_No_Results')}
    </span>
    {#if last.isFull}<span class="muted">{t('FILE_BinderSearch_Result_Limit', results.length)}</span>{/if}
    {#if results.length}
      <div class="results">
        <Rows count={results.length} {row} role="group" aria-label={t('FILE_Tools_Binder_Search_Header')} />
      </div>
    {/if}
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.5rem;
    min-width: 0;
    min-height: 0;
    padding: 0.4rem;
  }

  p {
    margin: 0;
  }

  .muted {
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }

  .results {
    display: grid;
    flex: 1 0 14rem;
    min-height: 0;
  }

  .results button {
    display: block;
    width: 100%;
    padding: 0.1rem 0.3rem;
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .results button:hover {
    background: var(--ImGui_Selection_Hover);
  }
</style>
