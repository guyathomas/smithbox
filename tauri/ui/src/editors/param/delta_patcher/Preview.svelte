<!-- What is in a patch, with a switch for each part, before it is written or applied (`ParamDeltaPatchTree.cs`). Rust has the
     lines and the switches, since a patch can have millions of them. -->
<script lang="ts">
  import { useProject, type ListRow } from '$lib/api'
  import { Button, Checkbox, Dialog, Progress, t, tooltip, Tree } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { PatchPreview } from '../../../bindings/ed-param/delta_patcher'
  import { failedAs, type Worker } from './shared.svelte'

  interface Props {
    /** Without one the dialog is closed. */
    preview: PatchPreview | undefined
    title: string
    accept: string
    /** Runs `onapply`. */
    work: Worker
    /** Writes or applies the patch. The dialog stays open after `false`. */
    onapply: (preview: number) => Promise<unknown>
    onclose: () => void
  }

  let { preview, title, accept, work, onapply, onclose }: Props = $props()

  const api = useProject()
  let tree = $state<ReturnType<typeof Tree>>()
  /** How many params are on. */
  let on = $derived(preview?.params ?? 0)

  async function apply() {
    try {
      return preview && (await onapply(preview.preview))
    } catch (error) {
      if (failedAs(error, 'Cancelled')) return false
      throw error
    }
  }

  function close() {
    // After Apply Rust has done it already
    if (preview) void api.startTask('param/delta/preview/close', { preview: preview.preview }).done.catch(report)
    onclose()
  }

  async function turn(line: number | null, to: boolean) {
    if (!preview) return
    on = await api.call('param/delta/preview/switch', { preview: preview.preview, line, on: to })
    tree?.refresh()
  }

  async function expand(line: number, open: boolean) {
    if (!preview) return
    await api.call('param/delta/preview/expand', { preview: preview.preview, line, open })
    tree?.refresh()
  }

  const stateOf = (row: ListRow) => row.cells[1]
  const toggle = (row: ListRow) => {
    if (stateOf(row)) void turn(row.id, stateOf(row) === 'off').catch(report)
  }

  function open(event: MouseEvent, row: ListRow) {
    if (row.open === null) return
    event.stopPropagation()
    void expand(row.id, !row.open).catch(report)
  }
</script>

{#snippet line(row: ListRow)}
  {const isGroup = $derived(row.cells[2] === 'group')}
  {#if stateOf(row)}
    <Checkbox
      checked={stateOf(row) !== 'off'}
      mixed={stateOf(row) === 'mixed'}
      target={row.id}
      onchange={(on, line) => turn(line, on)}
      label={row.cells[0]}
      tip={isGroup ? t('PARAM_DeltaPatcher_Preview_Group_Toggle_TT') : undefined}
    />
  {/if}
  <!-- Another way for what the arrow does -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <span
    class={['kit-cut', { off: stateOf(row) === 'off' }]}
    ondblclick={(event) => open(event, row)}
    {@attach tooltip({ text: row.cells[0] ?? '', wide: true })}
  >
    {row.cells[0]}
  </span>
  {#if stateOf(row) === 'mixed'}
    <span class="mixed">{t('PARAM_DeltaPatcher_Preview_Row_State_Mixed')}</span>
  {/if}
{/snippet}

<Dialog
  bind:open={() => !!preview, (open) => !open && close()}
  {title}
  apply={accept}
  onapply={apply}
  blocked={on === 0 && t('PARAM_DeltaPatcher_Preview_Nothing_Enabled')}
  width={48}
>
  {#if preview}
    <p class="name">{preview.name}</p>
    <p class="about">
      <span>{t('PARAM_DeltaPatcher_Preview_Project_Type', preview.game)}</span>
      <span>{t('PARAM_DeltaPatcher_Preview_Param_Version', preview.version)}</span>
      <span role="status">
        {t('PARAM_DeltaPatcher_Preview_Param_Change_Count', on === preview.params ? on : `${on} / ${preview.params}`)}
      </span>
    </p>
    {#if preview.isForeign}
      <p class="warning" role="alert">{t('PARAM_DeltaPatcher_Other_Game', preview.game)}</p>
    {/if}
    <div class="all">
      <Button onclick={() => void turn(null, true).catch(report)}>
        {t('PARAM_DeltaPatcher_Preview_Action_Enable_All')}
      </Button>
      <Button onclick={() => void turn(null, false).catch(report)}>
        {t('PARAM_DeltaPatcher_Preview_Action_Disable_All')}
      </Button>
    </div>
    <div class="tree">
      <Tree
        bind:this={tree}
        source="param/delta/preview"
        args={{ preview: preview.preview }}
        label={title}
        row={line}
        selectable={false}
        outdated={() => undefined}
        onactivate={toggle}
        ontoggle={(row, open) => void expand(row.id, open).catch(report)}
      />
    </div>
    {#if work.progress}
      <Progress value={work.progress.progress} label={title} message={work.progress.message} oncancel={work.cancel} />
    {/if}
  {/if}
</Dialog>

<style>
  p {
    margin: 0 0 0.4rem;
  }

  .name {
    font-weight: 600;
  }

  .about {
    display: flex;
    flex-wrap: wrap;
    gap: 0.2rem 1.2rem;
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .all {
    display: flex;
    gap: 0.4rem;
    margin-bottom: 0.4rem;
  }

  .tree {
    display: flex;
    height: min(28rem, 55vh);
    border: 1px solid var(--kit-line);
  }

  .off,
  .mixed {
    color: var(--kit-muted);
  }
</style>
