<!-- Below the properties of an event: the lines of the scripts that name it (`HavokEventView_Scripts.cs`). A click opens the
     Script window there. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Section, t, tooltip } from '$lib/kit'
  import { useHavok } from '../../hkx/ui/shared.svelte'
  import { showScript } from './shared.svelte'

  const { api, view, isMine } = useHavok()
  const of = { view: view.view }
  let isOpen = $state(true)
  const events = resource(() => api.call('behavior/scripts/events', of), {
    outdated: (event) => isMine(event) || (event.kind === 'doc-changed' && event.project === api.id),
  })
  const found = $derived(events.value)
  const mentions = $derived(found?.mentions)
</script>

{#if found && !found.isRead}
  <p class="mentions muted">{t('HAVOK_EventView_Scripts_Loading', found.scripts)}</p>
{:else if found && mentions}
  <div class="mentions">
    <Section
      title={t('HAVOK_EventView_Script_Mentions', found.hasMore ? `${mentions.length}+` : mentions.length)}
      tip={t('HAVOK_EventView_Script_Mentions_TT', found.scripts)}
      bind:open={isOpen}
    >
      {#if isOpen && !mentions.length}
        <p class="muted">{t('HAVOK_EventView_Script_Not_Named')}</p>
      {:else if isOpen}
        <div class="lines">
          <table>
            <thead>
              <tr>
                <th>{t('HAVOK_EventView_Script_Column_Line')}</th>
                <th>{t('HAVOK_EventView_Script_Column_Function')}</th>
                <th>{t('HAVOK_EventView_Script_Column_Text')}</th>
              </tr>
            </thead>
            <tbody>
              {#each mentions as { path, name, line, function: inside, text } (`${path}:${line}`)}
                <tr>
                  <td>
                    <button
                      type="button"
                      onclick={() => showScript({ api, of }, path, line)}
                      {@attach tooltip(t('HAVOK_EventView_Script_Mention_TT'))}
                    >
                      {name}:{line + 1}
                    </button>
                  </td>
                  <td class="muted">{inside ?? '-'}</td>
                  <td class="text">{text}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </Section>
  </div>
{/if}

<style>
  .mentions {
    flex: none;
    margin: 0;
    padding: 0.3rem 0.5rem;
    border-top: 1px solid var(--kit-line);
  }

  .lines {
    max-height: 12rem;
    overflow: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  th,
  td {
    padding: 0.1rem 0.6rem 0.1rem 0;
    text-align: start;
    vertical-align: top;
    white-space: nowrap;
  }

  th {
    position: sticky;
    top: 0;
    background: var(--ImGui_ChildBg);
    font-weight: normal;
  }

  p {
    margin: 0;
  }

  .muted,
  th {
    color: var(--kit-muted);
  }

  .text {
    font-family: var(--kit-mono);
  }

  button {
    padding: 0;
    border: 0;
    background: none;
    color: var(--kit-accent);
    font: inherit;
    cursor: pointer;
  }

  button:hover {
    text-decoration: underline;
  }
</style>
