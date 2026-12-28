<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ContextMenu, ErrorPanel, Rows, SearchField, Select, t } from '$lib/kit'
  import { copyText } from '../../map/ui/shared.svelte'
  import { browser, c, clipboard, identifiers, label } from './shared'

  const { api, view, focus, outdated } = browser()
  const page = resource(() => api.call('map/browser/identifiers', view.view), { outdated })
  let filter = $state('')
  let exact = $state(false)
  let assigned = $state(false)
  let block = $state('0')
  let selected = $state<number>()
  const rows = $derived(identifiers(page.value, filter.trim(), exact, assigned))
  const blocks = ['0', '1000', '100'].map((value) => ({ value, label: label('Block' + value) }))
</script>

<div class="tool">
  <div class="line">
    <Button onclick={page.refresh}>{label('Refresh')}</Button>
    {#if page.value}<strong>{page.value.map}</strong>{/if}
  </div>
  <SearchField
    value={filter}
    {exact}
    label={label('Search')}
    placeholder={label('Search')}
    onfilter={(q, e) => {
      filter = q
      exact = e
    }}
  />
  <div class="line">
    <Checkbox checked={assigned} onchange={(v) => (assigned = v)}>{label('Assigned')}</Checkbox>
  </div>
  <Select label={label('Blocks')} value={block} options={blocks} onselect={(v) => (block = v)} />
  {#if page.error}
    <ErrorPanel error={page.error} compact onretry={page.refresh} />
  {:else if page.value}
    <span>{label('Results', rows.length, page.value.count)}</span>
    <div class="list">
      <Rows count={rows.length} rowHeight={2.35}>
        {#snippet row(i)}
          {#each rows.slice(i, i + 1) as value (value.id)}
            <div
              class={[
                'identifier',
                {
                  separator: block !== '0' && value.id !== 0 && value.id % Number(block) === 0,
                  current: selected === value.id,
                },
              ]}
            >
              <ContextMenu
                label={t('MAP_ToolWindow_Entity_Ids')}
                items={() =>
                  clipboard(value.id, value.entry).map(({ action, value }) => ({
                    label: label(action),
                    onselect: () => copyText(value),
                  }))}
              >
                <button
                  type="button"
                  onclick={() => {
                    selected = value.id
                    if (value.entry) focus([value.entry.object])
                  }}
                >
                  <span>{value.id}</span>
                  {#if value.entry}
                    <span>{value.entry.name}{value.entry.alias ? ' (' + value.entry.alias + ')' : ''}</span>
                  {:else}<span class="unused">{label('Unused')}</span>{/if}
                </button>
              </ContextMenu>
            </div>
          {/each}
        {/snippet}
      </Rows>
    </div>
  {:else if !page.loading}<p>{c('No_Map')}</p>{/if}
</div>

<style>
  .tool {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.5rem;
    height: 100%;
    overflow: auto;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
    align-items: center;
  }
  .list {
    flex: 1;
    min-height: 12rem;
  }
  .identifier {
    height: 100%;
    border-top: 1px solid transparent;
  }
  .separator {
    border-color: var(--ImGui_Separator);
  }
  button {
    display: grid;
    grid-template-columns: 7.2rem 1fr;
    gap: 0.35rem;
    align-items: center;
    height: 2.2rem;
    width: 100%;
    color: inherit;
    background: none;
    border: 0;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  button span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  button:hover {
    background: var(--ImGui_HeaderHovered);
  }
  .current {
    background: var(--ImGui_Header);
  }
  .unused {
    color: var(--ImGui_TextDisabled);
  }
</style>
