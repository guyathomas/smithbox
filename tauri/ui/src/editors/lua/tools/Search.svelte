<!-- Global Search: a text in every script of the project, line by line (`LuaGlobalSearch.cs`). -->
<script lang="ts">
  import { resource, useProject, type Event, type ListRow } from '$lib/api'
  import {
    Button,
    Checkbox,
    ErrorPanel,
    finishEdits,
    onEnter,
    Progress,
    SearchField,
    Section,
    t,
    TextField,
    tooltip,
    Tree,
  } from '$lib/kit'
  import { listOutdated, run } from '../ui/shared.svelte'
  import { formsOf, startSearch } from './state.svelte'

  const api = useProject()
  const forms = formsOf(api.id)
  const { searching: job } = forms
  const form = $derived(forms.search)

  /** The results grow while it searches. */
  const isProgress = (event: Event) =>
    event.kind === 'task' && event.project === api.id && event.command === 'lua/search/run'
  const answer = resource(
    () => {
      void job.round
      return api.call('lua/search/state')
    },
    { outdated: (event) => isProgress(event) || !!listOutdated(api.id)(event) },
  )
  const last = $derived(answer.value)
  const error = $derived(job.error ?? answer.error)

  function search() {
    // With the mouse the last field may not have been left yet
    finishEdits()
    startSearch(api)
  }
  /** Leaving a field after a change searches too. */
  function left(change: { text?: string; binder?: string }) {
    Object.assign(form, change)
    startSearch(api)
  }
  async function clear() {
    Object.assign(form, { text: '', binder: '' })
    job.cancel()
    job.error = undefined
    await api.call('lua/search/clear')
    await answer.refresh()
  }
  const fold = (row: number | null, open: boolean) => run(api.call('lua/search/fold', { row, open }))
</script>

{#snippet option(key: 'matchCase' | 'wholeWord' | 'regex', name: string)}
  <Checkbox checked={form[key]} onchange={(on) => void (form[key] = on)} tip={t(`${name}_TT`)}>{t(name)}</Checkbox>
{/snippet}
{#snippet kind(key: 'battle' | 'logic' | 'common' | 'other', name: string)}
  <Checkbox checked={form[key]} onchange={(on) => void (form[key] = on)}>{t(name)}</Checkbox>
{/snippet}

{#snippet found({ depth, cells }: ListRow)}
  {#if depth === 0}
    <span class="kit-cut" {@attach tooltip(`${cells[0]}\n${cells[1]}`)}>
      {cells[0]}{cells[2]} <span class="muted">{cells[1]}</span>
    </span>
  {:else}
    {const [line = '', before, match, after, hits = ''] = $derived(cells)}
    <span
      class="line"
      {@attach tooltip({
        text: `${before}${match}${after}\n\n${t('LUA_GlobalSearch_Line_TT', line, hits)}`,
        wide: true,
      })}
    >
      <span class="muted">{`${line}: `}</span>{before}<mark>{match}</mark>{after}
    </span>
  {/if}
{/snippet}

<div class="tool">
  <p>{t('LUA_GlobalSearch_Hint')}</p>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="inputs" onkeydowncapture={onEnter(search)}>
    <Section title={t('LUA_GlobalSearch_Text')} tip={t('LUA_GlobalSearch_Text_TT')}>
      <TextField value={form.text} label={t('LUA_GlobalSearch_Text')} oncommit={(text) => left({ text })} />
    </Section>
    <Section title={t('LUA_GlobalSearch_Binder')} tip={t('LUA_GlobalSearch_Binder_TT')}>
      <TextField value={form.binder} label={t('LUA_GlobalSearch_Binder')} oncommit={(binder) => left({ binder })} />
    </Section>
  </div>
  <Section title={t('LUA_GlobalSearch_Options_Header')} tip={t('LUA_GlobalSearch_Options_Header_TT')}>
    <div class="boxes">
      {@render option('matchCase', 'LUA_GlobalSearch_Match_Case')}
      {@render option('wholeWord', 'LUA_GlobalSearch_Whole_Word')}
      {@render option('regex', 'LUA_GlobalSearch_Regex')}
    </div>
  </Section>
  <Section title={t('LUA_GlobalSearch_Kinds_Header')} tip={t('LUA_GlobalSearch_Kinds_Header_TT')}>
    <div class="boxes">
      {@render kind('battle', 'LUA_FileList_Kind_Battle')}
      {@render kind('logic', 'LUA_FileList_Kind_Logic')}
      {@render kind('common', 'LUA_FileList_Kind_Common')}
      {@render kind('other', 'LUA_FileList_Kind_Other')}
    </div>
  </Section>
  <div class="boxes">
    <Button primary onclick={search} tip={t('LUA_GlobalSearch_Search_TT')}>{t('LUA_GlobalSearch_Search')}</Button>
    <Button onclick={() => run(clear())} tip={t('LUA_GlobalSearch_Clear_TT')}>{t('LUA_GlobalSearch_Clear')}</Button>
  </div>
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t('LUA_Tool_Global_Search')}
      message={job.info?.message}
      oncancel={() => job.cancel()}
    />
  {/if}
  {#if error}<ErrorPanel {error} compact />{/if}
  {#if last}
    {const header = $derived(t('LUA_GlobalSearch_Results_Header'))}
    <Section title={header} tip={t('LUA_GlobalSearch_Results_Header_TT')} fill={last.lines > 0}>
      <p role="status">
        {last.truncated
          ? t('LUA_GlobalSearch_Results_Truncated', last.lines)
          : t('LUA_GlobalSearch_Results', last.lines, last.scripts)}
      </p>
      {#if last.lines}
        <div class="boxes">
          <Button onclick={() => fold(null, false)} tip={t('LUA_GlobalSearch_Collapse_All_TT')}>
            {t('LUA_GlobalSearch_Collapse_All')}
          </Button>
          <Button onclick={() => fold(null, true)} tip={t('LUA_GlobalSearch_Expand_All_TT')}>
            {t('LUA_GlobalSearch_Expand_All')}
          </Button>
        </div>
        <SearchField
          value={forms.found.text}
          exact={forms.found.exact}
          onfilter={(text, exact) => void (forms.found = { text, exact })}
          label={header}
        />
        <div class="list">
          <Tree
            source="lua/search"
            args={{ run: last.run, ...forms.found }}
            label={header}
            row={found}
            multiple={false}
            outdated={(event) => (isProgress(event) ? 'list' : listOutdated(api.id)(event))}
            ontoggle={(row, open) => fold(row.id, open)}
          />
        </div>
      {/if}
    </Section>
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    min-width: 0;
    padding: 0.4rem;
  }

  p {
    margin: 0;
  }

  .inputs {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
  }

  .boxes {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem 0.8rem;
  }

  .list {
    display: flex;
    flex: 1 0 16rem;
    flex-direction: column;
    /* Or it grows with its rows, and then every one of them is made */
    min-height: 0;
  }

  .muted {
    color: var(--kit-muted);
  }

  /* As it stands in the script */
  .line {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: pre;
  }

  mark {
    background: none;
    color: var(--ImGui_ModifiedFilter_Text);
  }
</style>
