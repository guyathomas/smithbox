<script lang="ts">
  import {
    Button,
    Checkbox,
    Combo,
    EmptyState,
    ErrorPanel,
    HelpButton,
    IconButton,
    Section,
    Select,
    Tabs,
    t,
  } from '$lib/kit'
  import { c, help, tabKey, tabs, tip, useNavigation } from './state.svelte'
  import Overlay from './Overlay.svelte'
  import Check from './Check.svelte'
  import Faces from './Faces.svelte'
  import Models from './Models.svelte'
  import Links from './Links.svelte'
  import Stitch from './Stitch.svelte'
  import Gates from './Gates.svelte'
  import Edit from './Edit.svelte'
  import Regenerate from './Regenerate.svelte'
  import Entities from './Entities.svelte'
  import Graph from './Graph.svelte'
  import LegacyModels from './LegacyModels.svelte'
  import NgpGates from './NgpGates.svelte'
  import NgpActions from './NgpActions.svelte'

  const nav = useNavigation()
  const data = $derived(nav.maps)
  const map = $derived(nav.choice)
  const page = $derived(nav.page)
  const inspector = $derived(page?.inspector)
  const item = $derived(inspector ? page?.items[inspector.pick.face.entry] : null)
  const selection = $derived(page?.selected != null ? page.items[page.selected] : null)
  const report = $derived(page?.report)
  const prefix = $derived(data && data.game !== 'Havok' ? data.game + '_' : '')
  const glossary = [
    'Navmesh',
    'Sets',
    'NameID',
    'Placeholder',
    'Quarters',
    'Connections',
    'Links',
    'Gates',
    'Clearance',
    'FaceData',
    'NodeBanks',
  ]
  let tab = $state('Overlay')
  const label = (id: string) =>
    c(
      id === 'FaceData' && prefix
        ? prefix + 'Tab_Flags'
        : (id === 'Entities' || id === 'Graph' ? 'Nvm_' : '') + tabKey(id),
    )
  const modes: Record<string, string> = {
    Off: 'Mode_None',
    Brush: 'Mode_Vertex_Edit',
    FaceAdd: 'Mode_Face_Add',
    FaceRemove: 'Mode_Face_Remove',
    NgpGate: 'Ngp_Mode_Gate',
    Entity: 'Nvm_Mode_Entity',
    Node: 'Nvm_Mode_Node',
    Connect: 'Nvm_Mode_Connect',
  }
  const entries = $derived(data ? tabs(data.game).map((id) => ({ id, label: label(id) })) : [])
  const helpTexts = $derived(prefix ? [c(prefix + 'Tab_' + (tab === 'FaceData' ? 'Flags' : tab) + '_Help')] : help(tab))

  $effect(() => {
    if (entries.length && !entries.some((entry) => entry.id === tab)) tab = 'Overlay'
  })
</script>

<div class="navigation">
  {#if nav.error}
    <ErrorPanel error={nav.error} onretry={nav.retry} />
  {/if}
  {#if data?.game === 'Unsupported'}
    <EmptyState title={c('Unsupported_Game')} />
  {:else if data && !map}
    <EmptyState title={c('No_Maps')} />
  {:else if data && map}
    <div class="line">
      <Combo
        label={c('Map_Header')}
        tip={c('Map_TT')}
        value={String(map.id)}
        options={data.maps.map((m) => ({ value: String(m.id), label: m.name }))}
        disabled={nav.busy}
        onselect={(id) => nav.choose(Number(id))}
      />
      <HelpButton title={c('Header')} texts={[c(prefix + 'Description')]} />
      {#if nav.busy}
        <Button plain onclick={nav.cancel}>{t('INTERFACE_Message_Box_Cancel')}</Button>
      {/if}
    </div>
    {#each data.maps as other (other.id)}
      {#if other.pending && other.id !== map.id}
        <p class="warn">{c('Edit_Pending_Other_Map', other.name)}</p>
      {/if}
    {/each}
    {#if !map.available}
      <EmptyState
        title={data.game === 'Nvm'
          ? c('Nvm_No_Binder', map.name)
          : data.game === 'Ngp'
            ? c('Ngp_No_File', map.name)
            : c(map.files ? 'No_Nva' : 'No_Havok')}
      />
    {:else if page}
      <fieldset disabled={nav.busy} aria-busy={nav.busy}>
        <Section title={c('Viewport_Header')} tip={tip('Viewport_Header')}>
          <div class="actions">
            {#if page.game === 'Havok'}
              <HelpButton
                title={c('Glossary_Header')}
                texts={glossary.map((term) => c('Glossary_' + term) + ' — ' + c('Glossary_' + term + '_Text'))}
              />
            {/if}
            <Checkbox
              checked={page.display.shown}
              tip={tip('Overlay_Show')}
              onchange={(shown) => nav.update({ shown })}
            >
              {c('Overlay_Show')}
            </Checkbox>
            {#if page.hasOSet}
              <Select
                label={c('Overlay_Header')}
                value={page.display.oSet ? 'O' : 'N'}
                options={['N', 'O'].map((value) => ({ value, label: c('Overlay_Set_' + value) }))}
                onselect={(v) => nav.update({ oSet: v === 'O' })}
              />
            {/if}
            {#if page.display.mode !== 'Off'}
              <IconButton icon="Stop" label={c('Mode_Stop_TT')} onclick={() => nav.update({ mode: 'Off' })} />
            {/if}
          </div>
          <p class={{ accent: page.display.mode !== 'Off' }}>
            {c(modes[page.display.mode] ?? 'Mode_' + page.display.mode)}
          </p>
          {#if inspector && item}
            <div class="line">
              <IconButton
                plain
                icon="Times"
                label={c('Picked_Clear_TT')}
                onclick={() => nav.send({ kind: 'ClearFace' })}
              />
              {#if page.game === 'Ngp'}
                <p>{c('Ngp_Picked_Status', inspector.pick.face.face, item.entry, item.label)}</p>
              {:else if page.game === 'Nvm'}
                <p>{c('Nvm_Picked_Status', inspector.pick.face.face, item.file ?? '—', item.label)}</p>
              {:else}
                <p>{c('Picked_Status', inspector.pick.face.face, item.label, item.model ?? item.entry)}</p>
              {/if}
            </div>
          {/if}
          {#if selection && page.game === 'Havok'}
            <div class="line">
              <IconButton
                plain
                icon="Times"
                label={c('Model_Clear_TT')}
                onclick={() => nav.send({ kind: 'ClearModel' })}
              />
              <p>{c('Model_Status', selection.model ?? selection.entry)}</p>
            </div>
          {:else if selection && !inspector}
            <p>{selection.label}</p>
          {/if}
          {#if page.nvm?.node}
            <div class="line">
              <IconButton
                plain
                icon="Times"
                label={c('Nvm_Node_Clear_TT')}
                onclick={() => nav.send({ kind: 'ClearNode' })}
              />
              <p>{c('Nvm_Node_Status', page.nvm.node.index, page.nvm.node.edges.length)}</p>
            </div>
          {/if}
          {#if page.pending.length}
            <p class="warn">{c('Pending_Status', page.pending.length, page.name)}</p>
          {/if}
          {#if report}
            <p class={{ warn: report.errors > 0 || report.stale }}>
              {report.errors || report.warnings
                ? c('Check_Status', report.errors, report.warnings)
                : c('Check_Status_Clean')}
              {report.stale ? c('Check_Status_Stale') : ''}
            </p>
          {/if}
          {#if page.error && !nav.error}<p class="warn" role="alert">{page.error}</p>{/if}
          {#if page.message}<p class="accent" role="status">{page.message}</p>{/if}
        </Section>
        <Tabs tabs={entries} bind:selected={tab} label={c('Header')}>
          {#snippet end()}
            {#if helpTexts.length}<HelpButton title={label(tab)} texts={helpTexts} />{/if}
          {/snippet}
          {#snippet children(active)}
            {#key page.map}
              <div class="tab">
                {#if active === 'Overlay'}
                  <Overlay {page} send={nav.send} update={nav.update} />
                {:else if active === 'Stitch'}
                  <Stitch {page} send={nav.send} update={nav.update} />
                {:else if active === 'Gates' && page.ngp}
                  <NgpGates {page} send={nav.send} update={nav.update} />
                {:else if active === 'Entities'}
                  <Entities {page} send={nav.send} update={nav.update} />
                {:else if active === 'Graph'}
                  <Graph {page} send={nav.send} update={nav.update} />
                {:else if active === 'Gates'}
                  <Gates {page} send={nav.send} update={nav.update} />
                {:else if active === 'Edit'}
                  <Edit {page} send={nav.send} update={nav.update} />
                {:else if active === 'Links'}
                  <Links {page} send={nav.send} update={nav.update} />
                {:else if active === 'FaceData'}
                  <Faces {page} send={nav.send} update={nav.update} />
                  {#if page.ngp}<NgpActions {page} send={nav.send} tab="FaceData" />{/if}
                {:else if active === 'Check'}
                  <Check {page} send={nav.send} update={nav.update} />
                  {#if page.ngp}<NgpActions {page} send={nav.send} tab="Check" />{/if}
                {:else if active === 'Regenerate'}
                  <Regenerate {page} send={nav.send} />
                {:else if active === 'Models' && page.game !== 'Havok'}
                  <LegacyModels {page} send={nav.send} />
                  {#if page.ngp}<NgpActions {page} send={nav.send} tab="Models" />{/if}
                {:else if active === 'Models'}
                  <Models {page} send={nav.send} update={nav.update} onstitch={() => (tab = 'Stitch')} />
                {/if}
              </div>
            {/key}
          {/snippet}
        </Tabs>
      </fieldset>
    {:else if nav.busy || nav.result.loading}
      <p role="status">{t('KIT_Loading')}</p>
    {/if}
  {/if}
</div>

<style>
  .navigation,
  fieldset,
  .tab {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    gap: 0.55rem;
  }
  .navigation {
    height: 100%;
    padding: 0.5rem;
    overflow: auto;
  }
  fieldset {
    flex: 1;
    margin: 0;
    border: 0;
    padding: 0;
  }
  .tab {
    padding: 0.5rem 0.2rem;
    overflow: auto;
    height: 100%;
  }
  .navigation :global(.actions) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
  }
  .navigation :global(.line) {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }
  .navigation :global(.line > :first-child) {
    flex: 1;
    min-width: 0;
  }
  .navigation :global(.warn) {
    color: var(--ImGui_Warning_Text_Color);
  }
  .navigation :global(.accent) {
    color: var(--ImGui_Benefit_Text_Color);
  }
  .navigation :global(.small) {
    color: var(--kit-muted);
  }
  .navigation :global(.swatch) {
    width: 0.85rem;
    height: 0.85rem;
    display: inline-block;
    vertical-align: middle;
    margin-right: 0.25rem;
    border: 1px solid var(--kit-line);
  }
  .navigation :global(p) {
    margin: 0;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
  .navigation :global(.fields) {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 10rem), 1fr));
    gap: 0.25rem;
  }
  .navigation :global(.points) {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.25rem;
  }
  .navigation :global([role='tablist']) {
    flex-wrap: wrap;
  }
  .navigation :global(.items) {
    max-height: 16rem;
    overflow: auto;
  }
  .navigation :global(.items table) {
    width: 100%;
    border-collapse: collapse;
    text-align: left;
    font-variant-numeric: tabular-nums;
  }
  .navigation :global(.items :is(th, td)) {
    border-bottom: 1px solid var(--kit-line);
    padding: 0.15rem 0.25rem;
    vertical-align: top;
  }
  .navigation :global(.items th) {
    position: sticky;
    top: 0;
    background: var(--ImGui_ChildBg);
    z-index: 1;
  }
  .navigation :global(.items tr.selected) {
    background: var(--ImGui_Selection);
  }
</style>
