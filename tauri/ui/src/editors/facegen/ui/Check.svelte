<!-- What is wrong with the faces and who has them (`FaceGenCheckTool.cs`). Once it ran, the answer follows each edit. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, IconButton, Section, t } from '$lib/kit'
  import { openPanel } from '$lib/shell'
  import type { FaceIssue, FaceIssueKind, FaceRow } from '../../../bindings/ed-facegen/facegen_core'
  import Links from './Links.svelte'
  import { outdatedFor, run, useFaces } from './shared.svelte'

  const faces = useFaces()
  const { api, state: kept } = faces
  const panel = $derived(faces.panel)
  const answer = resource(() => (kept.checked ? api.call('facegen/check') : Promise.resolve(undefined)), {
    outdated: (event, value) => kept.checked && outdatedFor(api.id)(event, value),
  })
  const found = $derived(answer.value)

  const kinds = [
    ['MissingFace', 'FACEGEN_Check_Missing', 'FACEGEN_Check_Missing_Tip'],
    ['UnknownPart', 'FACEGEN_Check_Unknown_Part', 'FACEGEN_Check_Unknown_Part_TT'],
    ['HiddenSlider', 'FACEGEN_Check_Hidden_Slider', 'FACEGEN_Check_Hidden_Slider_TT'],
  ] as const
  const open = $state<Record<FaceIssueKind, boolean>>({ MissingFace: true, UnknownPart: true, HiddenSlider: false })
  const of = (kind: FaceIssueKind) => found?.issues.filter((issue) => issue.kind === kind) ?? []

  /** The face that a missing one is made from. */
  const source = $derived(panel?.isReferenced ? panel.face : null)

  function show(kind: FaceIssueKind, row: FaceRow) {
    if (kind === 'MissingFace') faces.openInParams(row.param, row.id)
    else run(api.call('facegen/select', { row: row.row }))
  }

  async function showUnused() {
    const referenced = (await api.call('facegen/params')).faces[0]
    if (referenced) await api.call('facegen/param', { doc: referenced.doc })
    kept.usage = 'Unused'
    void openPanel('facegen/faces', { focus: true })
  }

  const createText = ({ face }: FaceIssue) =>
    source
      ? t('FACEGEN_Check_Create_Face', face ?? '', source.label)
      : t('FACEGEN_Check_Create_Face_No_Source', face ?? '')
</script>

<div class="page">
  <p>{t('FACEGEN_Check_Hint')}</p>
  <div>
    <Button
      onclick={() => {
        if (kept.checked) answer.refresh()
        kept.checked = true
      }}
    >
      {t('FACEGEN_Check_Run')}
    </Button>
  </div>
  {#if answer.error}
    <ErrorPanel error={answer.error} onretry={answer.refresh} compact />
  {:else if found}
    {#if !found.issues.length}<p role="status">{t('FACEGEN_Check_Clean')}</p>{/if}
    {#each kinds as [kind, title, tip] (kind)}
      {const issues = $derived(of(kind))}
      {#snippet create(at: number)}
        {const issue = $derived(issues[at])}
        {#if issue}
          <IconButton
            plain
            icon="Plus"
            label={createText(issue)}
            tip={t('FACEGEN_Check_Create_Face_TT')}
            disabled={!source}
            onclick={async () =>
              source && (await api.call('facegen/create', { source: source.row, character: issue.row.row }))}
          />
        {/if}
      {/snippet}
      {#if issues.length}
        <div class={{ warning: kind !== 'HiddenSlider' }}>
          <Section title={t(title, issues.length)} tip={t(tip)} bind:open={open[kind]}>
            {#if open[kind]}
              <Links
                rows={issues.map(({ row, detail }) => ({ row, note: detail }))}
                label={t(title, issues.length)}
                tip={t(kind === 'MissingFace' ? 'FACEGEN_References_Link_TT' : 'FACEGEN_Check_Show_Face_TT')}
                onopen={(row) => show(kind, row)}
                button={kind === 'MissingFace' ? create : undefined}
              />
            {/if}
          </Section>
        </div>
      {/if}
    {/each}
    <div class="unused">
      <p>{t('FACEGEN_Check_Unused', found.unused, found.faces)}</p>
      {#if found.unused}<Button onclick={showUnused}>{t('FACEGEN_Check_Show_Unused')}</Button>{/if}
    </div>
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 0.5rem;
    overflow-y: auto;
  }

  p {
    margin: 0;
    color: var(--kit-muted);
  }

  .warning :global(h3) {
    color: var(--ImGui_Warning_Text_Color);
  }

  .unused {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }
</style>
