<!-- Holds data that was loaded once, to apply it to as many places as needed (`GparamDataTransferTool.cs`). -->
<script lang="ts">
  import { resource, useProject, type ListRow } from '$lib/api'
  import { Button, ErrorPanel, Select, t, VirtualList } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { GparamDataSource } from '../../../bindings/ed-gparam/transfer'
  import Section from '../search_massedit/Section.svelte'
  import { panelOutdated, run, settingsOf } from '../ui/shared.svelte'
  import { apply, load, pickExport, pickImport } from './actions.svelte'
  import { modeOf, modeOptions, modeSettings, modeTip, saveMode } from './modes'
  import Result from './Result.svelte'

  const api = useProject()
  const view = useView()
  const settings = settingsOf(modeSettings)

  let round = $state(0)
  const place = 'Tool'
  const of = $derived({ view: view.view, place } as const)
  const answer = resource(
    () => {
      void round
      return api.call('gparam/transfer/loaded', of)
    },
    { outdated: (event) => event.kind === 'locale-changed' },
  )
  const loaded = $derived(answer.value ?? undefined)
  const check = resource(
    async () => (loaded ? await api.call('gparam/transfer/check', { ...of, mode: null }) : undefined),
    { outdated: (event) => panelOutdated(api.id, () => view.view)(event, null) },
  )
  let showItems = $state(true)

  let failure = $state.raw<unknown>()
  async function act(what: () => Promise<unknown>) {
    failure = undefined
    try {
      await what()
    } catch (reason) {
      failure = reason
    }
    round++
  }

  const loadFrom = (from: GparamDataSource) => load(api, view.view, place, from)
  const loadFile = async () => {
    const path = await pickImport()
    if (path !== null) await loadFrom({ kind: 'File', path })
  }
  const save = async () => {
    const path = await pickExport()
    if (path !== null) await api.startTask('gparam/transfer/save-loaded', { ...of, path }).done
  }
  const applyNow = async () => {
    if (loaded)
      await apply(api, view.view, place, loaded, await api.call('gparam/transfer/check', { ...of, mode: null }))
  }
</script>

{#snippet line(row: ListRow)}
  <span class="kit-cut">{row.cells[0]}</span>
{/snippet}

<div class="tool">
  <p class="hint">{t('GPARAM_Transfer_Panel_Hint')}</p>
  <Section title={t('GPARAM_Transfer_Panel_Data_Header')} tip={t('GPARAM_Transfer_Panel_Data_Header_TT')}>
    <p class="lines">{loaded?.description ?? t('GPARAM_Transfer_Panel_No_Data')}</p>
    <div class="buttons">
      <Button
        tip={t('GPARAM_Transfer_Panel_Load_Clipboard_TT')}
        onclick={() => act(() => loadFrom({ kind: 'Clipboard' }))}
      >
        {t('GPARAM_Transfer_Panel_Load_Clipboard')}
      </Button>
      <Button tip={t('GPARAM_Transfer_Panel_Load_File_TT')} onclick={() => act(loadFile)}>
        {t('GPARAM_Transfer_Panel_Load_File')}
      </Button>
      <Button
        tip={t('GPARAM_Transfer_Panel_Clear_TT')}
        disabled={!loaded}
        onclick={() => act(() => api.call('gparam/transfer/clear', of))}
      >
        {t('GPARAM_Transfer_Panel_Clear')}
      </Button>
    </div>
  </Section>
  {#if failure ?? answer.error}<ErrorPanel error={failure ?? answer.error} compact />{/if}
  {#if loaded}
    {const title = $derived(t('GPARAM_Transfer_Panel_Items_Header', loaded.items))}
    <Section {title} tip={t('GPARAM_Transfer_Panel_Items_Header_TT')} bind:open={showItems}>
      {#if showItems && loaded.items}
        <div class="items" style:height="{Math.min(loaded.items, 8) * 1.8 + 0.5}rem">
          <VirtualList
            source="gparam/transfer/items"
            args={{ ...of, id: loaded.id }}
            label={title}
            row={line}
            multiple={false}
            outdated={(event) =>
              event.kind === 'settings-changed' || event.kind === 'locale-changed' ? 'rows' : undefined}
          />
        </div>
      {/if}
    </Section>
    {const mode = $derived(modeOf(loaded.kind, settings.values))}
    <Section title={t('GPARAM_Transfer_Panel_Mode_Header')} tip={t('GPARAM_Transfer_Panel_Mode_Header_TT')}>
      <Select
        value={String(mode)}
        options={modeOptions(loaded.kind)}
        onselect={(mode) => run(saveMode(loaded.kind, Number(mode)))}
        label={t('GPARAM_Transfer_Panel_Mode_Header')}
        tip={modeTip(loaded.kind, mode)}
      />
    </Section>
    <Section title={t('GPARAM_Transfer_Panel_Result_Header')} tip={t('GPARAM_Transfer_Panel_Result_Header_TT')}>
      <Result check={check.value} />
    </Section>
    <Section title={t('GPARAM_Transfer_Panel_Actions_Header')}>
      <div class="buttons">
        <Button
          primary
          tip={t('GPARAM_Transfer_Panel_Apply_TT')}
          disabled={!check.value || check.value.error !== null}
          onclick={() => act(applyNow)}
        >
          {t('GPARAM_Transfer_Panel_Apply')}
        </Button>
        <Button tip={t('GPARAM_Transfer_Panel_Save_TT')} onclick={() => act(save)}>
          {t('GPARAM_Transfer_Panel_Save')}
        </Button>
        <Button
          tip={t('GPARAM_Transfer_Panel_Copy_Json_TT')}
          onclick={() => act(() => api.startTask('gparam/transfer/copy-loaded', of).done)}
        >
          {t('GPARAM_Transfer_Panel_Copy_Json')}
        </Button>
      </div>
    </Section>
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  .hint {
    margin: 0;
    color: var(--kit-muted);
  }

  .lines {
    white-space: pre-line;
  }

  .items {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
