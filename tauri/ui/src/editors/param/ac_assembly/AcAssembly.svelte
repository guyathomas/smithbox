<!-- The design of the AC that is the active row. The program reads all designs when the tool is first shown. -->
<script lang="ts">
  import { ApiError, resource, useProject, type FailedFile } from '$lib/api'
  import { Button, EmptyState, ErrorPanel, Progress, t, TextField, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { AcName } from '../../../bindings/ed-param/ac_assembly'
  import { panelOutdated } from '../ui_shell_lists/shared'
  import { choicesOf } from './choices.svelte'
  import NewDesign from './NewDesign.svelte'
  import Paint from './Paint.svelte'
  import Parts from './Parts.svelte'
  import Section from './Section.svelte'

  const api = useProject()
  const view = useView()

  const choices = $derived(choicesOf(api.id, view.view))

  const outdated = panelOutdated(api.id, () => view.view)
  const answer = resource(
    () => {
      const { typed, template } = choices
      return api.call('param/ac-assembly/panel', { view: view.view, typed: typed ?? null, template })
    },
    {
      outdated: (event, value) =>
        outdated(event, value) || (event.kind === 'files-changed' && event.project === api.id),
    },
  )
  const panel = $derived(answer.value)

  let isLoading = false
  let loadError = $state.raw<ApiError>()

  async function load() {
    if (isLoading) return
    isLoading = true
    loadError = undefined
    try {
      await api.startTask('param/ac-assembly/load').done
    } catch (error) {
      loadError = ApiError.from(error)
    }
    isLoading = false
    answer.refresh()
  }

  // Also after the params were loaded again, which closes the designs
  $effect(() => {
    if (panel?.isAvailable && !panel.isLoaded && !loadError) void load()
  })

  let isSaving = $state(false)
  let failed = $state.raw<FailedFile[]>([])
  let saveError = $state.raw<ApiError>()

  async function save() {
    isSaving = true
    failed = []
    saveError = undefined
    try {
      failed = (await api.startTask('param/ac-assembly/save').done).failed
    } catch (error) {
      saveError = ApiError.from(error)
    }
    isSaving = false
  }

  const names = $derived(
    [
      { name: 'AcName' as const, text: panel?.design?.acName },
      { name: 'DataName' as const, text: panel?.design?.dataName },
    ].flatMap(({ name, text }) => (typeof text === 'string' ? [{ name, text }] : [])),
  )
  const rename = (text: string, place: { design: number; name: AcName }) =>
    api.call('param/ac-assembly/rename', { ...place, text })
</script>

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel && !panel.isAvailable}
  <EmptyState title={t('PARAM_AcAssembly_Other_Game')} />
{:else if panel && !panel.isLoaded}
  {#if loadError}
    <ErrorPanel error={loadError} onretry={load} />
  {:else}
    <div class="loading"><Progress value={null} label={t('PARAM_AcAssembly_Loading')} /></div>
  {/if}
{:else if panel}
  {const { row, create, design, error } = $derived(panel)}
  <div class="tool">
    <div class="content">
      <p class="hint">{t('PARAM_AcAssembly_Hint')}</p>
      {#if row}
        <div class="row kit-selectable">
          <span>{t('PARAM_AcAssembly_Row', row.id, row.name)}</span>
          <span>{t('PARAM_AcAssembly_AssemDataID', row.assemDataId ?? '-')}</span>
          {#if design}
            <span class="hint">
              {t(
                'PARAM_AcAssembly_File',
                design.file,
                design.isCompressed ? 'ASMC' : t('PARAM_AcAssembly_Uncompressed'),
                design.assembleVersion,
              )}
            </span>
          {/if}
        </div>
      {:else}
        <EmptyState title={t('PARAM_AcAssembly_Select_Row')} />
      {/if}
      {#if row && create}
        <NewDesign {row} {create} {choices} />
      {/if}
      {#if error}<ErrorPanel {error} />{/if}
      {#if row && design}
        {#if names.length}
          <Section title={t('PARAM_AcAssembly_Header_Names')} tip={t('PARAM_AcAssembly_Header_Names_TT')}>
            <div class="names">
              {#each names as { name, text } (name)}
                {const label = $derived(t(`PARAM_AcAssembly_${name}`))}
                <span {@attach tooltip(t(`PARAM_AcAssembly_${name}_TT`))}>{label}</span>
                <TextField value={text} target={{ design: design.id, name }} {label} oncommit={rename} />
              {/each}
            </div>
          </Section>
        {/if}
        <Parts {design} {row} />
        {#if design.records.length}<Paint {design} {choices} />{/if}
      {/if}
    </div>
    <div class="bottom">
      {#if saveError}<ErrorPanel error={saveError} compact />{/if}
      {#each failed as { name, error } (name)}<ErrorPanel title={name} {error} compact />{/each}
      <div class="save">
        <Button
          icon="FloppyO"
          tip={t('PARAM_AcAssembly_Save_TT')}
          disabled={!panel.isUnsaved || isSaving}
          onclick={save}
        >
          {t('PARAM_AcAssembly_Save')}
        </Button>
        <span class="hint" role="status">{panel.isUnsaved ? t('PARAM_AcAssembly_Unsaved') : ''}</span>
      </div>
    </div>
  </div>
{/if}

<style>
  .loading {
    padding: 0.8rem;
  }

  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .content {
    container-type: inline-size;
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.9rem;
    min-height: 0;
    padding: 0.6rem;
    overflow: auto;
  }

  .hint {
    margin: 0;
    color: var(--kit-muted);
  }

  .row {
    display: flex;
    flex-direction: column;
    overflow-wrap: anywhere;
  }

  .names {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: 0.25rem 0.6rem;
    align-items: baseline;
    width: 100%;
  }

  .bottom {
    flex: none;
    border-top: 1px solid var(--kit-line);
  }

  .save {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.4rem 0.6rem;
  }
</style>
