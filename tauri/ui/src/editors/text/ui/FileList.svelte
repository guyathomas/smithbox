<!-- The files in the container that this view shows. With the grouped display, those that belong to a title aren't there, as
     they are edited with it. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { EmptyState, ErrorPanel, Progress, t, tooltip, VanillaMark } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { TextFileRow } from '../../../bindings/ed-text/ui'
  import Header from './Header.svelte'
  import { syncMenu, transferMenu } from '../tools/menus'
  import { fileCog, fileMenu, settingKeys } from './menus'
  import Sections, { type Section } from './Sections.svelte'
  import { settingsOf, useText } from './shared.svelte'

  const text = useText()
  const { api, view } = text
  const panel = $derived(text.panel)
  const settings = settingsOf(settingKeys)
  let list = $state<ReturnType<typeof Sections>>()

  const answer = resource(() => api.call('text/view/files', { view: view.view }), {
    outdated: (event, value) => text.outdated(event, value),
  })
  interface Row extends TextFileRow {
    tip: string | null
  }
  const sections = $derived(
    (answer.value?.sections ?? []).map((section): Section<Row> => ({
      key: section.title ?? '',
      title: section.title,
      open: true,
      rows: section.rows.map((row) => ({ ...row, tip: section.hint })),
    })),
  )
  const sources = resource(() => api.call('text/sync/sources'), {
    outdated: (event) => event.kind === 'settings-changed' || event.kind === 'locale-changed',
  })
  const onsearch = (search: string, exact: boolean) => text.search('Files', search, exact)
</script>

{#snippet file(row: Row)}
  <span class="kit-cut">
    <VanillaMark status={row.info.vanilla}>
      <span {@attach tooltip(row.tip ?? undefined)}>{row.label}{row.info.unsaved ? '*' : ''}</span>
    </VanillaMark>
  </span>
{/snippet}

{#snippet empty()}<EmptyState title={t('TEXT_List_No_Match')} />{/snippet}

{#if (answer.error && !answer.value) || (text.answer.error && !panel)}
  <ErrorPanel error={answer.error ?? text.answer.error} onretry={() => (answer.refresh(), text.answer.refresh())} />
{:else if panel && !panel.container}
  <EmptyState title={t('TEXT_Files_Choose_Container')} />
{:else if panel?.container && panel.container.problem !== null}
  <EmptyState title={t('TEXT_Container_Open_Failed', panel.container.displayName)} text={panel.container.problem} />
{:else if panel?.container && !panel.container.read}
  <Progress value={null} label={t('TEXT_Container_Opening', panel.container.displayName)} />
{:else if panel && answer.value}
  <div class="panel">
    <Header
      title={t('TEXT_Window_File_List')}
      cog={() => fileCog(settings.values, settings.set, panel.searches.files, onsearch)}
      search={panel.searches.files}
      {onsearch}
      onleave={() => list?.focus()}
    />
    <Sections
      bind:this={list}
      label={t('TEXT_Window_File_List')}
      {sections}
      id={(row) => row.info.fmg}
      name={(row) => row.label}
      row={file}
      {empty}
      onselect={async ({ info }) => {
        await api.call('text/view/select-file', { view: view.view, fmg: info.fmg }).catch(report)
      }}
      menu={(row) => [
        ...fileMenu(row),
        ...transferMenu(api, view.view, 'File'),
        ...syncMenu(api, view.view, sources.value, panel.container?.container, row.info.fmg),
      ]}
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
</style>
