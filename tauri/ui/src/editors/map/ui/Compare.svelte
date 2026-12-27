<!-- What the selected object has other than in the game's map (`PropInfo_VanillaCompare`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, Table, t, tooltip } from '$lib/kit'
  import { isOf, run, useMaps } from './shared.svelte'

  /** `doc` is that of the map. */
  const { object, map, doc }: { object: number; map: string; doc: number } = $props()
  const { api, view, shared } = useMaps()
  const answer = resource(() => api.call('map/vanilla/compare', { object }), {
    outdated: (event) => isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id),
  })
  const found = $derived(answer.value)
  const fields = $derived(found?.fields ?? [])
  $effect(() => {
    if (found?.status === 'None') void shared.readVanilla(api, doc)
  })
  const revert = (paths: string[] | null) => run(api.call('map/vanilla/revert', { objects: [object], paths }))
  const columns = $derived(
    (['field', 'vanilla', 'current', 'revert'] as const).map((id) => ({
      id,
      label: id === 'revert' ? '' : t(`MAP_Vanilla_Compare_Column_${id[0]!.toUpperCase()}${id.slice(1)}`),
      share: id === 'revert' ? 0.8 : 1,
    })),
  )
</script>

{#if answer.error}
  <ErrorPanel error={answer.error} onretry={answer.refresh} compact />
{:else if found?.status === 'NoVanilla'}
  <p>{t('MAP_Vanilla_Compare_No_Vanilla', map)}</p>
{:else if found?.status === 'Added'}
  <p>{t('MAP_Vanilla_Compare_Added')}</p>
{:else if found?.status === 'Unchanged'}
  <p>{t('MAP_Vanilla_Compare_Unchanged')}</p>
{:else if found?.status === 'Modified'}
  <p>{t('MAP_Vanilla_Compare_Modified', fields.length)}</p>
  <div>
    <Button tip={t('MAP_Vanilla_Compare_Revert_Object_TT')} onclick={() => revert(null)}>
      {t('MAP_Vanilla_Compare_Revert_Object')}
    </Button>
  </div>
  <div class="fields">
    <Table {columns} label={t('MAP_Vanilla_Compare_Header')} count={fields.length} key={(at) => fields[at]?.path ?? at}>
      {#snippet cell(at, { id })}
        {const field = $derived(fields[at])}
        {#if field && id === 'revert'}
          {#if field.canRevert}
            <Button tip={t('MAP_Vanilla_Compare_Revert_TT', field.path)} onclick={() => revert([field.path])}>
              {t('MAP_Vanilla_Compare_Revert')}
            </Button>
          {/if}
        {:else if field}
          {const text = $derived(id === 'field' ? field.path : id === 'vanilla' ? field.vanilla : field.current)}
          <span class="kit-cut value" {@attach tooltip(text)}>{text}</span>
        {/if}
      {/snippet}
    </Table>
  </div>
{/if}

<style>
  .fields {
    max-height: 14rem;
    overflow: auto;
  }

  .value {
    display: block;
    user-select: text;
  }
</style>
