<script lang="ts">
  import { SvelteMap } from 'svelte/reactivity'
  import { Button, Checkbox, Combo, SearchField, Section, t } from '$lib/kit'
  import type { TextureScan, TextureChoice } from '../../../bindings/ed-maptools/transfer'
  let { data, disabled = false }: { data: TextureScan; disabled?: boolean } = $props()
  const label = (key: string, ...values: unknown[]) => t('MAP_TextureTransfer_' + key, ...values)
  const l = (key: string, ...values: unknown[]) => t('MAP_Transfer_' + key, ...values)
  let filter = $state('')
  const selected = new SvelteMap<string, boolean>()
  const source = new SvelteMap<string, string>()
  const checked = new SvelteMap<string, boolean>()
  let start = $state(0)
  const page = 35
  const needle = $derived(filter.trim().toLowerCase())
  const rows = $derived(
    data.missing.filter(
      (m) => !needle || [m.name, ...m.used_by, ...m.texture_paths].some((s) => s.toLowerCase().includes(needle)),
    ),
  )
  const targets = $derived(data.target_binders.filter((s) => checked.get(s) !== false))
  const requests = $derived(
    data.missing
      .filter((m) => selected.get(m.name) !== false)
      .map<TextureChoice>((m) => ({ name: m.name, source: source.get(m.name) ?? m.sources[0]! })),
  )
  function mark(value: boolean) {
    for (const row of rows) selected.set(row.name, value)
  }
  export function choices() {
    return { targets: [...targets], requests: requests.map((r) => ({ ...r })) }
  }
</script>

<Section title={label('Summary_Header')}>
  <p>
    {label(
      'Summary',
      data.used_count,
      data.model_count,
      data.present_count,
      data.own_tpf_count,
      data.missing.length,
      data.not_found.length,
    )}
  </p>
  {#if data.target_binders.length}
    {#each data.target_binders as path (path)}
      <Checkbox checked={checked.get(path) !== false} {disabled} onchange={(v) => checked.set(path, v)}>
        {path}
      </Checkbox>
    {/each}
  {:else}<p class="warning">{label('No_Target')}</p>{/if}
  {#if data.problems.length}
    <details>
      <summary>{label('Problems_Header')} ({data.problems.length})</summary>
      {#each data.problems as message, i (i)}<p class="warning">{message}</p>{/each}
    </details>
  {/if}
  {#if data.not_found.length}
    <details>
      <summary>{label('Not_Found_Header')} ({data.not_found.length})</summary>
      {#each data.not_found as missing (missing.name)}
        <p><strong>{missing.name}</strong> · {missing.texture_path}<br /><small>{missing.used_by.join(', ')}</small></p>
      {/each}
    </details>{/if}
</Section>
{#if data.missing.length}
  <Section title={label('Missing_Header')}>
    <SearchField
      value={filter}
      onfilter={(v) => {
        filter = v
        start = 0
      }}
      label={l('SearchTextures')}
    />
    <div class="bar">
      <Button {disabled} onclick={() => mark(true)}>{label('Check_All')}</Button>
      <Button {disabled} onclick={() => mark(false)}>{label('Check_None')}</Button>
      <small>{label('Checked', requests.length, data.missing.length)}</small>
    </div>
    {#each rows.slice(start, start + page) as item (item.name)}
      <div class="texture">
        <Checkbox checked={selected.get(item.name) !== false} {disabled} onchange={(v) => selected.set(item.name, v)}>
          {item.name}
        </Checkbox>
        <small>{item.used_by.join(', ')}</small>
        {#if item.sources.length > 1}
          <Combo
            {disabled}
            options={item.sources.map((path) => ({ value: path, label: path }))}
            value={source.get(item.name) ?? item.sources[0]!}
            label={l('Source', item.name)}
            onselect={(v) => source.set(item.name, v)}
          />
        {:else}<code>{item.sources[0]}</code>{/if}
        <small>{item.texture_paths.join(' · ')}</small>
      </div>
    {/each}
    {#if rows.length > page}
      <div class="bar">
        <Button disabled={!start} onclick={() => (start -= page)}>←</Button>
        <span>{start + 1}–{Math.min(rows.length, start + page)} / {rows.length}</span>
        <Button disabled={start + page >= rows.length} onclick={() => (start += page)}>→</Button>
      </div>
    {/if}
  </Section>
{/if}

<style>
  .texture {
    border-top: 1px solid var(--kit-line);
    display: grid;
    gap: 3px;
    padding: 6px 0;
    overflow-wrap: anywhere;
  }
  .bar {
    display: flex;
    gap: 4px;
    align-items: center;
    flex-wrap: wrap;
  }
  .warning {
    color: var(--kit-warning);
  }
  p {
    overflow-wrap: anywhere;
  }
  small,
  code {
    color: var(--kit-muted);
  }
</style>
