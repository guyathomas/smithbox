<!-- The file itself, and the lists in it that nobody has decoded (`BhvStructureList.cs`). -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { EmptyState, ErrorPanel, t, Tree } from '$lib/kit'
  import { run, useBhv } from './shared.svelte'

  const bhv = useBhv()
  const { api, answer } = bhv
  const info = $derived(answer.value)
</script>

{#snippet line(row: ListRow)}<span class="kit-cut">{row.cells[0]}</span>{/snippet}

{#if answer.error && !info}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if info && !info.file}
  <EmptyState title={t('BHV_Label_Select_File')} />
{:else if info?.file}
  <div class="panel">
    <p>{t('BHV_StructureList_Header_TT')}</p>
    <Tree
      source="bhv/structures"
      args={{ file: info.file.doc }}
      label={t('BHV_Window_Structures')}
      row={line}
      multiple={false}
      outdated={bhv.outdated}
      ontoggle={(row, open) => run(api.call('bhv/open', { row: row.id, open }))}
    />
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  p {
    margin: 0;
    padding: 0.4rem;
    color: var(--kit-muted);
  }
</style>
