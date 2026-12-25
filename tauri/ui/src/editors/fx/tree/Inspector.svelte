<!-- What the selected part of the effect holds (`FxInspector.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { EmptyState, ErrorPanel, Menu, Section, t } from '$lib/kit'
  import { onOff } from '../ui/menus'
  import { useEffects, useSettings } from '../ui/shared.svelte'
  import Action from './Action.svelte'
  import State from './State.svelte'

  const effects = useEffects()
  const settings = useSettings()
  const answer = resource(() => effects.api.call('fx/inspector', { view: effects.view.view }), {
    outdated: (event) =>
      effects.isChange(event) || event.kind === 'settings-changed' || event.kind === 'locale-changed',
  })
  const cog = () => [
    onOff(settings, 'FxEditor_Inspector_Show_Descriptions', 'FX_Cog_Show_Descriptions'),
    onOff(settings, 'FxEditor_Inspector_Show_Raw', 'FX_Cog_Show_Raw', 'FX_Inspector_Show_Raw_TT'),
    onOff(settings, 'FxEditor_Inspector_Show_Unknown', 'FX_Cog_Show_Unknown', 'FX_Inspector_Show_Unknown_TT'),
  ]
</script>

<div class="panel">
  <div class="top"><Menu icon="Cogs" label={t('FX_List_Options')} items={cog} /></div>
  {#if answer.error}
    <ErrorPanel error={answer.error} onretry={answer.refresh} />
  {:else if answer.value}
    {const { doc, item, content } = $derived(answer.value)}
    <!-- Made again for another part: what is typed in a field belongs to the old one -->
    {#key `${doc} ${item}`}
      <div class="content">
        {#if content.kind === 'Action'}
          <Action {effects} {settings} {doc} {item} action={content} />
        {:else if content.kind === 'State'}
          <State {effects} {doc} state={content} />
        {:else}
          <p>{content.text}</p>
          {#if content.kind === 'Node' && content.lists}
            <Section title={t('FX_Inspector_Resources_Header')} tip={t('FX_Inspector_Resources_Header_TT')}>
              <dl>
                {#each content.lists as { kind, ids } (kind)}
                  <dt>{kind}</dt>
                  <dd>{ids.join(', ') || '—'}</dd>
                {/each}
              </dl>
            </Section>
          {/if}
        {/if}
      </div>
    {/key}
  {:else if answer.value === null}
    <EmptyState title={t('FX_Inspector_No_Selection')} />
  {/if}
</div>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }

  .top {
    display: flex;
    flex: none;
    padding: 0.3rem;
  }

  .content {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.6rem;
    min-height: 0;
    padding: 0 0.5rem 0.5rem;
    overflow: auto;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.25rem 0.75rem;
    margin: 0;
  }

  dt {
    color: var(--kit-muted);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
