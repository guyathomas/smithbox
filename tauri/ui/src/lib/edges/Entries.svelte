<script lang="ts" generics="Stamp">
  import { tick } from 'svelte'
  import { Button, Checkbox, Section } from '$lib/kit'
  import type { Action, File } from '../../bindings/ed-maptools/ledges'
  import { report } from '$lib/shell'
  const run = (p: Promise<unknown>) => void p.catch(report)
  import { hint, label, l } from './shared'
  import Fields from './Fields.svelte'

  type Edit = (action: Exclude<Action, { kind: 'Mode' }>, stamp?: Stamp) => Promise<void>
  let {
    file,
    stamp,
    edit,
    readOnly = false,
  }: {
    file: Pick<File, 'selected' | 'entries' | 'issues' | 'wire' | 'params' | 'picked'>
    stamp: Stamp
    edit: Edit
    readOnly?: boolean
  } = $props()
  let query = $state('')
  let group = $state(true)
  let list = $state<HTMLSelectElement>()
  const index = $derived(file.selected)
  const row = $derived(index === null ? undefined : file.entries?.[index])
  const groups = $derived.by(() => {
    const all = new Map<string, { name: string; id: number; rows: { value: number; text: string }[] }>()
    const search = query.trim().toLowerCase().split(/\s+/)
    const flagged = new Set(file.issues.map((i) => i.entry))
    for (const [i, e] of (file.entries ?? []).entries()) {
      const text = label(i, e) + (flagged.has(i) ? ' ' + l('Flag') : '')
      if (!search.every((q) => text.toLowerCase().includes(q))) continue
      const key = !group ? 'all' : e.kind === 'Grapple' ? e.kind : e.kind + '/' + e.group
      let section = all.get(key)
      if (!section) {
        section = { name: e.kind, id: e.group, rows: [] }
        all.set(key, section)
      }
      section.rows.push({ value: i, text })
    }
    return [...all].map(([key, { name, id, rows }]) => ({
      key,
      rows,
      title:
        name === 'Grapple' ? l('Group_Grapples', rows.length) : l('Group_Chain', l('Type_' + name), id, rows.length),
    }))
  })
  $effect(() => {
    const value = index
    const element = list
    if (value === null || !element || !groups.length) return
    void tick().then(() => {
      element.value = String(value)
      element.selectedOptions[0]?.scrollIntoView({ block: 'nearest' })
    })
  })
  function select(value: number) {
    run(edit({ kind: 'Select', index: value, point: null }))
  }
</script>

{#snippet items(rows: { value: number; text: string }[])}
  {#each rows as item (item.value)}
    <option value={String(item.value)} selected={item.value === index}>{item.text}</option>
  {/each}
{/snippet}
<Section title={l('Entries_Header')}>
  <div class="row">
    <input
      type="search"
      class="kit-input"
      bind:value={query}
      aria-label={hint('Search')}
      placeholder={hint('Search')}
    />
    <Checkbox checked={group} onchange={(v) => (group = v)}>{l('Group_By_Chain')}</Checkbox>
  </div>
  <select
    size={7}
    aria-label={l('Entries_Header')}
    bind:this={list}
    onchange={(event) => select(Number(event.currentTarget.value))}
    ondblclick={() => {
      if (row) run(edit({ kind: 'Frame' }))
    }}
  >
    {#each groups as g (g.key)}
      {#if group}<optgroup label={g.title}>{@render items(g.rows)}</optgroup>
      {:else}{@render items(g.rows)}{/if}
    {/each}
  </select>
  <p>{hint('Counts', file.entries?.length ?? 0, file.issues.length)}</p>
</Section>
{#if row && index !== null}
  <Fields {readOnly} {edit} {file} {stamp} {row} {index} />
{/if}
<Section title={l('Checks_Header')}>
  {#if file.issues.length}
    <div class="row">
      {l('Checks_Count', file.issues.length)}
      {#if !readOnly}<Button onclick={() => run(edit({ kind: 'FixAll' }))}>{l('Fix_All')}</Button>{/if}
    </div>
    <div class="issues">
      {#each file.issues as issue, i (i)}
        <div class="issue">
          <Button plain onclick={() => select(issue.entry)}>
            {l('Issue_' + issue.kind, issue.entry, issue.detail)}
          </Button>
          {#if !readOnly}<Button onclick={() => run(edit({ kind: 'Fix', issue: i }))}>{l('Fix')}</Button>{/if}
        </div>
      {/each}
    </div>
  {:else}<p>{l('Checks_None')}</p>{/if}
</Section>

<style>
  p {
    margin: 0.35rem 0;
  }
  .row,
  .issue {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    margin: 0.35rem 0;
    flex-wrap: wrap;
  }
  .issue {
    justify-content: space-between;
  }
  .issues {
    max-height: 18rem;
    overflow: auto;
  }
  input {
    flex: 1;
    min-width: 6rem;
  }
  select {
    width: 100%;
    color: inherit;
    font: inherit;
    background: var(--kit-input);
    border: 1px solid var(--kit-border);
  }
  option {
    padding: 0.25rem;
  }
</style>
