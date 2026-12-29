<!-- Measures by itself, saves the numbers, and then lets the user try how it feels. -->
<script lang="ts">
  import { callApp } from '$lib/api'
  import { inWebview } from '$lib/api/transport'
  import type { Opened } from '../../../../bindings/app/frame-speed'
  import type { PictureInfo } from '../picture'
  import ViewportCanvas from '../ViewportCanvas.svelte'
  import { measure, refreshRate, setups } from './measure'
  import { addedDelay, assess, production } from './gate'
  import { heads, nameOf, numbers, write, type Report } from './report'

  /** For trying it out while working on this page. */
  const isQuick = location.hash === '#quick'

  let stage = $state<'start' | 'running' | 'done'>('start')
  let doing = $state('')
  let failure = $state('')
  let opened = $state<Opened>()
  let report = $state.raw<Report>()
  let baseline = $state<number>()
  let place = $state('')
  let holder = $state<HTMLElement>()
  let planes = $state(true)
  let live = $state({ fps: 0, draw: 0, wait: 0 })

  async function run() {
    stage = 'running'
    const found: Report = {
      baseline,
      quick: isQuick,
      refresh: 0,
      results: [],
      tables: [],
      strict: null,
      webview: inWebview(),
      wasHidden: document.hidden,
      lostFocus: !document.hasFocus(),
    }
    const hide = () => (found.wasHidden ||= document.hidden)
    const blur = () => (found.lostFocus = true)
    const save = async () => (place = await callApp('frame-speed/save', write(found)))
    const watching = new AbortController()
    document.addEventListener('visibilitychange', hide, { signal: watching.signal })
    window.addEventListener('blur', blur, { signal: watching.signal })
    try {
      doing = 'Opening the graphics card'
      opened = found.opened = await callApp('frame-speed/open')
      doing = 'Measuring the screen'
      found.refresh = await refreshRate()
      const { results } = found
      for (const [i, setup] of setups.entries()) {
        doing = `${i + 1} of ${setups.length}: ${nameOf(setup)}`
        const canvas = document.createElement('canvas')
        // As large as its pixels, also when the window is smaller
        canvas.style.width = `${setup.size[0] / devicePixelRatio}px`
        holder?.replaceChildren(canvas)
        try {
          const times = isQuick ? { warmUp: 200, duration: 600 } : {}
          results.push(await measure(opened.viewport, canvas, setup, times))
        } catch (error) {
          results.push({ setup, error: String(error) })
        }
        await save()
      }
      holder?.replaceChildren()
      doing = 'Measuring tables of textures. The window can stand still for a while'
      found.strict = await callApp('frame-speed/strict')
      found.wrongPixels = await callApp('frame-speed/mixed')
      found.tables = await callApp('frame-speed/tables')
      watching.abort()
      found.complete = true
      await save()
      report = found
      await choose()
      stage = 'done'
    } catch (error) {
      failure = found.failure = String(error)
      await save().catch(() => {})
    } finally {
      watching.abort()
    }
  }

  async function choose() {
    if (opened) await callApp('frame-speed/quality', { viewport: opened.viewport, planes, scale: 1 })
  }

  let times: number[] = []
  function count(picture: PictureInfo) {
    const now = performance.now()
    times = [...times.filter((time) => time > now - 1000), now]
    live = { fps: times.length, draw: picture.drawTime, wait: picture.waitTime }
  }
</script>

<main>
  {#if failure}
    <h1>It didn't work</h1>
    <pre>{failure}</pre>
    {#if place}
      <p>What it found until then is in this file, which is what to send back:</p>
      <pre>{place}</pre>
    {/if}
  {:else if stage === 'start'}
    <h1>How fast is the new 3D view?</h1>
    <p>
      This takes about a minute and a half. A scene of stones turns by itself in {setups.length} ways, some of them larger
      than the window.
    </p>
    <p>Close games and videos first. Keep this window visible and focused until the results appear.</p>
    {#if !inWebview()}
      <p>This browser run is for diagnostics. Run the Frame Speed desktop program to check viewport delivery.</p>
    {/if}
    <form
      onsubmit={(event) => {
        event.preventDefault()
        void run()
      }}
    >
      <label>
        C# median input delay in ms (optional)
        <input type="number" min="0" step="any" bind:value={baseline} aria-describedby="comparison" />
      </label>
      <p id="comparison">
        Enter the time from mouse movement to frame submission for a comparable 1080p orbit on this PC. Leave it blank
        if you haven't measured it. The report will still include frame rate and input timings.
      </p>
      <button type="submit">Start</button>
    </form>
  {:else if stage === 'running'}
    <p class="doing">{doing}</p>
    <div class="holder" bind:this={holder}></div>
  {:else if report && opened}
    {const gate = $derived(assess(report))}
    {const sample = $derived(production(report))}
    {const delta = $derived(addedDelay(report, sample))}
    <div class="done">
      <div class="results">
        <h1>
          {gate.status === 'pass'
            ? '1080p delivery passed'
            : gate.status === 'fail'
              ? '1080p delivery fell short'
              : '1080p delivery needs verification'}
        </h1>
        <p>{gate.reason}</p>
        {#if sample}
          <p>
            {sample.fps.toFixed(2)} fps, {sample.inputs} motion samples.
            {#if delta !== undefined}Median delay compared with C# was {delta > 0 ? '+' : ''}{delta.toFixed(2)} ms.{/if}
          </p>
        {/if}
        <p>The results are saved here. Send back this file after each run.</p>
        <pre>{place}</pre>
        <p>
          Then drag in the picture and turn the wheel. Does it follow the mouse as well as Smithbox does now? With the
          right button the pointer disappears, and the picture should turn as fast as with the left one.
        </p>
        <label>
          <input type="checkbox" bind:checked={planes} onchange={choose} />
          Smaller pictures while it moves
        </label>
        <p>
          Pictures in the last second: {live.fps}, drawn in {live.draw.toFixed(1)} ms, ready after another
          {live.wait.toFixed(1)} ms
        </p>
        <table>
          <thead>
            <tr>
              <th></th>
              {#each heads as head (head)}<th>{head}</th>{/each}
            </tr>
          </thead>
          <tbody>
            {#each report.results as result (nameOf(result.setup))}
              <tr>
                <td>{nameOf(result.setup)}</td>
                {#if 'error' in result}
                  <td colspan={heads.length}>{result.error}</td>
                {:else}
                  {#each numbers(result) as cell, i (i)}<td>{cell}</td>{/each}
                {/if}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      <div class="try"><ViewportCanvas viewport={opened.viewport} onpicture={count} lock={[2]} /></div>
    </div>
  {/if}
</main>

<style>
  :global(body) {
    margin: 0;
    background: #1d1f23;
    color: #e4e4e4;
    font:
      15px/1.5 'Segoe UI',
      sans-serif;
  }

  main {
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    height: 100vh;
    padding: 16px;
    overflow: hidden;
  }

  h1 {
    margin: 0 0 8px;
    font-size: 22px;
  }

  p {
    margin: 4px 0;
    max-width: 46em;
  }

  button {
    align-self: start;
    margin-top: 12px;
    padding: 8px 28px;
    font: inherit;
  }

  form {
    margin-top: 1rem;
    overflow: auto;
  }

  input[type='number'] {
    width: 6em;
    margin-left: 0.5em;
    font: inherit;
  }

  pre {
    margin: 4px 0;
    white-space: pre-wrap;
    user-select: all;
  }

  .holder {
    flex: 1;
    overflow: hidden;
  }

  .done {
    display: flex;
    flex: 1;
    gap: 16px;
    min-height: 0;
  }

  .results {
    flex: none;
    width: 700px;
    max-width: 50%;
    overflow: auto;
  }

  .try {
    flex: 1;
    min-width: 0;
  }

  table {
    border-collapse: collapse;
    font-size: 13px;
  }

  td,
  th {
    padding: 1px 10px;
    text-align: right;
  }

  td:first-child {
    text-align: left;
  }
</style>
