<!-- What the three tools have in common: a hint, the inputs, the files to go through, buttons and what was found. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { ListRow } from '$lib/api'
  import { ErrorPanel, Progress, Section, t, tooltip, VirtualList } from '$lib/kit'
  import type { BhvScope } from '../../../bindings/ed-havok/bhv_ui'
  import { useBhv } from '../ui/shared.svelte'
  import { reportOf, type Tool } from './state.svelte'

  interface Props {
    tool: Tool
    /** Before the names of its texts: `BHV_SearchTool`. */
    texts: string
    scopes: readonly BhvScope[]
    /** Lists the notes, too. */
    notes?: boolean
    children: Snippet
    /** Gets why the tool can't run. */
    buttons: Snippet<[string | false]>
  }
  let { tool, texts, scopes, notes = false, children, buttons }: Props = $props()

  const bhv = useBhv()
  // svelte-ignore state_referenced_locally
  const report = reportOf(bhv, tool)
  const found = $derived(report.value)
  const { job } = $derived(tool)
  const needsFile = $derived(
    (tool.scope === 'File' || tool.scope === 'Binder') && bhv.answer.value && !bhv.answer.value.file
      ? t('BHV_Tool_Scope_Needs_File')
      : false,
  )
  const group = $props.id()
</script>

{#snippet line(row: ListRow)}
  {const [file, tag, text, severity] = $derived(row.cells)}
  <span
    class="line"
    {@attach tooltip({ text: [file, tag, text, '', t('BHV_Tool_Result_Jump_TT')].join('\n'), wide: true })}
  >
    <span class="file">{file}</span>
    {#if tag}<span class={['tag', severity]}>{tag}</span>{/if}
    <span class="kit-cut">{text}</span>
  </span>
{/snippet}

<div class="tool">
  <p class="hint">{t(`${texts}_Hint`)}</p>
  {@render children()}
  <Section title={t('BHV_Tool_Scope_Header')} tip={t('BHV_Tool_Scope_Header_TT')}>
    <div class="scopes" role="radiogroup" aria-label={t('BHV_Tool_Scope_Header')}>
      {#each scopes as scope (scope)}
        <label {@attach tooltip(t(`BHV_Tool_Scope_${scope}_TT`))}>
          <input type="radio" name={group} checked={tool.scope === scope} onchange={() => (tool.scope = scope)} />
          {t(`BHV_Tool_Scope_${scope}`)}
        </label>
      {/each}
    </div>
    {#if needsFile}<p class="hint">{needsFile}</p>{/if}
  </Section>
  <div class="buttons">{@render buttons(needsFile)}</div>
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t(`${texts}_Header`)}
      message={job.info?.message}
      oncancel={() => job.cancel()}
    />
  {/if}
  {#if job.error ?? report.error}<ErrorPanel error={job.error ?? report.error} compact />{/if}
  <Section title={t(`${texts}_Results_Header`)} tip={t(`${texts}_Results_Header_TT`)} fill={!!found}>
    {#if found}
      <div role="status">
        {#each found.summary as text (text)}<p>{text}</p>{/each}
      </div>
      <div class="list">
        <VirtualList
          source="bhv/results"
          args={{ tool: tool.id, run: found.run, notes }}
          label={t(`${texts}_Results_Header`)}
          row={line}
          multiple={false}
        />
      </div>
    {:else if found === null}
      <p class="hint">{t('BHV_Tool_Not_Run')}</p>
    {/if}
  </Section>
</div>

<style>
  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  p {
    margin: 0;
  }

  .hint {
    color: var(--kit-muted);
  }

  .scopes {
    display: flex;
    flex-wrap: wrap;
    gap: 0.2rem 0.9rem;
  }

  label {
    display: flex;
    gap: 0.3rem;
    align-items: center;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  .list {
    display: flex;
    flex: 1 0 16rem;
    flex-direction: column;
    /* Or it grows with its rows, and then every one of them is made */
    min-height: 0;
  }

  .line {
    display: flex;
    flex: 1;
    gap: 0.5rem;
    align-items: center;
    min-width: 0;
    height: 100%;
    white-space: pre;
  }

  .file {
    flex: none;
    color: var(--kit-muted);
  }

  .tag {
    flex: none;
    color: var(--ImGui_AliasName_Text);
  }

  .Error {
    color: var(--kit-error);
  }

  .Warning {
    color: var(--kit-warning);
  }

  .Note {
    color: inherit;
  }
</style>
