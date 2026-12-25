<!-- A list of records of the file in columns, with a search. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { ListRow } from '$lib/api'
  import { EmptyState, ErrorPanel, IconButton, t, tooltip, VirtualList, type MenuItem } from '$lib/kit'
  import Header from './Header.svelte'
  import type { Bhv } from './shared.svelte'

  interface Props {
    bhv: Bhv
    source: string
    title: string
    tip: string
    searchTip: string
    jumpTip: string
    /** The one that is selected. */
    active: number | undefined
    columns: { title: string; width: string }[]
    cell: Snippet<[ListRow, number]>
    /** The menu of a row, or of the space below them. */
    menu: (row: ListRow | undefined) => MenuItem[]
    /** Buttons for the top. */
    children: Snippet
  }
  let { bhv, source, title, tip, searchTip, jumpTip, active, columns, cell, menu, children }: Props = $props()

  const { answer } = $derived(bhv)
  const info = $derived(answer.value)
  let list = $state<ReturnType<typeof VirtualList>>()
  let search = $state.raw({ text: '', exact: false })
  const template = $derived(columns.map(({ width }) => width).join(' '))
  const jump = () => active !== undefined && list?.reveal(active)
  const jumpItem = (): MenuItem[] => [
    {
      label: t('BHV_Cog_Jump_To_Selection'),
      tip: jumpTip,
      disabled: active === undefined,
      onselect: () => void jump(),
    },
    '-',
    ...menu(undefined),
  ]
</script>

{#snippet line(row: ListRow)}
  <span class="line" style:grid-template-columns={template}>
    {#each columns as { title }, column (title)}
      <span class="kit-cut">{@render cell(row, column)}</span>
    {/each}
  </span>
{/snippet}

{#if answer.error && !info}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if info && !info.file}
  <EmptyState title={t('BHV_Label_Select_File')} />
{:else if info?.file}
  <div class="panel">
    <Header {title} cog={jumpItem} tip={searchTip} bind:search onleave={() => list?.focus()}>
      {@render children()}
      <IconButton
        icon="Crosshairs"
        label={t('BHV_Cog_Jump_To_Selection')}
        tip={jumpTip}
        disabled={active === undefined}
        onclick={jump}
      />
    </Header>
    <div class="head" style:grid-template-columns={template} {@attach tooltip({ text: tip, wide: true })}>
      {#each columns as { title } (title)}<span class="kit-cut">{t(title)}</span>{/each}
    </div>
    <VirtualList
      bind:this={list}
      {source}
      args={{ ...search, file: info.file.doc }}
      label={title}
      row={line}
      multiple={false}
      {active}
      outdated={bhv.outdated}
      {menu}
    >
      {#snippet empty()}
        {#if search.text}<EmptyState title={t('HAVOK_UI_No_Match')} />{/if}
      {/snippet}
    </VirtualList>
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .head,
  .line {
    display: grid;
    gap: 0.4rem;
    align-items: center;
  }

  .head {
    flex: none;
    padding: 0.1rem 0.4rem;
    border-bottom: 1px solid var(--kit-line);
    color: var(--kit-muted);
  }

  .line {
    flex: 1;
    min-width: 0;
    height: 100%;
  }
</style>
