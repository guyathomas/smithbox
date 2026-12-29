<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Checkbox, Combo, ErrorPanel, Section, t } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import { useTransport } from './transport.svelte'

  const words = (name: string, ...values: unknown[]) => t('TAE_SimulationTool_' + name, ...values)
  const transport = useTransport()
  const picture = $derived(transport.active?.picture)
  const media = $derived(transport.active?.status?.media)
  const settings = settingsOf([
    'TimeActEditor_Floor_Material',
    'TimeActEditor_Cast_Magic_ID',
    'TimeActEditor_Cast_Magic_Charged',
  ])
  const api = useProject()
  const materials = resource(() => api.call('tae/viewport/materials', null))
  const spells = resource(() => api.call('tae/viewport/spells', null))
  const choice = ([id, name]: [number, string]) => ({ value: String(id), label: name ? `${id}: ${name}` : String(id) })
  const warnings = [
    [1, 'ProjectileLimit'],
    [2, 'TimeLimit'],
    [4, 'MissingRow'],
    [8, 'SelfReference'],
    [32, 'AbsorbedCondition'],
  ] as const
  const warning = $derived(
    warnings
      .filter(([mask]) => (media?.warnings ?? 0) & mask)
      .map(([, name]) => name)
      .join(', '),
  )
</script>

{#if materials.error}
  <ErrorPanel error={materials.error} compact onretry={materials.refresh} />
{:else if materials.value?.length}
  <Section title={words('Floor_Header')} tip={words('Floor_Header_TT')}>
    <Combo
      label={words('Floor_Header')}
      value={String(settings.values.TimeActEditor_Floor_Material ?? 1)}
      options={materials.value.map(choice)}
      tip={words('Floor_TT')}
      onselect={(id) => settings.set({ TimeActEditor_Floor_Material: Number(id) })}
    />
  </Section>
{/if}
{#if spells.error}
  <ErrorPanel error={spells.error} compact onretry={spells.refresh} />
{:else if picture?.spellParam && spells.value}
  <Section title={words('Magic_Header')} tip={words('Magic_Header_TT')}>
    <Combo
      label={words('Magic_Header')}
      value={String(settings.values.TimeActEditor_Cast_Magic_ID ?? -1)}
      options={[{ value: '-1', label: words('Magic_None') }, ...spells.value.map(choice)]}
      placeholder={words('Magic_Filter')}
      tip={words('Magic_Row_TT', picture.spellParam)}
      onselect={(id) => settings.set({ TimeActEditor_Cast_Magic_ID: Number(id) })}
    />
    <Checkbox
      checked={settings.values.TimeActEditor_Cast_Magic_Charged ?? false}
      tip={words('Magic_Charged_TT')}
      onchange={(on) => settings.set({ TimeActEditor_Cast_Magic_Charged: on })}
    >
      {words('Magic_Charged')}
    </Checkbox>
    <p>{picture.magicStatus}</p>
    {#if media?.tracks}<p>{words('Magic_Flight', media.tracks, media.duration.toFixed(2))}</p>{/if}
    {#if media?.magicCues}<p>{words('Magic_Effects', media.magicRunning, media.magicCues, media.magicMissing)}</p>{/if}
    {#if warning}<p>{words('Magic_Warnings', warning)}</p>{/if}
  </Section>
{/if}

<style>
  p {
    margin: 0.15rem 0;
    color: var(--kit-muted);
  }
</style>
