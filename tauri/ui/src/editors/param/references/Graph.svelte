<!-- The curve of the row that is active in a view (`CalcCorrectGraphHelper`). Nothing for params without one. -->
<script lang="ts">
  import { resource, useProject, type Event } from '$lib/api'
  import { Button, Icon, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import { axisTexts, linePath, ticks, valueText } from './chart'

  let { view }: { view: number } = $props()

  const api = useProject()

  const outdated = (event: Event, docs: number[] | undefined) =>
    (event.kind === 'view-changed' && event.project === api.id && event.editor === 'param' && event.view === view) ||
    event.kind === 'settings-changed' ||
    event.kind === 'locale-changed' ||
    (event.kind === 'doc-changed' &&
      event.project === api.id &&
      (!docs || event.docs.some((doc) => docs.includes(doc))))
  const answer = resource(() => api.call('param/references/graph', { view }), {
    outdated: (event, graph) => outdated(event, graph?.docs),
  })
  const graph = $derived(answer.value)

  /** Of the plot, in pixels. */
  let width = $state(0)
  let height = $state(0)
  const values = $derived(graph?.values ?? [])
  const last = $derived(values.length - 1)
  const start = $derived(graph?.start ?? 0)
  const min = $derived(graph?.min ?? 0)
  const max = $derived(graph?.max ?? 1)
  const x = (step: number) => (step / Math.max(1, last)) * width
  const y = (value: number) => (1 - (value - min) / (max - min)) * height

  const across = $derived(ticks(start, start + last, width / 70, 1))
  const up = $derived(ticks(min, max, height / 40))
  const acrossTexts = $derived(axisTexts(across))
  const upTexts = $derived(axisTexts(up))
  const widest = $derived(upTexts.reduce((a, b) => (b.length > a.length ? b : a), ''))

  /** The step that is read off, by the pointer or the keyboard. */
  let read = $state<number>()
  const at = $derived(read === undefined ? undefined : Math.min(read, last))

  function point(event: PointerEvent & { currentTarget: HTMLElement }) {
    const box = event.currentTarget.getBoundingClientRect()
    read = Math.max(0, Math.min(Math.round(((event.clientX - box.left) / box.width) * last), last))
  }

  function key(event: KeyboardEvent) {
    const now = at ?? 0
    const page = Math.max(1, Math.round(last / 10))
    if (event.key === 'ArrowRight' || event.key === 'ArrowUp') read = Math.min(now + 1, last)
    else if (event.key === 'ArrowLeft' || event.key === 'ArrowDown') read = Math.max(now - 1, 0)
    else if (event.key === 'PageUp') read = Math.min(now + page, last)
    else if (event.key === 'PageDown') read = Math.max(now - page, 0)
    else if (event.key === 'Home') read = 0
    else if (event.key === 'End') read = last
    else return
    event.preventDefault()
    event.stopPropagation()
  }

  const save = () => void api.startTask('param/references/export-graph', { view }).done.catch(report)
</script>

{#if graph}
  <section class="graph" aria-label={t('PARAM_FieldDecorator_Graph_Title')}>
    <div class="head">
      <span class="title kit-cut">{graph.y || t('PARAM_FieldDecorator_Graph_Title')}</span>
      {#if graph.problem === null}
        <Button tip={t('PARAM_FieldDecorator_Graph_Action_Export_To_CSV_TT')} onclick={save}>
          {t('PARAM_FieldDecorator_Graph_Action_Export_To_CSV')}
        </Button>
      {/if}
    </div>
    {#if graph.problem !== null}
      <p class="problem"><Icon name="ExclamationTriangle" /> {graph.problem}</p>
    {:else}
      <div class="frame">
        <div class="up" aria-hidden="true">
          <span class="widest">{widest}</span>
          {#each up as tick, index (tick)}
            <span class="tick" style:top="{y(tick)}px">{upTexts[index]}</span>
          {/each}
        </div>
        <div
          class="plot"
          role="slider"
          tabindex="0"
          aria-label={graph.y || t('PARAM_FieldDecorator_Graph_Title')}
          aria-valuemin={start}
          aria-valuemax={start + last}
          aria-valuenow={start + (at ?? 0)}
          aria-valuetext="{graph.x} {valueText(start + (at ?? 0))}: {valueText(values[at ?? 0]!)}"
          bind:clientWidth={width}
          bind:clientHeight={height}
          onpointermove={point}
          onpointerleave={() => (read = undefined)}
          onfocus={(event) => {
            if (event.currentTarget.matches(':focus-visible')) read ??= 0
          }}
          onblur={() => (read = undefined)}
          onkeydown={key}
        >
          <svg {width} {height} aria-hidden="true">
            {#each up as tick (tick)}
              <line class="grid" x1="0" x2={width} y1={y(tick)} y2={y(tick)} />
            {/each}
            <path class="line" d={linePath(values, width, y)} />
            {#if at !== undefined}
              <line class="cross" x1={x(at)} x2={x(at)} y1="0" y2={height} />
              <circle class="dot" cx={x(at)} cy={y(values[at]!)} r="4" />
            {/if}
          </svg>
          {#if at !== undefined}
            {const isLeft = $derived(x(at) > width / 2)}
            <div
              class="readout"
              style:left={isLeft ? undefined : `${x(at) + 10}px`}
              style:right={isLeft ? `${width - x(at) + 10}px` : undefined}
            >
              <strong>{valueText(values[at]!)}</strong>
              {graph.y}
              <span class="step">{graph.x} {valueText(start + at)}</span>
            </div>
          {/if}
        </div>
        <div class="across" aria-hidden="true">
          {#each across as tick, index (tick)}
            <span class="tick" style:left="{x(tick - start)}px">{acrossTexts[index]}</span>
          {/each}
        </div>
        {#if graph.x}<div class="name kit-cut">{graph.x}</div>{/if}
      </div>
    {/if}
  </section>
{/if}

<style>
  .graph {
    display: flex;
    flex: none;
    flex-direction: column;
    max-height: 60%;
    padding: 0.3rem 0.6rem;
    border-top: 1px solid var(--kit-line);
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.4rem;
    min-height: var(--kit-control);
  }

  .title {
    font-weight: 600;
  }

  .problem {
    margin: 0.2rem 0;
    color: var(--ImGui_Warning_Text_Color);
  }

  .frame {
    display: grid;
    flex: 0 1 18rem;
    grid-template-columns: auto minmax(0, 1fr);
    grid-template-rows: minmax(4rem, 1fr) auto auto;
    gap: 0.2rem 0.4rem;
    min-height: 0;
    padding: 0.6rem 0.8rem 0 0;
    color: var(--kit-muted);
    font-size: var(--kit-small);
    font-variant-numeric: tabular-nums;
  }

  .up,
  .across {
    position: relative;
  }

  .across {
    grid-column: 2;
    height: 1.2rem;
  }

  .widest {
    visibility: hidden;
  }

  .tick {
    position: absolute;
    white-space: nowrap;
  }

  .up .tick {
    right: 0;
    transform: translateY(-50%);
  }

  .across .tick {
    transform: translateX(-50%);
  }

  .name {
    grid-column: 2;
    text-align: center;
  }

  .plot {
    position: relative;
    min-width: 0;
    min-height: 0;
    border-bottom: 1px solid var(--kit-line);
    cursor: crosshair;
  }

  svg {
    position: absolute;
    inset: 0;
    overflow: hidden;
  }

  .grid {
    stroke: var(--kit-faint);
  }

  .line {
    fill: none;
    stroke: var(--kit-text);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .cross {
    stroke: var(--kit-muted);
  }

  .dot {
    fill: var(--kit-text);
    stroke: var(--ImGui_MainBg);
    stroke-width: 2;
  }

  .readout {
    position: absolute;
    top: 0;
    max-width: 50%;
    padding: 0.2rem 0.5rem;
    border: 1px solid var(--kit-line);
    background: var(--ImGui_PopupBg);
    pointer-events: none;
  }

  .readout strong {
    color: var(--kit-text);
  }

  .step {
    display: block;
  }
</style>
