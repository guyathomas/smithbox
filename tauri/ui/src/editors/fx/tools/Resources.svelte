<!-- The textures and models of the selected effect, and which binders have them (`FxResourcesTool.cs`). -->
<script lang="ts">
  import './tools.css'
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, Section, t, tooltip } from '$lib/kit'
  import type { FxResource } from '../../../bindings/ed-fx/ui_list'
  import { run, useEffects } from '../ui/shared.svelte'

  const effects = useEffects()
  const { api, view } = effects
  const shown = $derived(effects.info.value?.shown ?? null)
  const doc = $derived(shown && !shown.error ? shown.doc : undefined)
  const used = resource(() => (doc === undefined ? Promise.resolve(undefined) : api.call('fx/resources', { doc })), {
    outdated: effects.isChange,
  })
  const pending = resource(() => api.call('fx/resources/pending'), { outdated: effects.isChange })

  const kindOf = (kind: string) => t(`FX_ResourcesTool_Kind_${kind}`)
  const stateOf = ({ file, isNear }: FxResource) =>
    file === null ? t('FX_ResourcesTool_Missing') : isNear ? '' : t('FX_ResourcesTool_Elsewhere')
  const select = (item: number) => run(api.call('fx/view/select-item', { view: view.view, item }))
</script>

<div class="fx-tool">
  <p class="muted">{t('FX_ResourcesTool_Hint')}</p>
  {#if pending.value?.length}
    <Section title={t('FX_ResourcesTool_Pending_Header')} tip={t('FX_ResourcesTool_Pending_Header_TT')}>
      <ul aria-label={t('FX_ResourcesTool_Pending_Header')}>
        {#each pending.value as { kind, file, replaces, binders } (`${kind}/${file}`)}
          <li>
            <span>
              {kindOf(kind)}
              {file}
              {t(replaces ? 'FX_ResourcesTool_Pending_Replaces' : 'FX_ResourcesTool_Pending_New')}
            </span>
            <span class="muted">{binders.join(', ')}</span>
            <div>
              <Button
                tip={t('FX_ResourcesTool_Pending_Remove_TT')}
                onclick={() => run(api.call('fx/resources/remove-pending', { kind, file }))}
              >
                {t('FX_ResourcesTool_Pending_Remove')}
              </Button>
            </div>
          </li>
        {/each}
      </ul>
    </Section>
  {/if}
  {#if used.error}
    <ErrorPanel error={used.error} compact onretry={used.refresh} />
  {:else if !used.value}
    <p>{t('FX_ReferencesTool_No_Effect')}</p>
  {:else}
    {const all = $derived(used.value)}
    <Section title={t('FX_ResourcesTool_List_Header')} tip={t('FX_ResourcesTool_List_Header_TT')}>
      {#if all.length}
        <p>
          {t(
            'FX_ResourcesTool_Summary',
            all.length,
            all.filter(({ file }) => file === null).length,
            all.filter(({ file, isNear }) => file !== null && !isNear).length,
          )}
        </p>
        <ul aria-label={t('FX_ResourcesTool_List_Header')}>
          {#each all as found (`${found.kind}/${found.name}`)}
            {const { kind, name, file, isNear, binders, actions, action, id } = $derived(found)}
            <li>
              <span
                class={file === null ? 'warning' : isNear ? '' : 'elsewhere'}
                {@attach tooltip(binders.join('\n') || undefined)}
              >
                {kindOf(kind)}
                {name}
                {stateOf(found)}
              </span>
              <span class="muted">{actions.join(', ')}</span>
              {#if file !== null}
                <span class="muted">{t('FX_ResourcesTool_File', file, binders.length)}</span>
              {/if}
              <div class="buttons">
                <Button tip={t('FX_ResourcesTool_Select_Action_TT')} onclick={() => select(action)}>
                  {t('FX_ResourcesTool_Select_Action')}
                </Button>
                <Button tip={t('FX_ResourcesTool_Users_TT')} onclick={() => effects.showUsers(String(id))}>
                  {t('FX_ResourcesTool_Users')}
                </Button>
              </div>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="muted">{t('FX_EffectList_None')}</p>
      {/if}
    </Section>
  {/if}
</div>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    padding: 0.4rem 0;
    border-top: 1px solid var(--kit-line);
    overflow-wrap: anywhere;
  }

  li > :not(:first-child) {
    padding-left: 1rem;
  }

  .elsewhere {
    color: var(--ImGui_Benefit_Text_Color);
  }

  .buttons {
    display: flex;
    gap: 0.4rem;
  }
</style>
