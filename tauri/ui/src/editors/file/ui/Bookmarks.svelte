<!-- The files and folders that the user marked, over the list. A click goes there (`FileListView.DisplayBookmarks`). -->
<script lang="ts">
  import { ContextMenu, Icon, IconButton, t } from '$lib/kit'
  import { action } from './menus'

  interface Props {
    /** That of a folder ends with a slash. */
    paths: string[]
    onopen: (path: string) => void
    onremove: (path: string) => void
  }
  let { paths, onopen, onremove }: Props = $props()

  let open = $state(false)
  const title = $derived(t('FILE_Bookmarks_Header', paths.length))
</script>

<div class="bookmarks">
  <button type="button" class="title" aria-expanded={open} onclick={() => (open = !open)}>
    <Icon name={open ? 'CaretDown' : 'CaretRight'} />
    {title}
  </button>
  {#if open}
    <ul aria-label={title}>
      {#each paths as path (path)}
        <li>
          <ContextMenu
            label={path}
            items={() => [action('FILE_Bookmarks_Remove', () => onremove(path), { tip: null })]}
          >
            <button type="button" class="path" onclick={() => onopen(path)}>
              <Icon name={path.endsWith('/') ? 'Folder' : 'File'} />
              {path}
            </button>
          </ContextMenu>
          <IconButton plain icon="Times" label={t('FILE_List_Remove_Bookmark', path)} onclick={() => onremove(path)} />
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .bookmarks {
    display: flex;
    flex: none;
    flex-direction: column;
    max-height: 35%;
    border-block: 1px solid var(--kit-line);
  }

  button {
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  button:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .title {
    flex: none;
    padding: 0.15rem 0.4rem;
  }

  ul {
    margin: 0;
    padding: 0;
    overflow: auto;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
  }

  li > :global(:first-child) {
    flex: 1;
    min-width: 0;
  }

  .path {
    width: 100%;
    padding: 0.1rem 0.4rem 0.1rem 1.2rem;
    overflow-wrap: anywhere;
  }
</style>
