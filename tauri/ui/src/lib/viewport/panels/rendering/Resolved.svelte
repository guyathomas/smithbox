<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { Combo, ErrorPanel, t } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import type { EffectSetting, Page, ViewportId } from '../../../../bindings/ed-map/scene'
  import { menu, render } from './controls'
  import { channelLabel } from './sources'
  import Visibility from './Visibility.svelte'

  let {
    page,
    viewport,
    settings,
    post = false,
  }: { page: Page; viewport: ViewportId; settings: LiveSettings; post?: boolean } = $props()
  const title = (key: string) => menu('Map_Lighting_Column_' + key)
  const project = useProject()
  const open = $derived(settings.value?.Viewport_Rendering_Show_Resolved_Values)
  let selection = $state('')
  const chosen = $derived(
    page.details.filesByMap.some(([name]) => name === selection)
      ? selection
      : (page.details.map ?? page.details.filesByMap[0]?.[0] ?? ''),
  )
  const inspect = $derived(
    open && page.editor === 'map' && page.details.filesByMap.length > 0 && (chosen !== page.details.map || !page.file)
      ? chosen
      : '',
  )
  const other = resource(
    async () => {
      if (!inspect) return null
      const map = inspect
      return { map, result: await project.startTask('map/viewport/inspect-lighting', { viewport, map }).done }
    },
    {
      outdated: (event) =>
        !!inspect &&
        (event.kind === 'settings-changed' ||
          (event.kind === 'files-changed' && event.project === project.id) ||
          (event.kind === 'viewport-changed' && event.viewport === viewport && event.change === 'Loads')),
    },
  )
  const active = $derived(inspect ? (other.value?.map === inspect ? other.value.result : null) : page)
  const model = $derived(active?.channels.some(([, , value]) => value !== ''))

  function describe(effect: EffectSetting) {
    if (!effect.values.length) return t(menu('Map_Lighting_Off'))
    const values = effect.values.slice()
    if (effect.reference) values[0] = t(render('Post_Light_Shaft_From_Light'), ...effect.reference)
    if (effect.key === 'Color_Grading') {
      for (const [index, value] of effect.values.slice(0, 2).entries()) {
        if (effect.missing.includes(Number(value))) values[index] = t(render('Post_Color_Grading_Missing'), value)
      }
    }
    if (effect.key === 'Fog_Sky' || effect.key === 'Ssao_Weights') return values[0]
    const key = effect.key === 'Color_Grading' && values.length > 1 ? 'Color_Grading_Blend' : effect.key + '_Value'
    return t(render('Post_' + key), ...values)
  }
</script>

{#if page.channels.length || page.details.filesByMap.length}
  <Visibility {settings} section="Resolved_Values">
    {#if page.editor === 'map' && page.details.filesByMap.length > 1}
      <Combo
        label={t(render('Environment_Map'))}
        value={chosen}
        options={page.details.filesByMap.map(([value, file]) => ({
          value,
          label: t(menu('Map_Lighting_Map'), value, file),
        }))}
        onselect={(value) => (selection = value)}
      />
    {/if}
    {#if other.error && inspect}<ErrorPanel error={other.error} />{/if}
    {#if active}
      {#if active.chain.length}<div class="muted">{active.chain.join(' › ')}</div>{/if}
      {#if post}
        <div class="table">
          <table>
            <thead>
              <tr>
                <th>{t(render('Tab_Post_Effects'))}</th>
                <th>{t(title('Value'))}</th>
                <th>{t(title('Source'))}</th>
              </tr>
            </thead>
            <tbody>
              {#each active.effects as effect (effect.key)}
                <tr>
                  <td>{t(render('Post_Row_' + effect.key))}</td>
                  <td>{describe(effect)}</td>
                  <td>{effect.source || t(menu('Map_Lighting_Default'))}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {:else}
        {#each [active.channels, active.sources] as rows, index (index)}
          {#if rows.length}
            <div class="table">
              <table>
                <thead>
                  <tr>
                    <th>{t(title(index === 0 ? 'Value' : 'Source'))}</th>
                    <th>{t(title('Scene'), 0)}</th>
                    {#if model}<th>{t(title('Models'), 100)}</th>{/if}
                  </tr>
                </thead>
                <tbody>
                  {#each rows as [key, scene, models] (key)}
                    <tr>
                      <td>{index === 0 ? channelLabel(key) : key}</td>
                      <td>{scene || t(menu('Map_Lighting_Default'))}</td>
                      {#if model}<td>{models || t(menu('Map_Lighting_Default'))}</td>{/if}
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}
        {/each}
      {/if}
    {/if}
  </Visibility>
{/if}

<style>
  .muted {
    color: var(--kit-muted);
  }
  .table {
    overflow: auto;
    max-height: 22rem;
    margin-top: 0.4rem;
  }
  table {
    width: 100%;
    font-variant-numeric: tabular-nums;
    border-spacing: 0;
  }
  td,
  th {
    padding: 0.15rem 0.3rem;
    text-align: left;
    white-space: nowrap;
    border-bottom: 1px solid var(--kit-line);
  }
  th {
    font-weight: 600;
  }
</style>
