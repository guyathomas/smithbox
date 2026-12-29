<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Button, ErrorPanel, Section, TextField } from '$lib/kit'
  import type { Operation } from '../../../bindings/ed-maptools/display'
  import { l, numbers, type Send } from './actions'

  let { send, busy }: { send: Send; busy: boolean } = $props()
  const api = useProject()
  const answer = resource(() => api.call('map/display/presets'), {
    outdated: (event) =>
      event.kind === 'view-changed' && event.project === api.id && event.editor === 'map' && event.change === 'Filter',
  })
  const list = $derived(answer.value)
  let name = $state('')
  const replacing = $derived(list?.Presets.some((p) => p.Name.toLowerCase() === name.trim().toLowerCase()))
  async function action(op: Operation) {
    if (!list || busy) return
    await send({ kind: 'Preset', previous: list, op })
    answer.refresh()
  }
</script>

<Section title={l('Presets_Header')} tip={l('Presets_Header_TT')}>
  {#if answer.error}
    <ErrorPanel error={answer.error} onretry={answer.refresh} compact />
  {:else if list}
    <div class="row">
      <TextField
        label={l('Presets_Name_Hint')}
        placeholder={l('Presets_Name_Hint')}
        value={name}
        oncommit={(text) => (name = text)}
      />
      <Button disabled={busy} tip={l('Presets_Save_TT')} onclick={() => action({ kind: 'Store', name: name.trim() })}>
        {l(replacing ? 'Presets_Replace' : 'Presets_Save')}
      </Button>
    </div>
    {#if list.LastUsed}
      <Button disabled={busy} tip={l('Presets_Apply_Last_TT')} onclick={() => action({ kind: 'Last' })}>
        {l('Presets_Apply_Last')}
      </Button>
    {/if}
    {#each list.Presets as preset, index (index)}
      <div class="row">
        <Button disabled={busy} tip={numbers(preset.Groups)} onclick={() => action({ kind: 'Use', name: preset.Name })}>
          {list.LastUsed === preset.Name ? l('Presets_Last_Used', preset.Name) : preset.Name}
        </Button>
        <Button
          disabled={busy}
          tip={l('Presets_Overwrite_TT')}
          onclick={() => action({ kind: 'Store', name: preset.Name })}
        >
          {l('Presets_Overwrite')}
        </Button>
        <Button
          disabled={busy}
          tip={l('Presets_Delete_TT')}
          onclick={() => action({ kind: 'Remove', name: preset.Name })}
        >
          {l('Presets_Delete')}
        </Button>
      </div>
    {:else}
      <p>{l('Presets_None')}</p>
    {/each}
  {/if}
</Section>

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
    align-items: center;
    margin-bottom: 0.25rem;
  }
  p {
    color: var(--kit-muted);
  }
</style>
