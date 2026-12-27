<!-- Where the selected object leads: other maps, collisions, small bases and params (`PropInfo_Part_ConnectCollision`,
     `PropInfo_Region_Connection`, `PropInfo_Region_SmallBaseAttach`, `PropInfo_ParamJumps`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Combo, ErrorPanel, Section, t, tooltip } from '$lib/kit'
  import { navigate } from '$lib/shell'
  import type { BaseHere, OtherMap } from '../../../bindings/ed-map/props'
  import Links from './Links.svelte'
  import { isOf, run, useMaps, useSettings } from './shared.svelte'

  interface Props {
    object: number
    /** Of the object. */
    map: string
    name: string
  }
  const { object, map, name }: Props = $props()
  const { api, view, shared } = useMaps()
  const settings = useSettings()
  const values = $derived(settings.values)
  const answer = resource(() => api.call('map/properties/connections', { object }), {
    // Maps that are opened and closed are in the views
    outdated: (event) => isOf(event, api.id) || (event.kind === 'doc-changed' && event.project === api.id),
  })
  const found = $derived(answer.value)
  const connect = $derived(found?.connect)
  const connects = $derived(found?.collision?.connects)
  const showsPlaces = $derived(values.MapEditor_Properties_Display_Behavior_Information)

  const select = (object: number) => run(shared.select(api, view.view, object))
  const fit = (collision: number, connects: number[]) => run(api.call('map/connect/fit', { collision, connects }))
  const load = (map: string) => run(api.call('map/load-all', { view: view.view, maps: [map], preferred: null }))

  let target = $state('')
  const problem = resource(
    () => (target ? api.call('map/connect/problem', { collision: object, target }) : Promise.resolve(null)),
    {
      outdated: (event) => event.kind === 'doc-changed' && event.project === api.id,
    },
  )
  const blocked = $derived(target ? (problem.value ?? false) : t('MAP_ConnectCollision_Create_Need_Target'))
  const suggestions = async () =>
    (await api.call('map/connect/suggestions', { object })).map(({ name, alias }) => ({
      value: name,
      label: alias ? `${name} ${alias}` : name,
    }))
  async function create() {
    await api.call('map/connect/create', { collision: object, target })
    target = ''
  }

  async function show({ base, isPlaced }: BaseHere) {
    if (isPlaced) await api.call('map/small-base/reset', { base })
    else await api.call('map/small-base/show', { view: view.view, base, map, region: name })
    await answer.refresh()
  }
</script>

{#snippet otherMap({ name, alias, state }: OtherMap)}
  <p>
    {t('MAP_ConnectCollision_Target', name)}
    <span class="muted">{alias}</span>
  </p>
  {#if state === 'Missing'}
    <p class="warning">{t('MAP_ConnectCollision_Target_Missing', name)}</p>
  {:else if state === 'Closed'}
    <div>
      <Button tip={t('MAP_ConnectCollision_Load_Target_TT')} onclick={() => load(name)}>
        {t('MAP_ConnectCollision_Load_Target', name)}
      </Button>
    </div>
  {:else}
    <div>
      <Button tip={t('MAP_Properties_Go_To_Map_TT')} onclick={() => run(navigate(`map/load/${name}`, api.id))}>
        {t('MAP_Properties_Go_To_Map', name)}
      </Button>
    </div>
  {/if}
{/snippet}

{#if answer.error}
  <ErrorPanel error={answer.error} onretry={answer.refresh} compact />
{:else if found}
  {#if showsPlaces && found.target}
    <Section title={t('MAP_ConnectCollision_Target_Header')}>{@render otherMap(found.target)}</Section>
  {/if}
  {#if showsPlaces && connect}
    <Section title={t('MAP_ConnectCollision_Header')} tip={t('MAP_ConnectCollision_Header_TT')}>
      {#if connect.target}
        {@render otherMap(connect.target)}
      {:else}
        <p class="warning">{t('MAP_ConnectCollision_No_Target')}</p>
      {/if}
      {#if connect.collision === null}
        <p class="warning">{t('MAP_ConnectCollision_No_Collision')}</p>
      {:else if connect.collisionObject === null}
        <p class="warning">{t('MAP_ConnectCollision_Collision_Missing', connect.collision)}</p>
      {:else}
        {const collision = $derived(connect.collisionObject)}
        <div>
          <Button tip={t('MAP_ConnectCollision_Select_Collision_TT')} onclick={() => select(collision)}>
            {t('MAP_ConnectCollision_Select_Collision', connect.collision)}
          </Button>
        </div>
        {#if !connect.fits}
          <p class="warning">{t('MAP_ConnectCollision_Mismatch')}</p>
          <div>
            <Button tip={t('MAP_ConnectCollision_Match_TT')} onclick={() => fit(collision, [object])}>
              {t('MAP_ConnectCollision_Match')}
            </Button>
          </div>
        {/if}
      {/if}
      {#each connect.texts as { text, isWarning } (text)}<p class={{ warning: isWarning }}>{text}</p>{/each}
      <p class={{ warning: connect.usage.isWarning }} {@attach tooltip(t('MAP_ConnectCollision_Usage_TT'))}>
        {connect.usage.text}
      </p>
      {#if connect.back && connect.target}
        {#if connect.back.length}
          {const title = $derived(t('MAP_ConnectCollision_Back', connect.target.name, connect.back.length))}
          <p {@attach tooltip(t('MAP_ConnectCollision_Back_TT'))}>{title}</p>
          <Links
            label={title}
            links={connect.back.map(({ object, name }) => ({ id: object, text: name, go: () => select(object) }))}
          />
        {:else}
          <p class="muted">{t('MAP_ConnectCollision_Back_None', connect.target.name)}</p>
        {/if}
      {/if}
    </Section>
  {/if}
  {#if showsPlaces && connects}
    {const title = $derived(t('MAP_ConnectCollision_Collision_Header', connects.length))}
    {const wrong = $derived(connects.filter(({ fits }) => !fits))}
    <Section {title} tip={t('MAP_ConnectCollision_Collision_Header_TT')}>
      <Links
        label={title}
        links={connects.map(({ object, name, target, fits }) => ({
          id: object,
          text: target ? `${name} → ${target}` : name,
          tip: t('MAP_ConnectCollision_Select_Connect_TT'),
          ...(fits ? {} : { warning: t('MAP_ConnectCollision_Mismatch') }),
          go: () => select(object),
        }))}
      />
      {#if wrong.length}
        <p class="warning">{t('MAP_ConnectCollision_Mismatch_Count', wrong.length)}</p>
        <div>
          <Button
            tip={t('MAP_ConnectCollision_Match_All_TT')}
            onclick={() =>
              fit(
                object,
                wrong.map(({ object }) => object),
              )}
          >
            {t('MAP_ConnectCollision_Match_All')}
          </Button>
        </div>
      {/if}
      <div class="line">
        <Combo
          label={t('MAP_ConnectCollision_Create_Target')}
          tip={t('MAP_ConnectCollision_Create_Target_TT')}
          placeholder={t('MAP_ConnectCollision_Create_Target')}
          note={t('MAP_ConnectCollision_Create_Suggestions_TT')}
          value={target}
          text={target}
          options={suggestions}
          typed={(name) => ({ value: name, label: name })}
          onselect={(name) => void (target = name)}
        />
        <Button
          tip={t('MAP_ConnectCollision_Create_TT', target || '…')}
          disabled={blocked}
          onclick={() => run(create())}
        >
          {t('MAP_ConnectCollision_Create')}
        </Button>
      </div>
      {#if problem.value}<p class="warning">{problem.value}</p>{/if}
    </Section>
  {/if}
  {#if showsPlaces && found.bases.length}
    <Section title={t('MAP_SmallBase_Header')} tip={t('MAP_SmallBase_Header_TT')}>
      {#each found.bases as base (`${base.base} ${base.variation}`)}
        {const key = $derived(base.isPlaced ? 'MAP_SmallBase_Reset' : 'MAP_SmallBase_Preview')}
        <div class="line">
          <span class="text">{base.text}</span>
          <Button tip={t(`${key}_TT`, base.variation)} onclick={() => run(show(base))}>{t(key)}</Button>
        </div>
      {/each}
    </Section>
  {/if}
  {#if values.MapEditor_Properties_Display_Reference_Information && found.params.length}
    {const title = $derived(t('MAP_Properties_Params_Header'))}
    <Section {title} tip={t('MAP_Properties_Params_Header_TT')}>
      <Links
        label={title}
        links={found.params.map(({ text, command }) => ({
          id: command,
          text,
          go: () => run(navigate(command, api.id)),
        }))}
      />
    </Section>
  {/if}
{/if}

<style>
  .line {
    display: flex;
    align-items: center;
    gap: 0.3rem;
  }

  .text {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .muted {
    color: var(--kit-muted);
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
