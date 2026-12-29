<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Combo, ErrorPanel, tooltip } from '$lib/kit'
  import type { CollisionInfo, Stamp } from '../../../../bindings/ed-map/properties'
  import { run, useMaps } from '../shared.svelte'
  import { l, useConnection } from './connection'

  let { stamp, info }: { stamp: Stamp; info: CollisionInfo } = $props()
  const { api } = useMaps()
  const { apply, select } = useConnection()
  const mismatched = $derived(info.connections.filter((row) => row.mismatch).length)
  let target = $state('')
  const suggestions = $derived(
    info.suggestions.map((dest) => ({
      value: dest.name,
      label: [dest.name, dest.alias].filter(Boolean).join('  '),
    })),
  )
  const check = resource(async () => {
    const name = target.trim(),
      source = stamp
    if (!name) return null
    return { name, source, ...(await api.call('map/properties/connection-target', { stamp: source, name })) }
  })
  const current = $derived(check.value?.name === target.trim() && check.value.source === stamp ? check.value : null)
  const destination = $derived(current?.destination)
  const reason = $derived(target.trim() ? current?.problem : l('Create_Need_Target'))
</script>

{#each info.connections as row (row.object)}
  <Button plain tip={l('Select_Connect_TT')} onclick={() => run(select(row.object))}>
    {row.name} → {row.target || '—'}{row.mismatch ? ' ⚠' : ''}
  </Button>
{/each}
{#if mismatched}
  <span class="warning">{l('Mismatch_Count', mismatched)}</span>
  <Button tip={l('Match_All_TT')} onclick={() => run(apply(stamp, { kind: 'MatchAll' }))}>{l('Match_All')}</Button>
{/if}
<span {@attach tooltip(l('Create_Target_TT'))}>{l('Create_Target')}</span>
<input
  class="kit-input"
  bind:value={target}
  aria-label={l('Create_Target')}
  placeholder="m60_41_38_00"
  spellcheck="false"
  autocomplete="off"
/>
{#if suggestions.length}
  <Combo
    value={target}
    options={suggestions}
    onselect={(value) => (target = value)}
    text={l('Create_Suggestions')}
    label={l('Create_Suggestions')}
    tip={l('Create_Suggestions_TT')}
  />
{/if}
{#if check.error && target.trim()}
  <ErrorPanel error={check.error} onretry={check.refresh} />
{:else if reason && target.trim()}
  <span class="warning">{reason}</span>
{:else if destination && !destination.exists}
  <span class="warning">{l('Target_Missing', destination.name)}</span>
{/if}
<Button
  disabled={reason || !destination || check.loading || !!check.error}
  tip={destination ? l('Create_TT', destination.name) : undefined}
  onclick={() => destination && run(apply(stamp, { kind: 'Create', name: destination.name }))}
>
  {l('Create')}
</Button>

<style>
  input {
    min-width: 0;
  }
  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
