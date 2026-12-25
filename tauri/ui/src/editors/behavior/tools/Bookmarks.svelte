<!-- The objects that were bookmarked in any behavior file (`HavokBehaviorBookmarksTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { ErrorPanel, IconButton, Section, t, tooltip } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { BehaviorBookmark } from '../../../bindings/ed-havok/behavior_tools'
  import { run, useBehavior } from '../ui/shared.svelte'
  import Page from './Page.svelte'

  const { api, of, havok, options } = useBehavior()

  // The file that is shown comes first
  const files = resource(() => api.call('behavior/bookmarks', of), { outdated: havok.isMine })
  const count = $derived(files.value?.reduce((sum, { bookmarks }) => sum + bookmarks.length, 0) ?? 0)

  async function remove(bookmark: BehaviorBookmark) {
    const failure = await options.edits.run((more) =>
      api.startTask('behavior/bookmark/remove', { ...of, bookmark }, more),
    )
    if (failure) report(failure)
  }
</script>

<Page hint={t('HAVOK_Bookmarks_Hint')}>
  {#if files.error}<ErrorPanel error={files.error} compact />{/if}
  <Section title={t('HAVOK_Bookmarks_List_Header', count)} tip={t('HAVOK_Bookmarks_List_Header_TT')}>
    {#if files.value && !count}<p>{t('HAVOK_Bookmarks_None')}</p>{/if}
    {#each files.value ?? [] as { label, bookmarks } (label)}
      <div class="file" id={`bookmarks-${label}`}>{label}</div>
      <ul aria-label={label}>
        {#each bookmarks as bookmark (JSON.stringify(bookmark.object))}
          <li>
            <IconButton plain icon="Times" label={t('HAVOK_Bookmarks_Remove_TT')} onclick={() => remove(bookmark)} />
            <button
              class="kit-cut"
              onclick={() => run(api.call('behavior/bookmark/show', { ...of, bookmark }))}
              {@attach tooltip({ text: t('HAVOK_Bookmarks_Jump_TT', bookmark.object.class), wide: true })}
            >
              {bookmark.label}
            </button>
          </li>
        {/each}
      </ul>
    {/each}
  </Section>
</Page>

<style>
  .file {
    color: var(--kit-muted);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    gap: 0.3rem;
    align-items: center;
    min-width: 0;
  }

  button {
    flex: 1;
    padding: 0.15rem 0.3rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
    cursor: pointer;
  }

  button:hover {
    background: var(--ImGui_Selection_Hover);
  }
</style>
