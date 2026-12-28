<script lang="ts">
  import { onMount, untrack } from 'svelte'
  import { platform } from '$lib/api'
  import type { ReleaseProject } from '../../../bindings/ed-project/release'
  import { Button, ErrorPanel, HelpButton, Progress, Section, TextArea, TextField, t, tooltip } from '$lib/kit'
  import { report, shell } from '$lib/shell'
  import Contents from './Contents.svelte'
  import { label, size } from './contents'
  import { Release } from './release-state.svelte'

  let { project }: { project: ReleaseProject } = $props()
  const release = new Release(untrack(() => project))
  const dirty = $derived.by(() => {
    if (project.open === null) return ''
    const editors = new Set(shell.unsaved.get(project.open)?.map((file) => file.editor))
    return [...editors]
      .map((id) => {
        const editor = shell.available.find((e) => e.id === id)
        return editor ? t(editor.title) : id
      })
      .join(', ')
  })
  const locked = $derived(release.locked)
  const tip = (key: string) => label(key + '_TT')

  onMount(() => {
    void release.refresh()
    return () => release.dispose()
  })
</script>

<div class="release">
  <strong class="kit-selectable path">{project.name}</strong>
  <div class="kit-selectable path">{project.projectPath}</div>
  <p>{label('Intro')}</p>
  {#if dirty}<p class="warning" role="note">{label('Unsaved_Warning', dirty)}</p>{/if}

  {#if release.settings}
    {const settings = $derived(release.settings)}
    {const plan = $derived(release.plan)}
    <Section title={label('Header_Archive')} tip={tip('Header_Archive')}>
      <div class="fields">
        <span {@attach tooltip(tip('Output_Folder'))}>{label('Output_Folder')}</span>
        <div class="folder">
          <TextField
            value={settings.OutputFolder}
            label={label('Output_Folder')}
            placeholder={plan?.folder ?? ''}
            disabled={locked}
            oncommit={(value) => release.change({ OutputFolder: value })}
          />
          <Button
            disabled={locked}
            icon="FolderOpen"
            tip={tip('Select_Output_Folder')}
            onclick={() => void release.browse().catch(report)}
          >
            {label('Select_Output_Folder')}
          </Button>
          <Button
            disabled={locked || !!release.saving || !plan || release.saveFailed}
            tip={tip('Open_Output_Folder')}
            onclick={() => plan && void platform.openFolder(plan.folder).catch(report)}
          >
            {label('Open_Output_Folder')}
          </Button>
        </div>
        <span {@attach tooltip(tip('Archive_Name'))}>{label('Archive_Name')}</span>
        <TextField
          value={settings.ArchiveName}
          label={label('Archive_Name')}
          placeholder={project.name}
          disabled={locked}
          maxlength={255}
          oncommit={(value) => release.change({ ArchiveName: value })}
        />
        <span {@attach tooltip(tip('Root_Folder'))}>{label('Root_Folder')}</span>
        <TextField
          value={settings.RootFolder}
          label={label('Root_Folder')}
          placeholder={label('Root_Folder_Hint')}
          disabled={locked}
          maxlength={255}
          oncommit={(value) => release.change({ RootFolder: value })}
        />
      </div>
    </Section>

    <Section title={label('Header_Exclusions')} tip={tip('Header_Exclusions')}>
      <p class="muted">{label('Builtin_Rules')}</p>
      <div class="patterns">
        <span {@attach tooltip(tip('Patterns'))}>{label('Patterns')}</span>
        <HelpButton title={label('Patterns')} texts={[1, 2, 3].map((n) => label('Patterns_Help_' + n))} />
      </div>
      <TextArea
        value={settings.ExcludePatterns.join('\n')}
        rows={4}
        label={label('Patterns')}
        disabled={locked}
        maxlength={8192}
        oncommit={(value) => release.change({ ExcludePatterns: value.split('\n') })}
      />
    </Section>
  {/if}

  {#if release.error}
    {#if release.saveFailed}<p class="warning">{label('Saving_Failed')}</p>{/if}
    <ErrorPanel error={release.error} compact />
  {/if}

  <Section title={label('Header_Contents')} tip={tip('Header_Contents')}>
    <div class="actions">
      <Button
        disabled={locked || release.scanning || !!release.saving}
        tip={tip('Refresh')}
        onclick={() => void release.refresh()}
      >
        {label(release.saveFailed ? 'Reload' : 'Refresh')}
      </Button>
      {#if release.saving}<span role="status">{label('Saving')}</span>
      {:else if release.scanning}
        <Progress label={label('Scanning')} value={null} oncancel={() => void release.cancel()} />
      {:else if release.list}
        {const scan = $derived(release.list)}
        <span role="status">
          {label(
            'Summary',
            scan.included.length,
            size(scan.includedSize),
            scan.excludedFileCount,
            size(scan.excludedSize),
          )}
        </span>
      {:else}<p>{label(release.plan ? 'Stale' : 'Not_Scanned')}</p>{/if}
    </div>
    {#if release.list}
      {#if release.list.incompleteCounts}<p class="warning">{label('Incomplete')}</p>{/if}
      <Contents entries={release.list.excluded} excluded />
      <Contents entries={release.list.included} prefix={release.plan?.prefix ?? ''} />
    {/if}
  </Section>

  {#if release.plan}
    <Section title={label('Header_Create')}>
      <p class="kit-selectable path">{label('Target', release.plan.target)}</p>
      {#if release.building}
        {const total = $derived(release.list?.included.length ?? 0)}
        <Progress
          label={label('Create')}
          value={release.progress}
          message={label('Progress', Math.round((release.progress ?? 0) * total), total)}
        />
        <Button onclick={() => void release.cancel()} tip={tip('Cancel')}>{label('Cancel')}</Button>
      {:else}
        <div class="actions">
          <Button
            primary
            tip={tip('Create')}
            disabled={locked ||
              !!release.saving ||
              release.saveFailed ||
              (!release.list?.included.length && tip('Create_Disabled'))}
            onclick={() => void release.create()}
          >
            {label('Create')}
          </Button>
          {#if release.created}
            <Button tip={tip('Show_Zip')} onclick={() => void platform.openFolder(release.created).catch(report)}>
              {label('Show_Zip')}
            </Button>
          {/if}
        </div>
      {/if}
      {#if release.result}<p class="kit-selectable path" role="status">{release.result}</p>{/if}
    </Section>
  {/if}
</div>

<style>
  .release {
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
    width: 100%;
    min-height: 0;
    padding: 0.9rem;
    overflow: auto;
    container: release / inline-size;
  }
  .release > :global(*) {
    flex: none;
    max-width: 76rem;
  }
  .release p {
    margin: 0;
  }
  .path {
    overflow-wrap: anywhere;
  }
  .muted {
    color: var(--kit-muted);
  }
  .warning {
    color: var(--ImGui_Logger_Warning_Color, #d89f4f);
  }
  .fields {
    display: grid;
    grid-template-columns: minmax(8rem, max-content) minmax(0, 1fr);
    gap: 0.55rem 1rem;
    align-items: center;
  }
  .folder,
  .patterns,
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.45rem;
    min-width: 0;
  }
  .folder > :global(:first-child) {
    flex: 1 1 16rem;
    min-width: 0;
  }
  @container release (max-width: 40rem) {
    .fields {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
