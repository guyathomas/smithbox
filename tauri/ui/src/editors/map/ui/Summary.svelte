<!-- The type, the map and the names of what is selected (`PropEditorSummary`). -->
<script lang="ts">
  import { Alias, Button, Icon, Section, t, TextField, tooltip } from '$lib/kit'
  import type { MapPropertiesInfo } from '../../../bindings/ed-map/props'
  import { run, useMaps, useSettings } from './shared.svelte'

  const { info }: { info: MapPropertiesInfo } = $props()
  const { api } = useMaps()
  const settings = useSettings()
  const values = $derived(settings.values)
  const naming = $derived(info.naming)
  const isOne = $derived(info.objects.length === 1)
  const follows = $derived(values.MapEditor_Properties_Enable_Referenced_Rename)
  const more = $derived(naming ? naming.references - naming.named.length : 0)
  const named = $derived(
    [...(naming?.named ?? []), ...(more > 0 ? [t('MAP_Rename_Preview_More', more)] : [])].join('\n'),
  )
</script>

<Section title={t('MAP_Properties_Summary_Header')} tip={t('MAP_Properties_Summary_Header_TT')}>
  <dl>
    <dt>{t('MAP_Properties_Object_Type')}</dt>
    <dd>
      <span {@attach tooltip(info.typeHelp ? { text: info.typeHelp, wide: true } : undefined)}>
        {info.typeName ?? t('MAP_Properties_Several_Types')}
      </span>
    </dd>
    <dt {@attach tooltip(t('MAP_Properties_Map_ID_TT'))}>{t('MAP_Properties_Map_ID')}</dt>
    <dd>{info.map} <Alias text={info.mapAlias} mode="wrap" /></dd>
    {#if naming}
      <dt>{t('MAP_Properties_Name')}</dt>
      <dd>
        <TextField
          label={t('MAP_Properties_Name')}
          value={isOne ? naming.name : ''}
          target={info.objects}
          placeholder={isOne ? undefined : t('MAP_Properties_Name_Several')}
          oncommit={async (name, objects) => {
            // Left as it is, several objects keep their names
            if (name) await api.call('map/object/rename', { objects, name })
          }}
        />
        {#if naming.hasModels}
          <Button
            tip={t('MAP_Name_From_Model_TT')}
            onclick={() => run(api.call('map/object/rename-after-model', { objects: info.objects }))}
          >
            {t('MAP_Name_From_Model')}
          </Button>
        {/if}
      </dd>
      {#if isOne && naming.community !== null}
        <dt {@attach tooltip(t('MAP_Properties_Community_Name_TT'))}>{t('MAP_Properties_Community_Name')}</dt>
        <dd>
          <TextField
            label={t('MAP_Properties_Community_Name')}
            value={naming.community}
            target={info.objects[0]!}
            oncommit={(name, object) => api.startTask('map/object/set-community-name', { object, name }).done}
          />
        </dd>
      {/if}
    {/if}
  </dl>
  {#if naming}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <p
      class={{ warning: naming.references > 0 && !follows, muted: !naming.references || follows }}
      tabindex={named ? 0 : undefined}
      {@attach tooltip(named ? { text: named, wide: true } : undefined)}
    >
      {#if !naming.references}
        {t('MAP_Rename_Preview_None')}
      {:else if follows}
        {t('MAP_Rename_Preview', naming.references, naming.referrers)}
      {:else}
        <Icon name="ExclamationTriangle" />
        {t('MAP_Rename_References_Will_Break', naming.references)}
      {/if}
    </p>
    {#if naming.references && !follows}
      <div>
        <Button
          tip={t('MAP_Rename_Enable_Referenced_TT')}
          onclick={() => settings.set({ MapEditor_Properties_Enable_Referenced_Rename: true })}
        >
          {t('MAP_Rename_Enable_Referenced')}
        </Button>
      </div>
    {/if}
  {/if}
</Section>

<style>
  dl {
    display: grid;
    grid-template-columns: minmax(5rem, max-content) minmax(0, 1fr);
    align-items: center;
    gap: 0.25rem 0.5rem;
    margin: 0;
  }

  dt {
    color: var(--kit-muted);
  }

  dd {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
    min-width: 0;
    margin: 0;
    overflow-wrap: anywhere;
  }

  /* The button goes below it before it gets too narrow for a name */
  dd > :global(div) {
    flex: 1 1 9rem;
  }

  p.muted {
    color: var(--kit-muted);
  }

  p.warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
