<!-- What the MTD or MATBIN has that a material of the model names (`ModelPropertyDecorators.MaterialPreview`). -->
<script lang="ts">
  import { resource, useProject, type Task } from '$lib/api'
  import { confirm, ErrorPanel, IconButton, Section, t } from '$lib/kit'
  import { Job, navigate } from '$lib/shell'
  import type { ExportedMaterialTexture } from '../../../bindings/ed-material/scans'
  import { run } from './shared.svelte'

  /** `model`: the file of the model, whose textures are looked for beside it. */
  const { path, model }: { path: string; model: string | null } = $props()
  const api = useProject()
  let open = $state(true)

  const answer = resource(async () => ({ path, ...(await api.call('material/preview', { path })) }), {
    outdated: (event, value) =>
      // The materials can be loaded after the model
      event.kind === 'projects-changed' ||
      (event.kind === 'doc-changed' && event.project === api.id && event.docs.some((doc) => value?.docs.includes(doc))),
  })
  /** The project has no Material Editor. */
  const isLeftOut = $derived(!answer.value && answer.error?.code === 'NotLoaded')
  // The answer for the last path stays until the next one comes
  const found = $derived(answer.value?.path === path ? answer.value : undefined)
  const material = $derived(found?.material)

  const exporting = new Job<ExportedMaterialTexture>()
  let exported = $state('')
  $effect(() => {
    void path
    exported = ''
  })

  async function save(name: string, overwrite = false) {
    exported = ''
    let task: Task<ExportedMaterialTexture> | undefined
    const failure = await exporting.run(
      (options) => (task = api.startTask('material/textures/export', { name, model, overwrite }, options)),
    )
    const value = failure ? undefined : await task?.done.catch(() => undefined)
    if (!value) return
    if (value.exists === null) {
      exported = t('MODEL_Properties_Material_Preview_Log_Texture_Exported', value.file)
    } else if (
      await confirm({
        title: t('MODEL_Properties_Material_Preview_Export_Texture'),
        text: value.exists,
        accept: t('TEXVIEW_Export_Overwrite'),
        danger: true,
      })
    ) {
      await save(name, true)
    }
  }
</script>

<div class="preview" hidden={isLeftOut}>
  <Section title={t('MODEL_Properties_Material_Preview_Header')} bind:open>
    {#if open}
      {#if answer.error}
        <ErrorPanel error={answer.error} onretry={answer.refresh} compact />
      {:else if found && !material}
        <p>{t('MODEL_Properties_Material_Preview_Not_Found', path)}</p>
      {:else if material}
        <div class="name">
          <IconButton
            icon="Binoculars"
            label={t('MODEL_Properties_Material_Preview_Jump_TT')}
            onclick={() => run(navigate(`material/select/${path}`, api.id))}
          />
          <strong>{material.name}</strong>
        </div>
        <p>{t('MODEL_Properties_Material_Preview_Shader', material.shader)}</p>
        <p>
          {t(
            `MODEL_Properties_Material_Preview_${material.source === 'MTD' ? 'Description' : 'Source'}`,
            material.note,
          )}
        </p>
        <h4>{t('MODEL_Properties_Material_Preview_Textures')}</h4>
        <table>
          <thead>
            <tr>
              <th>{t('MODEL_Properties_Material_Preview_Col_Type')}</th>
              <th>{t('MODEL_Properties_Material_Preview_Col_Path')}</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {#each material.textures as [type, texture], index (index)}
              <tr>
                <td>{type}</td>
                <td>{texture}</td>
                <td>
                  {#if texture}
                    <IconButton
                      plain
                      icon="Download"
                      label={t('MODEL_Properties_Material_Preview_Export_Texture_TT')}
                      disabled={exporting.running}
                      onclick={() => run(save(texture))}
                    />
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#if exporting.error}
          <p class="failed" role="alert">{exporting.error.message}</p>
        {:else if exported}
          <p role="status">{exported}</p>
        {/if}
        <h4>{t('MODEL_Properties_Material_Preview_Params')}</h4>
        <table>
          <thead>
            <tr>
              <th>{t('MODEL_Properties_Material_Preview_Col_Name')}</th>
              <th>{t('MODEL_Properties_Material_Preview_Col_Value')}</th>
            </tr>
          </thead>
          <tbody>
            {#each material.params as [name, value], index (index)}
              <tr>
                <td>{name}</td>
                <td>{value}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    {/if}
  </Section>
</div>

<style>
  .preview {
    flex: 0 1 auto;
    max-height: 45%;
    overflow: auto;
    border-top: 1px solid var(--kit-line);
    user-select: text;
  }

  .name {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  p {
    margin: 0.2rem 0;
    overflow-wrap: anywhere;
  }

  h4 {
    margin: 0.5rem 0 0.2rem;
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  th,
  td {
    padding: 0.1rem 0.4rem;
    border: 1px solid var(--kit-line);
    text-align: start;
    overflow-wrap: anywhere;
  }

  .failed {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
