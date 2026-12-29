<script lang="ts">
  import { Button, Checkbox, Dialog, EmptyState, ErrorPanel, NumberField, Section, Select, TextField } from '$lib/kit'
  import { openTool, settingsOf } from '$lib/shell'
  import type { SelectionBy, GridKind } from '../../../bindings/ed-maptools/selection'
  import type { ViewportGridSettings } from '../../../bindings/sb-settings/settings'
  import { useMaps, run } from '../../map/ui/shared.svelte'
  import { c, lists, kinds, grids, look } from './actions.svelte'

  import { choicesOf } from '../../map/selection/state.svelte'
  const { api, view } = useMaps()
  const choices = $derived(choicesOf(api.id, view.view))
  const result = lists(api, () => view.view)
  const data = $derived(result.value)
  const settings = settingsOf([
    'MapEditor_Grids',
    'Viewport_Enable_Selection_Tint',
    'Viewport_Enable_Selection_Outline',
    'Viewport_Enable_Box_Selection',
    'Viewport_Enable_Box_Selection_MapPiece',
    'Viewport_Enable_Box_Selection_Asset',
    'Viewport_Enable_Box_Selection_Enemy',
    'Viewport_Enable_Box_Selection_Player',
    'Viewport_Enable_Box_Selection_Collision',
    'Viewport_Enable_Box_Selection_Light',
    'Viewport_Enable_Box_Selection_Region',
  ])
  const grid = $derived(choices.grid)
  const placement = $derived(settings.values.MapEditor_Grids?.[grid])
  const axes = ['X', 'Y', 'Z'] as const
  const roles = ['MapPiece', 'Asset', 'Enemy', 'Player', 'Collision', 'Light', 'Region'] as const
  let any = $state(false)
  let commands = $state([''])
  let box = $state(false)
  let placementOpen = $state(true)
  let confirm = $state(false)
  let names = $state({ map: 0, view: 0, japanese: false })
  function expand(by: SelectionBy) {
    if (data)
      run(api.call('map/selection/expand', { view: view.view, map: data.map, by, commands: [...commands], any }))
  }
  function adjust(patch: Partial<ViewportGridSettings>) {
    const all = settings.values.MapEditor_Grids
    if (all) settings.set({ MapEditor_Grids: { ...all, [grid]: { ...all[grid], ...patch } } })
  }
  function request(japanese: boolean) {
    if (data) {
      names = { map: data.map, view: view.view, japanese }
      confirm = true
    }
  }
</script>

{#if result.error}
  <ErrorPanel error={result.error} onretry={result.refresh} />
{:else if data}
  <div class="tool">
    <Section title={c('Selected', data.selected.length)}>
      <div class="actions">
        {#each kinds as by (by)}
          {#if by !== 'Ceremony' || data.game === 5}<Button disabled={!data.selected.length} onclick={() => expand(by)}>
              {c(by)}
            </Button>{/if}
        {/each}
        <Button
          disabled={!data.selected.length}
          onclick={() => run(look(api, view.view, data.map, data.selected, 'Frame'))}
        >
          {c('Frame')}
        </Button>
        <Button onclick={() => openTool('map/viewport-groups')}>{c('Groups')}</Button>
      </div>
      <div class="actions">
        <Checkbox
          checked={!!settings.values.Viewport_Enable_Selection_Tint}
          onchange={(v) => settings.set({ Viewport_Enable_Selection_Tint: v })}
        >
          {c('Tint')}
        </Checkbox>
        <Checkbox
          checked={!!settings.values.Viewport_Enable_Selection_Outline}
          onchange={(v) => settings.set({ Viewport_Enable_Selection_Outline: v })}
        >
          {c('Outline')}
        </Checkbox>
      </div>
    </Section>
    <Section title={c('Commands')}>
      <p>{c('Example')}</p>
      <Select
        label={c('Commands')}
        value={any ? 'any' : 'all'}
        options={[
          { value: 'all', label: c('All') },
          { value: 'any', label: c('Any') },
        ]}
        onselect={(v) => (any = v === 'any')}
      />
      {#each commands as value, i (i)}
        <div class="line">
          <TextField label={c('Condition', i + 1)} {value} target={i} oncommit={(v, index) => (commands[index] = v)} />
          <Button plain disabled={commands.length === 1} onclick={() => commands.splice(i, 1)}>−</Button>
        </div>
      {/each}
      <div class="actions">
        <Button onclick={() => commands.push('')}>{c('Add')}</Button>
        <Button plain onclick={() => (commands = [''])}>{c('Clear')}</Button>
        <Button primary onclick={() => expand('Commands')}>{c('Select')}</Button>
      </div>
    </Section>
    <Section title={c('Grid')} bind:open={placementOpen}>
      {#if placementOpen && placement}
        <Select
          label={c('Target')}
          value={grid}
          options={grids.map((value) => ({ value, label: c(value) }))}
          onselect={(v) => (choices.grid = v as GridKind)}
        />
        <label>
          {c('SectionSize')}
          <NumberField
            label={c('SectionSize')}
            value={String(placement.SectionSize)}
            oncommit={(v) => {
              const n = Number(v)
              if (!Number.isFinite(n) || n <= 0) throw new Error(c('Invalid'))
              adjust({ SectionSize: n })
            }}
          />
        </label>
        <div class="line">
          {c('Floor')}
          <Select
            label={c('Floor')}
            value={String(placement.RootAxis)}
            options={axes.map((label, i) => ({ label, value: String(i) }))}
            onselect={(v) => adjust({ RootAxis: Number(v) })}
          />
        </div>
        {#each ['Position', 'Rotation'] as name}
          <div class="axes">
            <span>{c(name)}</span>
            {#each axes as axis}
              {const key = $derived(('Snap' + name + '_' + axis) as keyof ViewportGridSettings)}
              <Checkbox checked={!!placement[key]} onchange={(v) => adjust({ [key]: v })}>{axis}</Checkbox>
            {/each}
          </div>
        {/each}
        <Button
          disabled={!data.selected.length}
          onclick={() => run(api.call('map/selection/grid', { view: view.view, grid }))}
        >
          {c('Apply')}
        </Button>
      {/if}
    </Section>
    {#if data.game !== 4 && data.game !== 10}
      <Section title={c('Box')} bind:open={box}>
        {#if box}
          <p>{c('BoxHint')}</p>
          <Checkbox
            checked={!!settings.values.Viewport_Enable_Box_Selection}
            onchange={(v) => settings.set({ Viewport_Enable_Box_Selection: v })}
          >
            {c('Enabled')}
          </Checkbox>
          <div class="actions">
            {#each roles as role}
              {const key = $derived(`Viewport_Enable_Box_Selection_${role}` as const)}
              <Checkbox checked={!!settings.values[key]} onchange={(v) => settings.set({ [key]: v })}>
                {c(role === 'Asset' && data.game < 8 ? 'Object' : role)}
              </Checkbox>
            {/each}
          </div>
        {/if}
      </Section>
    {/if}
    {#if data.game === 9}
      <Section title={c('Developer')}>
        <div class="actions">
          <Button onclick={() => request(true)}>{c('Japanese')}</Button>
          <Button onclick={() => request(false)}>{c('English')}</Button>
        </div>
      </Section>
      <Dialog
        bind:open={confirm}
        title={c('Developer')}
        onapply={() => api.startTask('map/selection/developer-names', $state.snapshot(names)).done}
      >
        {c('Warn')}
      </Dialog>
    {/if}
  </div>
{:else}
  <EmptyState title={c('Title')} text={c('Selected', 0)} />
{/if}

<style>
  .tool {
    display: flex;
    flex-direction: column;
    gap: 0.55rem;
    padding: 0.35rem;
  }
  .actions,
  .line,
  label,
  .axes {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.4rem;
    margin-block: 0.3rem;
  }
  .line,
  label,
  .axes {
    justify-content: space-between;
  }
  .line {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
  }
  .axes span {
    margin-right: auto;
  }
  p {
    margin: 0.2rem 0 0.5rem;
    color: var(--kit-muted);
  }
</style>
