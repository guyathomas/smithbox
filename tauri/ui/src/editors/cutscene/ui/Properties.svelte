<!-- The selected event with its parameters and, for a camera, its keys. Without one: what the cut was built from
     (`CutscenePropertiesView.cs`). -->
<script lang="ts">
  import { Button, ErrorPanel, IconButton, Menu, SearchField, t } from '$lib/kit'
  import { PropertyGrid } from '$lib/props'
  import { navigate, settingsOf } from '$lib/shell'
  import Actor from '../viewport/Actor.svelte'
  import Gizmo from '../viewport/Gizmo.svelte'
  import { useScene } from '../viewport/live.svelte'
  import CameraSection from './CameraSection.svelte'
  import { propertiesCog, settingKeys } from './menus'
  import Overview from './Overview.svelte'
  import { run, useCutscenes } from './shared.svelte'

  const cutscenes = useCutscenes()
  const { api, view, answer, ofView } = cutscenes
  const settings = settingsOf(settingKeys)
  const panel = $derived(cutscenes.panel)
  const live = useScene()
  const picture = $derived(live.active?.picture)
  const actor = $derived(
    picture?.cut === panel?.cut?.id && picture?.doc === panel?.cutscene?.doc
      ? picture?.actors.find((row) => row.id === picture?.selectedActor)
      : undefined,
  )
  const shown = $derived(panel?.cutscene?.isRead ? panel.cutscene : undefined)
  const event = $derived(panel?.event ?? undefined)
  const placement = $derived(panel?.placement ?? undefined)
  const canDeselect = $derived(event !== undefined || placement !== undefined)
  const deselect = () => run(api.call('cutscene/view/deselect', { ...ofView(), step: false }))
  const follow = (command: string) => run(navigate(command, api.id))
</script>

{#if answer.error && !panel}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if panel}
  <div class="panel">
    <div class="top">
      <Menu icon="Cogs" label={t('EDITOR_CogMenu_TT')} items={() => propertiesCog(settings, canDeselect, deselect)} />
      <div class="search">
        <SearchField
          value={panel.propertySearch.text}
          exact={panel.propertySearch.exact}
          onfilter={(text, exact) =>
            api.call('cutscene/view/search', { ...ofView(), what: 'Properties', search: { text, exact } })}
          label={t('CUTSCENE_Window_Properties')}
        />
      </div>
      <IconButton
        icon="AngleDoubleLeft"
        label={t('CUTSCENE_Properties_Deselect')}
        tip={t('CUTSCENE_Properties_Deselect_TT')}
        disabled={!canDeselect}
        onclick={deselect}
      />
    </div>
    {#if shown && panel.cut}
      {#if placement !== undefined}
        {const title = $derived(t('CUTSCENE_Properties_Move'))}
        <section aria-label={title}>
          <h3>{title}</h3>
          <p class="muted">{t('CUTSCENE_Properties_Placement_Hint')}</p>
          <Gizmo />
          <div class="keys">
            <PropertyGrid
              target={{ source: 'cutscene/placement', objects: [placement], view: view.view }}
              history={view.history}
              label={title}
            />
          </div>
          {#if shown.isUnsaved}<p class="unsaved">{t('CUTSCENE_Properties_Unsaved')}</p>{/if}
          <div>
            <Button onclick={() => run(api.call('cutscene/view/select-placement', { ...ofView(), animation: null }))}>
              {t('CUTSCENE_Properties_Placement_Done')}
            </Button>
          </div>
        </section>
      {/if}
      {#if event !== undefined}
        <div class="split">
          <div class="grid">
            <PropertyGrid
              target={{ source: 'cutscene/event', objects: [event], view: view.view }}
              history={view.history}
              onnavigate={follow}
              onclose={answer.refresh}
              label={t('CUTSCENE_Properties_Event')}
            />
          </div>
          {#if actor}<Actor {actor} />{/if}
          <CameraSection {cutscenes} cut={panel.cut} isUnsaved={shown.isUnsaved} map={shown.map} />
        </div>
      {:else}
        <Overview {cutscenes} cutscene={shown.doc} cut={panel.cut} />
      {/if}
    {/if}
  </div>
{/if}

<style>
  .panel,
  .split {
    display: flex;
    flex: 1;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .top {
    display: flex;
    align-items: flex-start;
    gap: 0.3rem;
    padding: 0.3rem;
  }

  .search {
    flex: 1;
    min-width: 0;
  }

  section {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 0.3rem;
    padding: 0 0.3rem 0.4rem;
    border-bottom: 1px solid var(--kit-line);
  }

  .grid {
    flex: 1 1 50%;
    min-height: 6rem;
    overflow: auto;
  }

  h3,
  p {
    margin: 0;
    font-size: inherit;
    overflow-wrap: anywhere;
  }

  .muted {
    color: var(--kit-muted);
  }

  .unsaved {
    color: var(--ImGui_Benefit_Text_Color);
  }
</style>
