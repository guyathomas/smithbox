<!-- Names from what the rows are linked to (`ParamRowNameGenerator.cs`). They are shown first, and given with Apply. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { afterSelecting, Button, Checkbox, ErrorPanel, Progress, t, tooltip, VirtualList } from '$lib/kit'
  import { navigate, report, useView } from '$lib/shell'
  import type { RowNameOptions, RowNameScope } from '../../../bindings/ed-tools/row_names'
  import type { NamesPanel } from '../../../bindings/ed-param/data_transfer'
  import Section from './Section.svelte'
  import type { NamesDraft } from './state.svelte'

  let { draft, panel }: { draft: NamesDraft; panel: NamesPanel } = $props()

  const api = useProject()
  const view = useView()
  const job = $derived(draft.generate)

  let changed = $state(0)
  const preview = resource(
    () => {
      // Another one was made, applied or cleared
      void [job.result, changed]
      return api.call('param/names/generated')
    },
    // It is gone when the params are loaded again
    { outdated: (event) => event.kind === 'doc-changed' && event.project === api.id && event.cause.kind !== 'Live' },
  )

  const sources: [keyof RowNameOptions, string][] = [
    ['paramRules', 'PARAM_RowNameGen_Source_Param_Rules'],
    ['rowText', 'PARAM_RowNameGen_Source_Row_Text'],
    ['animations', 'PARAM_RowNameGen_Source_Animations'],
    ['incoming', 'PARAM_RowNameGen_Source_Incoming'],
    ['textRefs', 'PARAM_RowNameGen_Source_Text_Refs'],
    ['paramRefs', 'PARAM_RowNameGen_Source_Param_Refs'],
    ['aliases', 'PARAM_RowNameGen_Source_Aliases'],
  ]
  const options: [keyof RowNameOptions, string][] = [
    ['onlyUnnamed', 'PARAM_RowNameGen_Option_Only_Unnamed'],
    ['chain', 'PARAM_RowNameGen_Option_Chain'],
    ['preferIncoming', 'PARAM_RowNameGen_Option_Prefer_Incoming'],
    ['sourceLabel', 'PARAM_RowNameGen_Option_Source_Label'],
    ['animationId', 'PARAM_RowNameGen_Option_Animation_ID'],
    ['itemLotMap', 'PARAM_RowNameGen_Option_ItemLot_Map'],
  ]

  const generate = (scope: RowNameScope) =>
    afterSelecting(() =>
      job.run((options) =>
        api.startTask(
          'param/names/generate',
          { view: view.view, scope, options: $state.snapshot(draft.generated), apply: false },
          options,
        ),
      ),
    )

  async function act(command: 'param/names/apply-generated' | 'param/names/clear-generated') {
    await api.call(command)
    changed++
  }
</script>

{#snippet switches(of: [keyof RowNameOptions, string][])}
  {#each of as [key, text] (key)}
    <Checkbox checked={draft.generated[key]} tip={t(`${text}_TT`)} onchange={(on) => (draft.generated[key] = on)}>
      {t(text)}
    </Checkbox>
  {/each}
{/snippet}

{#snippet scope(of: RowNameScope, text: string, missing: string | false)}
  <Button
    tip={t(`${text}_TT`)}
    disabled={job.running || missing}
    onclick={() => void Promise.resolve(generate(of)).catch(report)}
  >
    {t(text)}
  </Button>
{/snippet}

<div class="page">
  <p>{t('PARAM_RowNameGen_Hint')}</p>
  <Section title={t('PARAM_RowNameGen_Header_Sources')} tip={t('PARAM_RowNameGen_Header_Sources_TT')}>
    {@render switches(sources)}
  </Section>
  <Section title={t('PARAM_RowNameGen_Header_Options')} tip={t('PARAM_RowNameGen_Header_Options_TT')}>
    {@render switches(options)}
    <div>
      <Button
        tip={t('PARAM_RowNameGen_Action_Reread_Animations_TT')}
        disabled={job.running}
        onclick={() => void api.call('param/names/reread-animations').catch(report)}
      >
        {t('PARAM_RowNameGen_Action_Reread_Animations')}
      </Button>
    </div>
  </Section>
  <Section title={t('PARAM_RowNameGen_Header_Generate')} tip={t('PARAM_RowNameGen_Header_Generate_TT')}>
    <div class="buttons">
      {@render scope(
        'SelectedRows',
        'PARAM_RowNameGen_Action_Selected_Rows',
        !panel.selected && t('PARAM_PasteMenu_No_Selection_Exists'),
      )}
      {@render scope(
        'SelectedParam',
        'PARAM_RowNameGen_Action_Selected_Param',
        panel.param === null && t('PARAM_CSV_No_Param_Selected'),
      )}
      {@render scope('AllParams', 'PARAM_RowNameGen_Action_All_Params', false)}
    </div>
    {#if job.running}
      <Progress
        value={job.at?.progress ?? null}
        label={t('PARAM_RowNameGen_Step')}
        message={job.at?.message}
        oncancel={() => job.cancel()}
      />
    {:else if job.error}
      <ErrorPanel error={job.error} compact />
    {/if}
  </Section>

  {#if preview.error}
    <ErrorPanel error={preview.error} onretry={preview.refresh} />
  {:else if preview.value && !job.running}
    {const { names, params } = $derived(preview.value)}
    <Section title={t('PARAM_RowNameGen_Header_Preview')} tip={t('PARAM_RowNameGen_Header_Preview_TT')}>
      <div role="status">
        {names ? t('PARAM_RowNameGen_Preview_Summary', names, params) : t('PARAM_RowNameGen_Preview_None')}
      </div>
      <div class="buttons">
        {#if names}
          <Button
            primary
            tip={t('PARAM_RowNameGen_Action_Apply_TT')}
            onclick={() => void act('param/names/apply-generated').catch(report)}
          >
            {t('PARAM_RowNameGen_Action_Apply')}
          </Button>
        {/if}
        <Button
          tip={t('PARAM_RowNameGen_Action_Clear_TT')}
          onclick={() => void act('param/names/clear-generated').catch(report)}
        >
          {t('PARAM_RowNameGen_Action_Clear')}
        </Button>
      </div>
      {#if names}
        <div class="line heading" aria-hidden="true">
          <span>{t('PARAM_RowNameGen_Column_Param')}</span>
          <span>{t('PARAM_RowNameGen_Column_ID')}</span>
          <span>{t('PARAM_RowNameGen_Column_Name')}</span>
          <span>{t('PARAM_RowNameGen_Column_Source')}</span>
        </div>
        <div class="list" style:height={`${Math.min(names, 16) * 1.6 + 0.5}rem`}>
          <!-- Another preview has other rows -->
          {#key preview.value}
            <VirtualList
              source="param/names/generated"
              args={{}}
              label={t('PARAM_RowNameGen_Header_Preview')}
              selectable={false}
            >
              {#snippet row({ cells: [param, id, name, source, detail, old] })}
                {#if param !== undefined}
                  <button
                    type="button"
                    class="line"
                    onclick={() => navigate(`param/select/-1/${param}/${id}`, api.id)}
                    {@attach tooltip({
                      text: old ? `${detail}\n${t('PARAM_RowNameGen_Preview_Old_Name', old)}` : (detail ?? ''),
                      wide: true,
                    })}
                  >
                    <span class="kit-cut">{param}</span>
                    <span class="kit-cut">{id}</span>
                    <span class="kit-cut">{name}</span>
                    <span class="kit-cut">{source}</span>
                  </button>
                {/if}
              {/snippet}
            </VirtualList>
          {/key}
        </div>
      {/if}
    </Section>
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
    padding: 0.6rem;
  }

  p {
    margin: 0;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .list {
    display: flex;
    flex-direction: column;
    min-height: 0;
    border: 1px solid var(--kit-line);
  }

  .line {
    display: grid;
    grid-template-columns: 1.2fr 0.8fr 2fr 1fr;
    gap: 0.5rem;
    width: 100%;
    min-width: 0;
    text-align: left;
  }

  .heading {
    padding: 0 0.4rem;
    color: var(--kit-muted);
  }

  button.line {
    padding: 0;
    border: none;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
</style>
