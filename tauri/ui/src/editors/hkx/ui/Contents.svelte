<!-- The shown file as a tree of its objects (`HavokFileOutlineView.cs`). -->
<script lang="ts">
  import { type ListRow } from '$lib/api'
  import { EmptyState, ErrorPanel, Progress, t, Tree, type MenuItem } from '$lib/kit'
  import Header from './Header.svelte'
  import { item } from './menus'
  import { copyText, run, useHavok } from './shared.svelte'

  const havok = useHavok()
  const { api, of, reading } = havok
  const title = $derived(t('HAVOK_Window_Contents'))
  let list = $state<ReturnType<typeof Tree>>()
  let search = $state.raw({ text: '', exact: false })
  const info = $derived(havok.info.value)
  const doc = $derived(info?.file?.doc)

  const menu = (row: ListRow | undefined): MenuItem[] =>
    row?.cells.length
      ? [
          item('HAVOK_FileView_ContextAction_CopyName', () => copyText(row.cells[0] ?? '')),
          item('HAVOK_UI_Copy_Class', () => copyText(row.cells[1] || (row.cells[0] ?? ''))),
        ]
      : []
</script>

{#snippet object({ cells }: ListRow)}
  <span class={{ cycle: !!cells[2] }}>{cells[0]}</span>
  <span class="class kit-cut">{cells[1]}</span>
{/snippet}

{#if havok.info.error && !info}
  <ErrorPanel error={havok.info.error} onretry={havok.info.refresh} />
{:else if !doc}
  {#if info?.file && reading.show.running}
    <Progress value={null} label={t('HAVOK_UI_Reading', info.file.name)} />
  {:else if info?.file && info.error}
    <ErrorPanel error={info.error} />
  {:else}
    <EmptyState title={t('HAVOK_FileOutline_No_File')} />
  {/if}
{:else}
  <div class="panel">
    <Header {title} onsearch={(text, exact) => (search = { text, exact })} onleave={() => list?.focus()} />
    <Tree
      bind:this={list}
      source="havok/outline"
      args={{ ...of, ...search }}
      label={title}
      row={object}
      multiple={false}
      outdated={havok.outdated}
      ontoggle={(row, open) => run(api.call('havok/outline/open', { ...of, row: row.id, open }))}
      {menu}
      menuSelects={false}
    >
      {#snippet empty()}<EmptyState title={t('HAVOK_UI_No_Match')} />{/snippet}
    </Tree>
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .class {
    min-width: 0;
    color: var(--kit-muted);
  }

  .cycle {
    color: var(--kit-error);
  }
</style>
