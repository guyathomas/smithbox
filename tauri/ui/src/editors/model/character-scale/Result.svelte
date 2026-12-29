<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, ErrorPanel, t } from '$lib/kit'
  import { copies } from './copies'
  import type {
    CharacterScaleRequest,
    CharacterScaleResult,
    CharacterScaleModel,
  } from '../../../bindings/ed-model/character_scale'

  let {
    request,
    result,
    source,
    onclose,
  }: {
    request: CharacterScaleRequest
    result: CharacterScaleResult
    source: CharacterScaleModel
    onclose: () => void
  } = $props()
  const api = useProject()
  const l = (key: string, ...args: unknown[]) => t('CHRSCALE_' + key, ...args)
  const rows = $derived(result.params)
  const copied = $derived(copies(rows))
  const bodyIds = $derived(rows.bodyIds.join(', ') + (rows.body > rows.bodyIds.length ? ', ...' : ''))
  let busy = $state(false)
  let error = $state.raw<unknown>()
  let saved = $state<string>()
  async function work(open: boolean) {
    if (busy) return
    busy = true
    error = undefined
    try {
      if (open && result.copyContainer !== null) {
        await api.startTask('model/view/choose', {
          view: request.view,
          file: result.copyContainer,
          load: { kind: 'first' },
        }).done
        onclose()
      } else if (!open) {
        const report = await api.startTask('files/save', { editor: 'param', scope: { kind: 'All' } }).done
        if (report.failed.length) throw new Error(report.failed.map((f) => f.name + ' ' + f.error.message).join('\n'))
        saved = t('MAP_Variant_Saved', report.saved.length)
      }
    } catch (e) {
      error = e
    } finally {
      busy = false
    }
  }
</script>

<div class="summary">
  <b>
    {request.target !== null
      ? l('Done_Copy', source.character, result.character, result.written.length, request.scale)
      : l('Done', result.character, request.scale, result.written.length)}
  </b>
  {#if result.models}<span>{l('Done_Models', result.models, result.vertices)}</span>{/if}
  {#if result.skeletonBones}<span>{l('Done_Skeleton', result.skeletonBones)}</span>{/if}
  {#if result.clips}
    <span>{l('Done_Clips', result.clips, result.exact)}</span>
    {#if result.clips > result.exact}
      <span>
        {l(
          'Done_Clips_Encoded',
          result.clips - result.exact,
          (result.worstErrorRatio * 100).toFixed(1) + '%',
          result.worstClip ?? '',
        )}
      </span>
    {/if}
  {/if}
  {#if result.physicsFiles}
    <span>
      {l(request.scaleMass ? 'Done_Ragdoll_Mass' : 'Done_Ragdoll_Kept', result.physicsFiles, result.physicsValues)}
    </span>
  {/if}
  {#if result.behaviorFiles}<span>{l('Done_Behavior', result.behaviorFiles, result.behaviorValues)}</span>{/if}
  {#if result.clothFiles}<span>{l('Done_Cloth', result.clothFiles, result.clothValues)}</span>{/if}
  {#if result.timeActFiles}<span>{l('Done_Time_Acts', result.timeActFiles, result.timeActValues)}</span>{/if}
  {#if copied.total}<span>{l('Done_Copies', copied.total, copied.details)}</span>{/if}
  {#if request.target === null && rows.body && !saved}<span>{l('Done_Params', rows.body, bodyIds)}</span>{/if}
  {#if rows.attacks}<span>{l('Part_Attacks', rows.attacks, rows.attackForks)}</span>{/if}
  {#if rows.cameras}<span>{l('Part_Lock_Camera', rows.cameras, rows.cameraForks)}</span>{/if}
  {#if rows.spacing}<span>{l('Part_Ai_Spacing', rows.spacing)}</span>{/if}
  {#if result.written.length}
    <details>
      <summary>{l('Files_Header')}</summary>
      {#each result.written as path (path)}<div>{path}</div>{/each}
    </details>
  {/if}
  {#if result.warnings.length}
    <b>{l('Failures', result.warnings.length)}</b>
    {#each result.warnings as warning, i (i)}<span>{warning}</span>{/each}
  {/if}
  {#each rows.notes as note, i (i)}<span>{note}</span>{/each}
  <span>{l('Other_Editors')}</span>
  {#if request.target !== null && result.written.length}
    <span>{l('Copy_Place_Note', result.character)}</span>
  {/if}
  {#if error}<ErrorPanel {error} compact />{/if}
  {#if saved}<span role="status">{saved}</span>{/if}
  <div class="buttons">
    {#if result.paramsChanged && !saved}
      <Button disabled={busy} tip={l('Save_Params_TT')} onclick={() => work(false)}>{l('Save_Params')}</Button>
    {/if}
    {#if result.copyContainer !== null}
      <Button disabled={busy} tip={l('Open_Copy_TT', result.character)} onclick={() => work(true)}>
        {l('Open_Copy', result.character)}
      </Button>
    {/if}
  </div>
</div>

<style>
  .summary {
    display: grid;
    gap: 0.45em;
    overflow-wrap: anywhere;
  }
  .buttons {
    display: flex;
    gap: 0.5em;
    flex-wrap: wrap;
  }
</style>
