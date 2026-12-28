<!-- What the files of the maps say, as tables. -->
<script lang="ts">
  import { t } from '$lib/kit'
  import type { ViewLight } from '../../../../bindings/ed-map/rendering'
  import { text } from './about'

  const { light, what }: { light: ViewLight; what: 'lights' | 'effects' } = $props()

  const label = (key: string, ...args: unknown[]) => t(`VIEWPORT_Menubar_Map_Lighting_${key}`, ...args)
  const columns = $derived(
    what === 'lights'
      ? [
          label('Column_Value'),
          label('Column_Scene', 0),
          label('Column_Models', light.modelSet),
          label('Column_Source'),
        ]
      : [text('Post_Effects_Column_Effect'), label('Column_Value'), label('Column_Source')],
  )
</script>

{#each light.values as values (values.map)}
  {const name = $derived(label('Map', values.map, values.file))}
  {const rows = $derived(
    what === 'lights'
      ? values.lights.map(({ name, scene, models, source }) => [name, scene, models, source])
      : values.effects.map(({ name, value, source }) => [name, value, source]),
  )}
  <p>{name}</p>
  <div class="box">
    <table aria-label={name}>
      <thead>
        <tr>
          {#each columns as column (column)}<th scope="col">{column}</th>{/each}
        </tr>
      </thead>
      <tbody>
        {#each rows as cells, index (index)}
          <tr>
            {#each cells as cell, index (index)}<td>{cell ?? label('Default')}</td>{/each}
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  {#if what === 'lights'}
    {#each values.notes as note, index (index)}<p>{note}</p>{/each}
  {/if}
{:else}
  <p>{t('VIEWPORT_Menubar_GI_No_Maps')}</p>
{/each}

<style>
  .box {
    overflow-x: auto;
  }

  table {
    border-collapse: collapse;
    white-space: nowrap;
  }

  th,
  td {
    border: 1px solid var(--kit-line);
    padding: 0.1rem 0.4rem;
    text-align: start;
  }
</style>
