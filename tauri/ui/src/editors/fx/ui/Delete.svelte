<!-- Deletes effects, after showing what would miss them (`DisplayDeletePopup`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Dialog, ErrorPanel, t } from '$lib/kit'
  import type { AskedOf } from './dialogs'
  import Scan from './Scan.svelte'
  import { nameOf, type Effects } from './shared.svelte'

  let { effects, asked, onclose }: { effects: Effects; asked: AskedOf<'delete'>; onclose: () => void } = $props()

  let open = $state(true)
  const docs = $derived(asked.effects.map(({ doc }) => doc))
  const uses = resource(() => {
    void effects.shared.lookups.round
    return effects.api.call('fx/effects/uses', { docs })
  })
  /** The first ones, and that there are more. */
  const some = (names: string[], count: number) =>
    [...new Set(names.slice(0, count)), ...(names.length > count ? ['...'] : [])].join(', ')
  $effect(() => {
    if (!open) onclose()
  })
</script>

<Dialog
  bind:open
  title={t('FX_EffectList_Delete')}
  apply={t('FX_EffectList_Delete_Confirm')}
  cancel={t('FX_EffectTree_Cancel')}
  width={40}
  onapply={() => effects.api.call('fx/effects/delete', { view: effects.view.view, docs })}
>
  <div class="fields">
    <p>{t('FX_EffectList_Delete_Explain', docs.length)}</p>
    <Scan {effects} />
    {#if uses.error}<ErrorPanel error={uses.error} compact onretry={uses.refresh} />{/if}
    <ul aria-label={t('FX_EffectList_Header')}>
      {#each uses.value ?? [] as { doc, name, alias, binders, startedBy, params, others } (doc)}
        <li>
          <span>{nameOf({ name, alias })}</span>
          <span class="muted">{t('FX_EffectList_Delete_Binders', binders)}</span>
          {#if startedBy?.length}
            <span class="warning">{t('FX_EffectList_Delete_Started_By', startedBy.length, some(startedBy, 5))}</span>
          {/if}
          {#if params?.length}
            <span class="warning">
              {t(
                'FX_EffectList_Delete_Params',
                params.length,
                some(
                  params.map(({ param, row }) => `${param} ${row}`),
                  3,
                ),
              )}
            </span>
          {/if}
          {#if others?.length}
            <span class="warning">{t('FX_EffectList_Delete_External', others.length, some(others, 3))}</span>
          {/if}
        </li>
      {/each}
    </ul>
  </div>
</Dialog>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
  }

  p {
    margin: 0;
  }

  ul {
    max-height: 18rem;
    margin: 0;
    padding: 0.4rem 0.6rem;
    border: 1px solid var(--kit-line);
    overflow-y: auto;
    list-style: none;
  }

  li {
    display: flex;
    flex-direction: column;
    padding-bottom: 0.3rem;
  }

  li > :not(:first-child) {
    padding-left: 1rem;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
