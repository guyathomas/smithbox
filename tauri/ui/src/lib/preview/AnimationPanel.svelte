<script lang="ts">
  import type { Snippet } from 'svelte'
  import { ApiError } from '$lib/api'
  import { Button, Checkbox, EmptyState, ErrorPanel, RangeField, Rows, SearchField, t } from '$lib/kit'
  import Part from '$lib/viewport/panels/Part.svelte'
  import Row from '$lib/viewport/panels/Row.svelte'
  import type { Catalog } from '../../bindings/ed-preview/animation'
  import type { Transport } from './animation.svelte'

  let { player, actions, onroot }: { player: Transport; actions?: Snippet; onroot?: (value: boolean) => void } =
    $props()
  const selected = $derived(player.selected)
  const supported = $derived(player.status?.supported)
  const current = $derived(player.current)
  let catalog = $state.raw<Catalog | null>()
  let failure = $state.raw<ApiError>()
  let retry = $state(0)
  let search = $state('')
  let exact = $state(false)
  let hold = $state(false)
  const unreadable = $derived(catalog?.animations.some((item) => item.unreadable))

  $effect(() => {
    void retry
    void player.catalogRevision
    const id = selected
    catalog = undefined
    failure = undefined
    if (id === undefined || !supported) return
    let disposed = false
    void player.catalog(id).then(
      (result) => {
        if (!disposed) catalog = result
      },
      (error) => {
        if (!disposed) failure = ApiError.from(error)
      },
    )
    return () => {
      disposed = true
    }
  })

  const animations = $derived.by(() => {
    const lower = search.trim().toLowerCase()
    return (catalog?.animations ?? [])
      .map((item, index) => ({ ...item, index }))
      .filter(({ name, id }) => {
        const test = (value: string) => (exact ? value === lower : value.includes(lower))
        return !lower || test(name.toLowerCase()) || test(String(id))
      })
  })

  async function play(index: number) {
    const id = selected
    if (id === undefined || player.busy || player.stopping) return
    await player.play(id, index, hold)
  }
</script>

<div class="animations">
  {#if player.error}
    <ErrorPanel compact error={player.error} onretry={player.statusError ? () => void player.refresh() : undefined} />
  {/if}
  {#if player.status && !player.status.supported}
    <EmptyState title={t('PREVIEW_Animation_Unsupported')} />
  {:else}
    {@render actions?.()}
    {#if player.active || player.busy || player.batch || unreadable}
      <div class="line">
        {#if player.active}<span>{t('PREVIEW_Animation_Active', player.active)}</span>
        {:else if player.busy || player.batch}<span>{t('PREVIEW_Animation_Loading')}</span>{/if}
        <Button disabled={player.stopping} onclick={() => player.stopAll()}>{t('PREVIEW_Animation_StopAll')}</Button>
      </div>
    {/if}
    {#if current}
      {const playing = $derived(current)}
      <Part title={playing.animation}>
        <p>
          {t('PREVIEW_Animation_Time', playing.time.toFixed(2), playing.duration.toFixed(2), Math.floor(playing.frame))}
        </p>
        <RangeField
          value={playing.time}
          range={{ min: 0, max: playing.duration, step: 0.001 }}
          bare
          live
          label={t('PREVIEW_Animation_Position')}
          disabled={playing.duration <= 0}
          onchange={(value) => player.control(playing.target, { kind: 'seek', value })}
        />
        <div class="line">
          <Button onclick={() => player.control(playing.target, { kind: 'pause', value: playing.playing })}>
            {t(playing.playing ? 'PREVIEW_Animation_Pause' : 'PREVIEW_Animation_Play')}
          </Button>
          <Button disabled={player.stopping} onclick={() => player.control(playing.target, { kind: 'stop' })}>
            {t('PREVIEW_Animation_Stop')}
          </Button>
          <Checkbox
            checked={playing.looping}
            onchange={(value) => player.control(playing.target, { kind: 'loop', value })}
          >
            {t('PREVIEW_Animation_Loop')}
          </Checkbox>
          <Checkbox
            checked={playing.rootMotion}
            onchange={(value) =>
              onroot ? onroot(value) : player.control(playing.target, { kind: 'rootMotion', value })}
          >
            {t('PREVIEW_Animation_Root')}
          </Checkbox>
        </div>
        <Row label={t('PREVIEW_Animation_Speed')}>
          <RangeField
            value={playing.speed}
            range={{ min: 0.05, max: 2, step: 0.05 }}
            label={t('PREVIEW_Animation_Speed')}
            bare
            live
            onchange={(value) => player.control(playing.target, { kind: 'speed', value })}
          />
        </Row>
      </Part>
    {/if}
    {#if selected === undefined}
      <EmptyState title={t('PREVIEW_Animation_Select')} />
    {:else if failure}
      <ErrorPanel error={failure} onretry={() => retry++} />
    {:else if catalog === undefined}
      <EmptyState title={t('PREVIEW_Animation_Loading')} />
    {:else if !catalog?.animations.length}
      <EmptyState title={t('PREVIEW_Animation_Empty', player.status?.model ?? '')} />
    {:else}
      <Part title={t('PREVIEW_Animation_Catalog', player.status?.model ?? '', animations.length)}>
        {#if catalog.source.toLowerCase() !== player.status?.model?.toLowerCase()}
          <p>{t('PREVIEW_Animation_Shared', catalog.source)}</p>
        {/if}
        <Checkbox checked={hold} onchange={(value) => (hold = value)}>{t('PREVIEW_Animation_Hold')}</Checkbox>
        <SearchField
          value={search}
          {exact}
          onfilter={(text, whole) => {
            search = text
            exact = whole
          }}
        />
      </Part>
      <div class="choices">
        <Rows count={animations.length} key={(row) => animations[row]?.index ?? row}>
          {#snippet row(i)}
            {const item = $derived(animations[i]!)}
            <button
              class="clip"
              aria-pressed={current?.index === item.index}
              disabled={player.busy || player.stopping}
              onclick={() => play(item.index)}
            >
              {item.name}
              {#if item.unreadable}<span>{t('PREVIEW_Animation_Unreadable')}</span>{/if}
            </button>
          {/snippet}
        </Rows>
      </div>
    {/if}
  {/if}
</div>

<style>
  .animations {
    box-sizing: border-box;
    display: flex;
    padding: 0.5rem;
    gap: 0.6rem;
    flex-direction: column;
    height: 100%;
    overflow: auto;
    font-variant-numeric: tabular-nums;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  p {
    margin: 0;
  }
  .choices {
    flex: 1;
    min-height: 8rem;
    display: flex;
    border: 1px solid var(--kit-line);
  }
  .choices :global(.rows) {
    flex: 1;
  }
  .clip {
    width: 100%;
    text-align: left;
    font: inherit;
    background: transparent;
    padding: 0 0.4rem;
    color: inherit;
    border: none;
    cursor: pointer;
  }
  .clip:hover {
    background: var(--ImGui_Selection_Hover);
  }
  .clip[aria-pressed='true'] {
    background: var(--ImGui_Selection);
  }
  .clip span {
    color: var(--kit-error);
  }
</style>
