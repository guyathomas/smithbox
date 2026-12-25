<!-- What the shader of the selected material does with its texture slots, and what the material lacks for it
     (`MaterialShaderPanel.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, Section, t, tooltip } from '$lib/kit'
  import type { MaterialShader } from '../../../bindings/ed-material/analysis'
  import { useInfo } from '../ui/info.svelte'
  import { run, useMaterials } from '../ui/shared.svelte'

  const materials = useMaterials()
  const { api, view } = materials
  const file = $derived(materials.panel?.file ?? null)
  const answer = resource<MaterialShader | undefined>(
    async () => (file === null ? undefined : await api.call('material/shader', { file })),
    {
      outdated: materials.isOutdated,
    },
  )
  const info = useInfo(materials)
  const shader = $derived(answer.value)
  const missing = $derived([...(info.value?.missingParams ?? []), ...(info.value?.missingTextures ?? [])])

  const add = () => {
    if (file !== null) run(api.call('material/entries/add-missing', { view: view.view, file }))
  }
</script>

{#if answer.error && !shader}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else}
  <div class="page">
    {#if file === null}
      <p class="muted">{t('MAT_Tool_No_Material')}</p>
    {:else if shader && !shader.name}
      <p class="muted">{t('MAT_ShaderTool_No_Shader')}</p>
    {:else if shader}
      <Section title={t('MAT_Shader_Header', shader.name)} tip={t('MAT_ShaderTool_Shader_Header_TT')}>
        <p>
          {#if !shader.isKnown}{t('MAT_Shader_Unknown')}
          {:else if shader.deformer}{t('MAT_Shader_Known_Deformer', shader.deformer)}
          {:else}{t('MAT_Shader_Known')}{/if}
        </p>
      </Section>
      <Section title={t('MAT_ShaderTool_Slots_Header')} tip={t('MAT_ShaderTool_Slots_Header_TT')}>
        {#if shader.slots.length}
          <table>
            <thead>
              <tr>
                {#each ['Slot', 'Sampler', 'Group', 'UvSet', 'Uses'] as column (column)}
                  <th>{t(`MAT_Shader_${column}`)}</th>
                {/each}
              </tr>
            </thead>
            <tbody>
              {#each shader.slots as slot, at (at)}
                <tr>
                  <td>{slot.slot}</td>
                  <td>
                    {#if slot.sampler === null}
                      <span class="muted" {@attach tooltip({ text: t('MAT_Shader_No_Sampler_TT'), wide: true })}>
                        {t('MAT_Shader_No_Sampler')}
                      </span>
                    {:else}
                      {slot.sampler}
                    {/if}
                  </td>
                  <td>
                    {#if slot.group}
                      <span
                        {@attach tooltip(slot.tilingParam ? t('MAT_Shader_Group_TT', slot.tilingParam) : undefined)}
                      >
                        {slot.group}{slot.tiling === null ? '' : ` (${slot.tiling})`}
                      </span>
                    {/if}
                  </td>
                  <td>{slot.uvSet ?? ''}</td>
                  <td>{slot.uses.join('\n')}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {:else}
          <p class="muted">{t('MAT_ShaderTool_No_Slots')}</p>
        {/if}
      </Section>
      {#if info.value}
        <Section title={t('MAT_ShaderTool_Missing_Header')} tip={t('MAT_ShaderTool_Missing_Header_TT')}>
          {#if missing.length}
            <p>
              {t('MAT_Shader_Missing', info.value.missingParams.length, info.value.missingTextures.length)}
            </p>
            <ul>
              {#each missing as name, at (at)}<li>{name}</li>{/each}
            </ul>
            <Button tip={t('MAT_Shader_Add_Missing_TT')} onclick={add}>{t('MAT_Shader_Add_Missing')}</Button>
          {:else}
            <p class="muted">{t('MAT_ShaderTool_None_Missing')}</p>
          {/if}
        </Section>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.5rem;
    overflow-y: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  th,
  td {
    padding: 0.2rem 0.4rem;
    border: 1px solid var(--kit-line);
    text-align: start;
    vertical-align: top;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }

  ul {
    margin: 0 0 0.4rem;
    padding-inline-start: 1.2rem;
    overflow-wrap: anywhere;
  }

  p {
    margin: 0 0 0.3rem;
  }

  .muted {
    color: var(--kit-muted);
  }
</style>
