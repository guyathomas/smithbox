<script lang="ts">
  import { onDestroy, tick } from 'svelte'
  import { ApiError, platform, resource, type Task } from '$lib/api'
  import { Button, Checkbox, Combo, confirm, ErrorPanel, finishEdits, NumberField, Section, t } from '$lib/kit'
  import type { PortLog, PortMaps, PortPair, PortReport, PortRequest } from '../../../bindings/ed-maptools/port'
  import { unloadMaps } from '../../map/ui/files'
  import { isOf, run, useMaps } from '../../map/ui/shared.svelte'

  let {
    pair,
    source,
    path,
    busy = $bindable(),
  }: {
    pair: PortPair
    source: string
    path: string
    busy: boolean
  } = $props()
  const { api, view } = useMaps()
  let listing: Task<PortMaps> | undefined
  const maps = resource(
    () => {
      listing = api.startTask('map/port/maps', { source })
      return listing.done
    },
    { outdated: () => false },
  )
  onDestroy(() => {
    if (maps.loading && listing) run(listing.cancel())
  })
  const open = resource(() => api.call('map/maps', { view: view.view }), {
    outdated: (e) => isOf(e, api.id) || (e.kind === 'files-changed' && e.project === api.id),
  })
  const loaded = $derived(new Set((open.value ?? []).filter((m) => m.open).map((m) => m.name)))
  const ready = resource(() => api.call('map/port/params-ready'), {
    outdated: (e) =>
      (e.kind === 'doc-changed' || e.kind === 'files-changed' || (e.kind === 'view-changed' && e.editor === 'param')) &&
      e.project === api.id,
  })
  let sourceMap = $state('')
  let targetMap = $state('')
  let offset = $state(['0', '0', '0'])
  let clearTarget = $state(false)
  let collision = $state(true)
  let objects = $state(true)
  let breakables = $state(true)
  let lightShell = $state(false)
  let progress = $state<number | null>(null)
  let message = $state('')
  let log = $state.raw<PortLog>()
  let tail = $state<HTMLDivElement>()
  let error = $state.raw<ApiError>()
  let result = $state.raw<PortReport>()
  let current = $state.raw<Task<PortReport>>()
  const validOffset = (s: string) => !!s.trim() && Number.isFinite(Math.fround(Number(s)))
  const canRun = $derived(
    offset.every(validOffset) &&
      !busy &&
      !maps.loading &&
      !maps.error &&
      maps.value?.source.includes(sourceMap) &&
      maps.value?.target.includes(targetMap) &&
      (!pair.objects || !objects || ready.value),
  )
  const param = 'AssetEnvironmentGeometryParam'
  function editOffset(index: number, value: string) {
    const v = Number(value)
    if (!validOffset(value)) {
      offset[index] = value
      return
    }
    offset[index] = String(v)
  }
  async function port() {
    finishEdits()
    if (!canRun) return
    const request: PortRequest = {
      source,
      sourceMap,
      targetMap,
      offset: [Number(offset[0]), Number(offset[1]), Number(offset[2])],
      clearTarget,
      collision,
      objects: objects && pair.objects,
      breakables: breakables || !pair.breakables,
      lightShell: lightShell && pair.lightShell,
    }
    busy = true
    error = undefined
    result = undefined
    progress = null
    message = ''
    log = undefined
    let task: number | undefined
    let nextRead = 0
    let reading = false
    let finished = false
    async function refresh(id: number, final: boolean) {
      // A delayed response must not replace the final report or the next run.
      const snapshot = await api.call('map/port/log', { task: id }).catch(() => undefined)
      if (!snapshot || (finished && !final)) return
      const follow = !tail || tail.scrollHeight - tail.scrollTop - tail.clientHeight < 8
      log = snapshot
      await tick()
      if (follow && tail) tail.scrollTop = tail.scrollHeight
    }
    try {
      const opened = await api.call('map/maps', { view: view.view })
      if (opened.some((m) => m.open && m.name === request.targetMap)) {
        if (
          !(await confirm({
            title: t('MAP_Port_Unload_Prompt_Title'),
            text: t('MAP_Port_Unload_Prompt', request.targetMap),
          }))
        )
          return
        if (!(await unloadMaps(api, [request.targetMap]))) return
      }
      current = api.startTask('map/port/run', request, {
        onprogress: (state) => {
          progress = state.progress
          message = state.message
          task = state.id
          if (!reading && performance.now() >= nextRead) {
            reading = true
            nextRead = performance.now() + 200
            void refresh(task, false).finally(() => (reading = false))
          }
        },
      })
      result = await current.done
    } catch (e) {
      finished = true
      error = ApiError.from(e)
      if (task !== undefined) await refresh(task, true)
    } finally {
      finished = true
      current = undefined
      busy = false
    }
  }
  const selectedMaps = $derived(maps.value)
</script>

{#if maps.error}
  <ErrorPanel error={maps.error} onretry={maps.refresh} />
{:else if maps.loading}
  <p>{t('PORT_Reading_Maps')}</p>
{:else if selectedMaps}
  <Section title={t('MAP_Port_Maps_Header')} tip={t('MAP_Port_Maps_Header_TT')}>
    <div class="maps">
      <div class="pick">
        {t(pair.sourceMapKey)}
        <Combo
          label={t(pair.sourceMapKey)}
          value={sourceMap}
          text={sourceMap || t('PORT_Pick_Map')}
          disabled={busy}
          options={selectedMaps.source.map((value) => ({ value, label: value }))}
          onselect={(v) => (sourceMap = v)}
        />
      </div>
      <div class="pick">
        {t('PORT_Target_Map')}
        <Combo
          label={t('PORT_Target_Map')}
          value={targetMap}
          text={targetMap || t('PORT_Pick_Map')}
          disabled={busy}
          options={selectedMaps.target.map((value) => ({
            value,
            label: loaded.has(value) ? t('MAP_Port_Map_Loaded_Suffix', value) : value,
          }))}
          onselect={(v) => (targetMap = v)}
        />
      </div>
    </div>
    {#if loaded.has(targetMap)}<p class="warning">{t('MAP_Port_Target_Loaded', targetMap)}</p>{/if}
  </Section>
  <Section title={t('MAP_Port_Options_Header')} tip={t('MAP_Port_Options_Header_TT')}>
    <div class="options">
      <span>{t('PORT_Offset')}</span>
      <div class="axes">
        {#each ['X', 'Y', 'Z'] as axis, i (axis)}
          <label>
            {axis}
            <NumberField
              value={offset[i] ?? '0'}
              label={t('PORT_Offset') + ' ' + axis}
              disabled={busy}
              title={t('PORT_Offset_TT')}
              error={validOffset(offset[i] ?? '') ? undefined : t('PORT_Offset_TT')}
              oncommit={(v) => editOffset(i, v)}
            />
          </label>
        {/each}
      </div>
      <Checkbox
        checked={clearTarget}
        disabled={busy}
        tip={t('PORT_Clear_Target_TT')}
        onchange={(v) => (clearTarget = v)}
      >
        {t('PORT_Clear_Target')}
      </Checkbox>
      <Checkbox
        checked={collision}
        disabled={busy}
        tip={t('PORT_Collision_TT' + pair.suffix)}
        onchange={(v) => (collision = v)}
      >
        {t('PORT_Collision')}
      </Checkbox>
      {#if pair.objects}
        <Checkbox
          checked={objects}
          disabled={busy}
          tip={t('PORT_Objects_TT' + pair.suffix)}
          onchange={(v) => (objects = v)}
        >
          {t('PORT_Objects' + pair.suffix)}
        </Checkbox>
      {/if}
      {#if pair.breakables}
        <div class="child">
          <Checkbox
            checked={breakables}
            disabled={busy || !objects}
            tip={t('PORT_Breakables_TT')}
            onchange={(v) => (breakables = v)}
          >
            {t('PORT_Breakables')}
          </Checkbox>
        </div>
      {/if}
      {#if pair.lightShell}
        <Checkbox checked={lightShell} disabled={busy} tip={t('PORT_LightShell_TT')} onchange={(v) => (lightShell = v)}>
          {t('PORT_LightShell')}
        </Checkbox>
      {/if}
    </div>
    {#if pair.objects && objects}
      {#if ready.error}<ErrorPanel error={ready.error} onretry={ready.refresh} />
      {:else if ready.value}<p>{t('MAP_Port_Params_Note')}</p>
      {:else if !ready.loading}<p class="warning">{t('MAP_Port_Params_Not_Ready', param)}</p>{/if}
    {/if}
  </Section>
  <Section title={t('MAP_Port_Actions_Header')}>
    <Button primary disabled={!canRun} tip={t('PORT_Run_TT', path)} onclick={() => run(port())}>{t('PORT_Run')}</Button>
  </Section>
{/if}
{#if current || error || result}
  <Section title={t('MAP_Port_Progress_Header')}>
    {#if current}
      <p>{message}</p>
      <progress max="1" value={progress ?? undefined}></progress>
      <p class="warning">{t('MAP_Port_Running_Note', targetMap)}</p>
      <Button onclick={() => current && run(current.cancel())}>{t('PORT_Cancel')}</Button>
    {:else if error}
      <ErrorPanel {error} />
      {#if log?.reportPath}
        {const failedReport = $derived(log.reportPath)}
        <Button plain tip={failedReport} onclick={() => run(platform.revealFile(failedReport))}>
          <span class="path">{t('PORT_Report_At', failedReport)}</span>
        </Button>
      {/if}
    {:else if result}
      {const report = $derived(result)}
      <p>{t('PORT_Finished', 0, report.warnings.length)}</p>
      {#if report.rows}<p>{t('MAP_Port_Params_Applied', report.rows, param)}</p>{/if}
      <Button plain tip={report.reportPath} onclick={() => run(platform.revealFile(report.reportPath))}>
        <span class="path">{t('PORT_Report_At', report.reportPath)}</span>
      </Button>
      <div class="log">
        {#each report.warnings as line, i (i)}<p class="warning">{line}</p>{/each}
        {#each report.notes as line, i (i)}<p>{line}</p>{/each}
      </div>
    {/if}
    {#if !result && log?.lines.length}
      <div class="log" role="log" bind:this={tail}>
        {#each log.lines as line, i (i)}<p class={{ warning: line.warning }}>{line.text}</p>{/each}
      </div>
    {/if}
  </Section>
{/if}

<style>
  .maps,
  .options,
  label,
  .pick {
    display: grid;
    gap: 0.3rem;
  }
  .maps {
    grid-template-columns: repeat(auto-fit, minmax(min(12rem, 100%), 1fr));
  }
  .axes {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.4rem;
  }
  .axes label {
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
  }
  .child {
    padding-inline-start: 1.35rem;
  }
  .warning {
    color: var(--kit-warning);
  }
  .path,
  p {
    overflow-wrap: anywhere;
    white-space: normal;
    margin: 0.3rem 0;
  }
  .log {
    overflow: auto;
    max-height: 19rem;
    color: var(--kit-muted);
  }
  progress {
    width: 100%;
  }
</style>
