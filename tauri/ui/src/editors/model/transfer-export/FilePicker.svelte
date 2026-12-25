<!-- The files with models whose name has a text in it. -->
<script lang="ts">
  import { useProject, type ListRow } from '$lib/api'
  import { SearchField, t, tooltip, VirtualList } from '$lib/kit'

  interface Props {
    search: string
    label: string
    /** The file that was picked last. */
    picked: number | undefined
    onpick: (file: number) => void
  }

  let { search = $bindable(), label, picked, onpick }: Props = $props()

  const api = useProject()
  let count = $state(0)
</script>

{#snippet line(row: ListRow)}
  {const [name = '', path = ''] = $derived(row.cells)}
  <button class="kit-cut" aria-current={row.id === picked} onclick={() => onpick(row.id)} {@attach tooltip(path)}>
    {name}
  </button>
{/snippet}

<SearchField
  value={search}
  onfilter={(text) => void (search = text)}
  {label}
  tip={t('MODEL_Transfer_Source_Search_TT')}
/>
{#if search.trim()}
  <div class="list" style:height="{Math.min(Math.max(count, 1), 6) * 1.6 + 0.3}rem">
    <VirtualList
      source="model/pick-file"
      args={{ text: search }}
      {label}
      row={line}
      multiple={false}
      onactivate={(row) => onpick(row.id)}
      outdated={(event) => (event.kind === 'files-changed' && event.project === api.id ? 'list' : undefined)}
      bind:count
    >
      {#snippet empty()}<p class="none">{t('MODEL_Transfer_Source_No_Match')}</p>{/snippet}
    </VirtualList>
  </div>
{/if}

<style>
  .list {
    display: flex;
    flex-direction: column;
  }

  .none {
    padding: 0.3rem;
  }

  button {
    width: 100%;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  button[aria-current='true'] {
    font-weight: 600;
  }
</style>
