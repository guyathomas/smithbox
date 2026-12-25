<!-- All movies of the game and the project. A click opens one in this view. -->
<script lang="ts">
  import type { ListRow } from '$lib/api'
  import { EmptyState, t, tooltip, VanillaMark, VirtualList, type MenuItem } from '$lib/kit'
  import Header from '../ui/Header.svelte'
  import { action } from '../ui/menus'
  import { everything } from '../ui/search'
  import { copyText, filesOutdated } from '../ui/shared.svelte'
  import { useMovie } from './shared.svelte'

  const movie = useMovie()
  const { api, view, shared, state: answer } = movie
  const title = $derived(t('TEXVIEW_ContainerList_Header_Containers'))
  let list = $state<ReturnType<typeof VirtualList>>()
  let search = $state.raw(everything)

  const nameOf = (path: string) => path.slice(path.lastIndexOf('/') + 1).split('.')[0]!
  $effect(() => view.describe(answer.value?.path ? nameOf(answer.value.path) : ''))

  // Selecting a movie doesn't open it
  const reading = $derived(shared.readingMovieOf(view.view))
  let failed: string | undefined
  $effect(() => {
    const path = answer.value?.doc === null ? answer.value.path : null
    if (path === null) failed = undefined
    else if (path !== failed) {
      failed = path
      void reading.run((options) => api.startTask('texture/movie/read', { view: view.view }, options))
    }
  })

  const menuOf = (path: string | undefined): MenuItem[] => {
    const key = 'TEXVIEW_ContainerList_Context'
    const disabled = path ? false : t('TEXVIEW_Movie_None_Open')
    return [
      action(`${key}_Copy_Path`, () => path && copyText(path), { disabled }),
      action(`${key}_Copy_Filename`, () => path && copyText(nameOf(path)), { disabled }),
    ]
  }
</script>

{#snippet file(row: ListRow)}
  <span class="file" {@attach tooltip(row.cells[1] ? t('TEXVIEW_FileList_Modified_TT') : undefined)}>
    {#if row.cells[1]}<span class="unsaved">{row.cells[0]} *</span>{:else}<VanillaMark
        status={row.cells[2] ? row.vanilla : 'None'}
      >
        {row.cells[0]}
      </VanillaMark>{/if}
  </span>
{/snippet}

<Header
  {title}
  cog={() => menuOf(answer.value?.path ?? undefined)}
  {search}
  onsearch={(next) => (search = next)}
  onleave={() => list?.focus()}
/>
<VirtualList
  bind:this={list}
  source="texture/movies"
  args={{ view: view.view, ...search }}
  label={title}
  row={file}
  multiple={false}
  outdated={filesOutdated(api.id, () => view.view)}
  menu={(row) => menuOf(row?.cells[0])}
>
  {#snippet empty()}
    <EmptyState title={t(search.text ? 'TEXVIEW_List_No_Match' : 'TEXVIEW_List_No_Containers')} />
  {/snippet}
</VirtualList>

<style>
  .file {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .unsaved {
    color: var(--ImGui_TextureEditor_ModifiedFile_Text);
  }
</style>
