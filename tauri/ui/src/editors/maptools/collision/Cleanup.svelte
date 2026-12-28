<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, confirm, ErrorPanel, Section, t } from '$lib/kit'
  import { isOf, useMaps } from '../../map/ui/shared.svelte'
  import { c, tip, type Panel } from './state.svelte'
  const { page, send }: Omit<Panel, 'update'> = $props()
  const { api, view } = useMaps()
  const map = $derived(page.maps.find((m) => m.selected))
  let scanned = $state<number>()
  let keep = $state.raw<Set<string>>(new Set())
  $effect(() => {
    const id = map?.id
    if (scanned !== id) {
      scanned = undefined
      keep = new Set()
    }
  })
  const inventory = resource(
    async () => {
      const version = page.version
      const target = scanned ?? null
      const result = await api.call('map/collision/scan', { view: view.view, map: target })
      return { version, target, ...result }
    },
    { outdated: (e) => isOf(e, api.id, view.view) || (e.kind === 'doc-changed' && e.project === api.id) },
  )
  const data = $derived(inventory.value?.version === page.version ? inventory.value : undefined)
  const high = $derived(data?.high)
  const unused = $derived(data?.target === map?.id ? data?.unused : undefined)
  const ticked = $derived(unused?.filter((name) => !keep.has(name)) ?? [])
  function scan() {
    if (scanned === map?.id) inventory.refresh()
    else scanned = map?.id
  }
  function check(name: string, on: boolean) {
    const next = new Set(keep)
    if (on) next.delete(name)
    else next.add(name)
    keep = next
  }
  async function remove(id: number, names: string[], selected: number | null) {
    const title = c(selected === null ? 'Cleanup_Confirm_Title' : 'Cleanup_High_Confirm_Title')
    const name = page.maps.find((m) => m.id === id)?.name
    if (!name || !names.length) return
    const version = page.version
    const text = [c('Cleanup_Confirm_Files', name), '', ...names].join('\n')
    const accept = c(selected === null ? 'Cleanup_Confirm_Remove' : 'Cleanup_High_Confirm_Delete')
    if (
      (await confirm({ title, text, accept, cancel: c('Cleanup_Confirm_Cancel'), danger: true })) &&
      page.version === version
    ) {
      if (await send({ kind: 'Cleanup', cleanup: { map: id, names, selected } })) inventory.refresh()
    }
  }
</script>

{#if inventory.error}<ErrorPanel error={inventory.error} onretry={inventory.refresh} />{/if}
<Section title={c('Cleanup_High_Header')} tip={tip('Cleanup_High_Header')}>
  {#if page.loose}
    <p>{c('Cleanup_High_Loose')}</p>
  {:else if !data}
    <p role="status">{t('KIT_Loading')}</p>
  {:else if !high}
    <p>{c('Cleanup_High_No_Part')}</p>
  {:else}
    <p>{c('Cleanup_High_Part', high.part, high.model)}</p>
    {#if high.file}
      <p>{c('Cleanup_High_File', high.file)}</p>
      {#if high.shared.length}
        <p class="warning">{c('Cleanup_High_Shared', high.shared.length + 1)}</p>
        <div class="items">
          {#each high.shared as name}<p>{name}</p>{/each}
        </div>
      {/if}
      {#if high.pending}<p class="warning">{c('Cleanup_High_Pending')}</p>{/if}
      <Button
        disabled={high.pending || inventory.loading || !!inventory.error}
        tip={tip('Cleanup_High_Delete')}
        onclick={() => remove(high!.map, [high!.file!], high!.object)}
      >
        {c('Cleanup_High_Delete')}
      </Button>
    {:else}<p>{c('Cleanup_High_None')}</p>{/if}
  {/if}
</Section>
{#if page.hkp}<p>{c('Hkp_Edit_Only')}</p>
{:else if !map}<p>{c('Cleanup_No_Map')}</p>
{:else}
  <Section title={c('Cleanup_Map_Header')} tip={tip('Cleanup_Map_Header')}>
    <p>{map.name}</p>
    <div class="actions">
      <Button onclick={scan} disabled={inventory.loading} tip={tip('Cleanup_Find')}>{c('Cleanup_Find')}</Button>
      <Button
        onclick={() => remove(map!.id, ticked, null)}
        disabled={inventory.loading || !ticked.length || !!inventory.error}
        tip={tip('Cleanup_Remove')}
      >
        {c('Cleanup_Remove')}
      </Button>
    </div>
  </Section>
  <Section title={c('Cleanup_List_Header')} tip={tip('Cleanup_List_Header')}>
    {#if scanned === undefined}<p>{c('Cleanup_Not_Scanned')}</p>
    {:else if !unused}<p role="status">{t('KIT_Loading')}</p>
    {:else if !unused.length}<p>{c('Cleanup_None', map.name)}</p>
    {:else}
      <p>{c('Cleanup_Count', unused.length, ticked.length)}</p>
      <div class="actions">
        <Button onclick={() => (keep = new Set())}>{c('Cleanup_Tick_All')}</Button>
        <Button onclick={() => (keep = new Set(unused))}>{c('Cleanup_Tick_None')}</Button>
      </div>
      <div class="items">
        {#each unused as name (name)}
          <Checkbox checked={!keep.has(name)} onchange={(on) => check(name, on)}>{name}</Checkbox>
        {/each}
      </div>
    {/if}
  </Section>
{/if}
