<!-- How the model of this view differs from the game's (`ModelVanillaCompareTool.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, confirm, ErrorPanel, Rows, Section, t, Table, Tabs, tooltip } from '$lib/kit'
  import type { ComparedModelObject, ObjectKind } from '../../../bindings/ed-model/check_diff'
  import { isOf, run, useModels } from '../ui/shared.svelte'

  const { api, view, shared } = useModels()
  const of = { view: view.view }
  const answer = resource(() => api.call('model/vanilla/compare', of), {
    outdated: (event, value) =>
      event.kind === 'locale-changed' ||
      isOf(event, api.id, view.view) ||
      (event.kind === 'doc-changed' && event.project === api.id && event.docs.some((doc) => value?.docs.includes(doc))),
  })
  const compared = $derived(answer.value)
  const selected = $derived(compared?.selected)
  $effect(() => {
    const model = compared?.docs[0]
    if (model !== undefined && compared?.hasVanilla === null) void shared.readVanilla(api, view.view, model)
  })

  /** The four kinds that are compared, and what several are called. */
  const kinds: Partial<Record<ObjectKind, [one: string, many: string]>> = {
    material: ['MODEL_Vanilla_Kind_Material', 'MODEL_Vanilla_Kind_Materials'],
    node: ['MODEL_Vanilla_Kind_Node', 'MODEL_Vanilla_Kind_Nodes'],
    dummy: ['MODEL_Vanilla_Kind_Dummy', 'MODEL_Vanilla_Kind_Dummies'],
    mesh: ['MODEL_Vanilla_Kind_Mesh', 'MODEL_Vanilla_Kind_Meshes'],
  }
  const full = ({ kind, name }: { kind: ObjectKind | null; name: string }) =>
    kind ? `${t(kinds[kind]?.[0] ?? kind)}: ${name}` : name

  const COUNTS = ['current', 'vanilla', 'modified', 'added', 'removed'] as const
  const titles = {
    current: 'MODEL_Vanilla_Column_Current',
    vanilla: 'MODEL_Vanilla_Column_Vanilla',
    modified: 'MODEL_Vanilla_Column_Modified',
    added: 'MODEL_Vanilla_Column_Added',
    removed: 'MODEL_Vanilla_Column_Removed',
  }
  const countColumns = $derived([
    { id: 'list', label: t('MODEL_Vanilla_Column_List'), share: 1.3 },
    ...COUNTS.map((id) => ({ id, label: t(titles[id]) })),
  ])
  const fieldColumns = $derived([
    { id: 'field', label: t('MODEL_Vanilla_Column_Field') },
    { id: 'current', label: t('MODEL_Vanilla_Column_Current'), share: 1.3 },
    { id: 'vanilla', label: t('MODEL_Vanilla_Column_Vanilla'), share: 1.3 },
    { id: 'revert', label: '', share: 0.7 },
  ])

  let tab = $state<'modified' | 'added' | 'removed'>('modified')
  const tabs = $derived([
    { id: 'modified', label: t('MODEL_Vanilla_Tab_Modified', compared?.modified.length ?? 0) },
    { id: 'added', label: t('MODEL_Vanilla_Tab_Added', compared?.added.length ?? 0) },
    { id: 'removed', label: t('MODEL_Vanilla_Tab_Removed', compared?.removed.length ?? 0) },
  ])
  const listed = $derived((tab === 'added' ? compared?.added : compared?.modified) ?? [])

  const revert = (path: string | null) =>
    selected && run(api.call('model/vanilla/revert', { ...of, object: selected.object, path }))

  async function revertModel(name: string) {
    const isSure = await confirm({
      title: t('MODEL_Vanilla_Revert_Model_Title'),
      text: t('MODEL_Vanilla_Revert_Model_Text', name),
      accept: t('MODEL_Vanilla_Revert_Model_Yes'),
      danger: true,
    })
    if (isSure) await api.startTask('model/view/revert', of).done
  }
</script>

{#snippet object(at: number)}
  {const one = $derived<ComparedModelObject | undefined>(listed[at])}
  {#if one}
    <button
      class="object kit-cut"
      aria-current={one.selected}
      onclick={() => run(shared.select(api, view.view, one.object))}
      {@attach tooltip(t('MODEL_Vanilla_Tool_Select_TT'))}
    >
      <span class={tab}>{full(one)}</span>
    </button>
  {/if}
{/snippet}

{#snippet removed(at: number)}
  {const one = $derived(compared?.removed[at])}
  {#if one}
    <div class="removed-object">
      {#if one.kind === 'mesh'}
        <span class="muted" {@attach tooltip(t('MODEL_Vanilla_Restore_Mesh'))}>
          {t('MODEL_Vanilla_Tool_No_Restore')}
        </span>
      {:else}
        <Button
          tip={t('MODEL_Vanilla_Tool_Restore_TT')}
          onclick={() => run(api.call('model/vanilla/restore', { ...of, kind: one.kind, index: one.index }))}
        >
          {t('MODEL_Vanilla_Tool_Restore')}
        </Button>
      {/if}
      <span class="kit-cut">{full(one)}</span>
    </div>
  {/if}
{/snippet}

{#if answer.error && !compared}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if compared}
  <div class="page">
    <p class="muted">{t('MODEL_Vanilla_Tool_Hint')}</p>
    {#if compared.name === null}
      <p>{t('MODEL_Vanilla_Tool_No_Model')}</p>
    {:else if compared.hasVanilla === null}
      <p>{t('MODEL_Vanilla_Reading', compared.name)}</p>
    {:else if !compared.hasVanilla}
      <p>{t('MODEL_Vanilla_Tool_No_Vanilla', compared.name)}</p>
    {:else}
      <Section title={t('MODEL_Vanilla_Tool_Summary_Header')} tip={t('MODEL_Vanilla_Tool_Summary_Header_TT')}>
        <Table columns={countColumns} label={t('MODEL_Vanilla_Tool_Summary_Header')} count={compared.counts.length}>
          {#snippet cell(at, { id })}
            {const row = $derived(compared.counts[at])}
            {#if row}
              {id === 'list' ? t(kinds[row.kind]?.[1] ?? row.kind) : row[id as (typeof COUNTS)[number]]}
            {/if}
          {/snippet}
        </Table>
      </Section>

      {#if selected}
        <Section title={t('MODEL_Vanilla_Tool_Selected_Header')} tip={t('MODEL_Vanilla_Tool_Selected_Header_TT')}>
          {#if selected.added}
            <p class="added">{t('MODEL_Vanilla_Tool_Added', full(selected))}</p>
          {:else if !selected.fields.length}
            <p>{t('MODEL_Vanilla_Tool_Unchanged', full(selected))}</p>
          {:else}
            <p class="modified">{t('MODEL_Vanilla_Tool_Fields', full(selected), selected.fields.length)}</p>
            <div class="fields">
              <Table
                columns={fieldColumns}
                label={t('MODEL_Vanilla_Tool_Selected_Header')}
                count={selected.fields.length}
                key={(at) => selected.fields[at]?.path ?? at}
              >
                {#snippet cell(at, { id })}
                  {const field = $derived(selected.fields[at])}
                  {#if !field}
                    <!-- The list became shorter -->
                  {:else if id === 'revert'}
                    {#if field.canRevert}
                      <Button
                        tip={t(
                          field.isGeometry ? 'MODEL_Vanilla_Tool_Revert_Geometry_TT' : 'MODEL_Vanilla_Tool_Revert_TT',
                        )}
                        onclick={() => revert(field.path)}
                      >
                        {t('MODEL_Vanilla_Tool_Revert')}
                      </Button>
                    {/if}
                  {:else}
                    {const text = $derived(
                      id === 'field' ? field.path : id === 'current' ? field.current : field.vanilla,
                    )}
                    <div class="kit-cut kit-selectable" {@attach tooltip(text)}>{text}</div>
                  {/if}
                {/snippet}
              </Table>
            </div>
            <Button tip={t('MODEL_Vanilla_Tool_Revert_Object_TT')} onclick={() => revert(null)}>
              {t('MODEL_Vanilla_Tool_Revert_Object')}
            </Button>
          {/if}
        </Section>
      {/if}

      <Section title={t('MODEL_Vanilla_Tool_Changes_Header')} tip={t('MODEL_Vanilla_Tool_Changes_Header_TT')}>
        <div class="changes">
          <div class="tabs"><Tabs {tabs} bind:selected={tab} label={t('MODEL_Vanilla_Tool_Changes_Header')} /></div>
          {#if tab === 'removed' ? compared.removed.length : listed.length}
            <Rows
              count={tab === 'removed' ? compared.removed.length : listed.length}
              row={tab === 'removed' ? removed : object}
              rowHeight={1.9}
              class="list"
            />
          {:else}
            <p>{t('MODEL_Vanilla_Tool_None')}</p>
          {/if}
        </div>
      </Section>

      <Section title={t('MODEL_Vanilla_Tool_Actions_Header')} tip={t('MODEL_Vanilla_Tool_Actions_Header_TT')}>
        <Button tip={t('MODEL_Vanilla_Tool_Revert_Model_TT')} onclick={() => run(revertModel(compared.name ?? ''))}>
          {t('MODEL_Vanilla_Tool_Revert_Model')}
        </Button>
      </Section>
    {/if}
  </div>
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .muted {
    color: var(--kit-muted);
  }

  .modified {
    color: var(--ImGui_Vanilla_Modified_Text);
  }

  .added {
    color: var(--ImGui_Vanilla_Added_Text);
  }

  .fields {
    display: flex;
    max-height: 20rem;
  }

  .changes {
    display: flex;
    flex-direction: column;
    height: 16rem;
    border: 1px solid var(--kit-line);
  }

  .changes p {
    padding: 0.4rem;
  }

  .changes :global(.list) {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }

  .tabs {
    display: flex;
    flex: none;
  }

  .object {
    display: block;
    width: 100%;
    height: 1.9rem;
    padding: 0 0.4rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }

  .object:hover {
    background: var(--ImGui_Selection_Hover);
  }

  .object[aria-current='true'] {
    background: var(--ImGui_Selection);
  }

  .removed-object {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    height: 1.9rem;
    padding: 0 0.4rem;
  }
</style>
