<!-- Variable Assignment and Mass Edit: a page that finds objects, and one that does something with them. -->
<script lang="ts" generics="F extends AssignForm | MassEditForm">
  import { type Snippet, untrack } from 'svelte'
  import { resource } from '$lib/api'
  import { ErrorPanel, Progress, t, Tabs } from '$lib/kit'
  import type { BehaviorObjectsFound } from '../../../bindings/ed-havok/behavior_tools'
  import type { Behavior } from '../ui/shared.svelte'
  import FindObjects from './FindObjects.svelte'
  import Page from './Page.svelte'
  import { isSame, type AssignForm, type MassEditForm } from './state.svelte'

  interface Props {
    behavior: Behavior
    form: F
    texts: string
    /** The name of the other tab in the texts. */
    second: string
    /** Gets what was found, whether the inputs are others now, and what does something and shows its failure. */
    edit: Snippet<[BehaviorObjectsFound | null, boolean, (act: () => Promise<unknown>) => Promise<void>]>
  }

  let { behavior, form, texts, second, edit }: Props = $props()
  const { api, of, info, havok } = untrack(() => behavior)
  const job = $derived(form.job)

  const answer = resource(
    () => {
      void job.round
      return api.call('behavior/edit/found', { ...of, tool: form.tool })
    },
    {
      outdated: (event) => havok.isMine(event) || (event.kind === 'doc-changed' && event.project === api.id),
    },
  )
  const found = $derived(answer.value ?? null)
  const isOther = $derived(!!found && !isSame(found.query, form.query))
  const blocked = $derived(info.value === null ? t('HAVOK_Scope_Needs_File') : false)

  let failure = $state.raw<unknown>()
  async function call(act: () => Promise<unknown>) {
    failure = undefined
    try {
      await act()
    } catch (reason) {
      failure = reason
    }
    answer.refresh()
  }
  const error = $derived(failure ?? job.error ?? answer.error)

  function clear() {
    form.clear()
    form.planned = null
    job.cancel()
    job.error = undefined
    void call(() => api.call('behavior/edit/forget', { ...of, tool: form.tool }))
  }

  const tab = (id: string, name: string) => ({
    id,
    label: t(`${texts}_Tab_${name}`),
    tip: t(`${texts}_Tab_${name}_TT`),
  })
</script>

<p class="intro">{t(`${texts}_Hint`)}</p>
<Tabs
  label={t(`${texts}_Header`)}
  tabs={[tab('find', 'Find'), tab('change', second)]}
  bind:selected={() => form.tab, (id) => (form.tab = id)}
>
  {#snippet children(tab)}
    <Page>
      {#if job.running}
        <Progress
          value={job.info?.progress ?? null}
          label={t(`${texts}_Header`)}
          message={job.info?.message}
          oncancel={() => job.cancel()}
        />
      {/if}
      {#if error}<ErrorPanel {error} compact />{/if}
      {#if tab === 'find'}
        <FindObjects {api} view={of.view} {form} {texts} {found} {isOther} {blocked} onclear={clear} />
      {:else if answer.value !== undefined}
        {@render edit(found, isOther, call)}
      {/if}
    </Page>
  {/snippet}
</Tabs>

<style>
  .intro {
    margin: 0.4rem;
    color: var(--kit-muted);
  }
</style>
