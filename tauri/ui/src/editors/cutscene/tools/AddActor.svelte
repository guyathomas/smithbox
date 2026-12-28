<script lang="ts">
  import { untrack } from 'svelte'
  import { resource } from '$lib/api'
  import {
    Button,
    Checkbox,
    Combo,
    Progress,
    RangeField,
    Rows,
    SearchField,
    Section,
    Select,
    t,
    tooltip,
  } from '$lib/kit'
  import { Job, navigate } from '$lib/shell'
  import type { CutActors, CutsceneMapEnemy, NewActorSource } from '../../../bindings/ed-cutscene/ui'
  import { run, type Cutscenes } from '../ui/shared.svelte'
  import Vector from '../ui/Vector.svelte'
  import Pick from '../viewport/Pick.svelte'
  import { formOf } from './form.svelte'
  import { useMapObjects } from './objects.svelte'
  import ParamRow from './ParamRow.svelte'

  interface Props {
    cutscenes: Cutscenes
    shown: CutActors
  }
  let { cutscenes, shown }: Props = $props()

  // svelte-ignore state_referenced_locally
  const { api, view, ofView } = cutscenes
  const form = $derived(formOf(api.id, view.view))
  const HUMAN = 'c0000'
  const isHuman = $derived(form.character?.toLowerCase() === HUMAN)

  const inFront = () => ([form.position, form.facing] = [shown.position, shown.facing])
  $effect(() => {
    if (form.placedFor === shown.cut) return
    form.placedFor = shown.cut
    untrack(inFront)
  })

  // The characters of the map

  const map = useMapObjects(
    api,
    () => (form.source === 'part' ? shown.map : null),
    () => shown.docs,
  )
  const enemies = $derived(
    (map.objects?.enemies ?? []).map((enemy) => ({ ...enemy, ...map.objects!.places[enemy.place]! })),
  )
  type Enemy = (typeof enemies)[number]
  const found = $derived.by(() => {
    const { text, exact } = form.search
    const wanted = text.trim().toLowerCase()
    if (!wanted) return enemies
    return enemies.filter(({ name, model }) =>
      [name.toLowerCase(), model].some((one) => (exact ? one === wanted : one.includes(wanted))),
    )
  })
  const isUsed = (enemy: Enemy) => shown.usedParts.includes(enemy.name.toLowerCase())
  /** Where the timeline has nothing about it, a human wears what its part says. */
  const wearsPart = (enemy: CutsceneMapEnemy) => enemy.isHuman && !shown.hasEquip
  const tipOf = (enemy: Enemy) =>
    isUsed(enemy)
      ? t('CUTSCENE_ActorsTool_Part_In_Use', enemy.name)
      : wearsPart(enemy) && enemy.charaInit < 0
        ? t('CUTSCENE_ActorsTool_Part_No_CharaInit', enemy.name)
        : undefined

  function choosePart(enemy: Enemy) {
    if (isUsed(enemy)) return
    form.part = enemy.name
    ;[form.position, form.facing] = [enemy.position, enemy.facing]
    if (enemy.model) chooseCharacter(enemy.model)
  }
  function partKey(event: KeyboardEvent, enemy: Enemy) {
    if (event.key !== 'Enter' && event.key !== ' ') return
    event.preventDefault()
    choosePart(enemy)
  }

  // The character and its animations

  const characters = resource(() => api.call('cutscene/characters'))
  const characterChoices = $derived(
    (characters.value ?? []).map(({ id, alias }) => ({ value: id, label: alias ? `${id}  ${alias}` : id })),
  )
  const reading = new Job<string[]>()
  let animations = $state.raw<string[]>()
  function read(character: string) {
    animations = undefined
    void reading.run((options) => {
      const task = api.startTask('cutscene/character/read', { character }, options)
      void task.done
        .then((names) => {
          if (form.character !== character) return
          animations = names
          if (form.animation === undefined || !names.includes(form.animation))
            form.animation = names.find((name) => name.toLowerCase().startsWith('a000_000000')) ?? names[0]
        })
        .catch(() => {})
      return task
    })
  }
  function chooseCharacter(character: string) {
    if (character === form.character && (animations || reading.running)) return
    form.character = character
    form.animation = undefined
    read(character)
  }
  // After another tool was shown
  $effect(() => {
    untrack(() => {
      if (form.character !== undefined) read(form.character)
    })
  })

  const LISTED = 500
  const findAnimations = $derived((animations ?? []).map((name) => ({ value: name, label: name })))

  // Adding

  const source = $derived.by((): NewActorSource | undefined => {
    if (form.source === 'character') return { kind: 'character' }
    if (form.source === 'part') return form.part === undefined ? undefined : { kind: 'part', name: form.part }
    if (shown.map === null) return undefined
    const charaInit = isHuman && !shown.hasEquip ? form.charaInit : -1
    return { kind: 'dummy', map: shown.map, npcParam: form.npcParam, charaInit }
  })
  const name = resource(
    () => {
      const character = form.character
      const from = source
      return from && character !== undefined
        ? api.call('cutscene/actors/name', { ...ofView(), character, source: from })
        : Promise.resolve(undefined)
    },
    { outdated: (event) => event.kind === 'doc-changed' && event.project === api.id },
  )
  const adding = new Job<string>()
  const isReady = $derived(
    !adding.running && !!source && !!animations && form.animation !== undefined && !!name.value && !name.value.refusal,
  )
  async function add() {
    const { character, animation, loops, position, facing, equip } = form
    if (!source || shown.cut === null || character === undefined || animation === undefined) return
    const args = {
      ...ofView(),
      cut: shown.cut,
      source,
      character,
      animation,
      loops,
      position,
      facing,
      equip: shown.hasEquip && isHuman ? equip : null,
    }
    const error = await adding.run((options) => api.startTask('cutscene/actors/add', args, options))
    if (!error) form.part = undefined
  }

  const sources = [
    ['part', 'CUTSCENE_ActorsTool_From_Map'],
    ['dummy', 'CUTSCENE_ActorsTool_New_Dummy'],
    ['character', 'CUTSCENE_ActorsTool_Character_Only'],
  ] as const
  const isDummy = $derived(form.source === 'dummy')
</script>

{#snippet part(index: number)}
  {const enemy = $derived(found[index])}
  {#if enemy}
    <div
      class={['part', { selected: enemy.name === form.part, used: isUsed(enemy) }]}
      role="option"
      tabindex="0"
      aria-selected={enemy.name === form.part}
      aria-disabled={isUsed(enemy)}
      onclick={() => choosePart(enemy)}
      onkeydown={(event) => partKey(event, enemy)}
      {@attach tooltip(tipOf(enemy))}
    >
      <span class="kit-cut">
        {enemy.name}
        {enemy.model} ({enemy.kind}){wearsPart(enemy)
          ? `  ${t('CUTSCENE_ActorsTool_CharaInit_Short', enemy.charaInit)}`
          : ''}
      </span>
    </div>
  {/if}
{/snippet}

{#snippet equipment()}
  <Section title={t('CUTSCENE_ActorsTool_Equip_Header')} tip={t('CUTSCENE_ActorsTool_Equip_Header_TT')}>
    <Select
      value={String(form.equip)}
      options={[
        { value: '0', label: t('CUTSCENE_ActorsTool_Equip_Player') },
        { value: '2', label: t('CUTSCENE_ActorsTool_Equip_None') },
      ]}
      label={t('CUTSCENE_ActorsTool_Equip_Header')}
      tip={t('CUTSCENE_ActorsTool_Equip_Header_TT')}
      onselect={(value) => void (form.equip = Number(value))}
    />
  </Section>
{/snippet}

{#snippet character()}
  <Section title={t('CUTSCENE_Actor_Add_Character')} tip={t('CUTSCENE_ActorsTool_Character_TT')}>
    <Combo
      value={form.character ?? ''}
      options={characterChoices}
      text={form.character ?? t('CUTSCENE_Actor_Add_Character_None')}
      label={t('CUTSCENE_Actor_Add_Character')}
      placeholder={t('CUTSCENE_List_Filter_Hint')}
      disabled={reading.running}
      tip={t('CUTSCENE_ActorsTool_Character_TT')}
      onselect={chooseCharacter}
    />
  </Section>
  {#if isHuman && shown.hasEquip}
    {@render equipment()}
  {:else if isHuman && isDummy}
    <Section title={t('CUTSCENE_ActorsTool_CharaInit_Header')} tip={t('CUTSCENE_ActorsTool_CharaInit_Header_TT')}>
      <ParamRow
        {api}
        param="CharaInitParam"
        value={form.charaInit}
        label={t('CUTSCENE_ActorsTool_CharaInit_Header')}
        tip={t('CUTSCENE_ActorsTool_CharaInit_Header_TT')}
        onselect={(row) => (form.charaInit = row)}
      />
      {#if form.charaInit < 0}<p class="warning">{t('CUTSCENE_ActorsTool_CharaInit_None_Warning')}</p>{/if}
    </Section>
  {:else if isHuman}
    <p class="warning">{t('CUTSCENE_ActorsTool_C0000_No_Part_Warning')}</p>
  {/if}
  {#if isDummy}
    <Section title={t('CUTSCENE_ActorsTool_NpcParam_Header')} tip={t('CUTSCENE_ActorsTool_NpcParam_Header_TT')}>
      <ParamRow
        {api}
        param="NpcParam"
        value={form.npcParam}
        label={t('CUTSCENE_ActorsTool_NpcParam_Header')}
        tip={t('CUTSCENE_ActorsTool_NpcParam_Header_TT')}
        onselect={(row) => (form.npcParam = row)}
      />
    </Section>
  {/if}
{/snippet}

<Section title={t('CUTSCENE_ActorsTool_Add_Header')} tip={t('CUTSCENE_ActorsTool_Add_Header_TT')}>
  <div class="sources" role="radiogroup" aria-label={t('CUTSCENE_ActorsTool_Add_Header')}>
    {#each sources as [value, text] (value)}
      <label {@attach tooltip(t(`${text}_TT`))}>
        <input type="radio" name="cutscene-actor-{view.view}" {value} bind:group={form.source} />
        {t(text)}
      </label>
    {/each}
  </div>
</Section>
{#if form.source !== 'character' && shown.map === null}
  <p>{t('CUTSCENE_ActorsTool_No_Map')}</p>
{:else if isDummy && !shown.isMapOpen}
  <p>{t('CUTSCENE_ActorsTool_Map_Editor_Needed', shown.map!)}</p>
  <div>
    <Button tip={t('CUTSCENE_ActorsTool_Load_Map_TT')} onclick={() => run(navigate(`map/load/${shown.map}`, api.id))}>
      {t('CUTSCENE_ActorsTool_Load_Map', shown.map!)}
    </Button>
  </div>
{:else}
  {#if form.source === 'part'}
    {#if map.job.error}
      <p class="warning" role="alert">{map.job.error.message}</p>
    {:else if !map.objects}
      <p>{t('CUTSCENE_List_Map_Loading', shown.map!)}</p>
    {:else if !enemies.length}
      <p>{t('CUTSCENE_ActorsTool_No_Enemies', shown.map!)}</p>
    {:else}
      <SearchField
        value={form.search.text}
        exact={form.search.exact}
        onfilter={(text, exact) => void (form.search = { text, exact })}
        label={t('CUTSCENE_ActorsTool_Part')}
      />
      <div class="parts">
        <Rows count={found.length} row={part} role="listbox" aria-label={t('CUTSCENE_ActorsTool_Part')} />
      </div>
    {/if}
    {#if form.part !== undefined && isHuman && shown.hasEquip}{@render equipment()}{/if}
  {:else}
    {@render character()}
  {/if}

  <Section
    title={t('CUTSCENE_Place_Position')}
    tip={t(form.source === 'part' ? 'CUTSCENE_Actor_Add_Position_TT' : 'CUTSCENE_ActorsTool_Dummy_Position_TT')}
  >
    <Vector
      value={form.position}
      label={t('CUTSCENE_Place_Position')}
      onchange={(position) => (form.position = position)}
    />
  </Section>
  <Section title={t('CUTSCENE_Place_Facing')} tip={t('CUTSCENE_Actor_Add_Facing_TT')}>
    <RangeField
      value={Number(form.facing.toFixed(1))}
      range={{ step: 1, perUnit: 10 }}
      label={t('CUTSCENE_Place_Facing')}
      onchange={(value) => void (form.facing = value)}
      bare
    />
    <div>
      <Pick tool="Actor" cut={shown.cut} onpick={(point) => (form.position = point)} />
      <Button tip={t('CUTSCENE_Actor_Add_Front_TT')} onclick={inFront}>{t('CUTSCENE_Actor_Add_Front')}</Button>
    </div>
  </Section>

  {#if reading.running}
    <p>{t('CUTSCENE_Actor_Add_Reading', form.character ?? '')}</p>
  {:else if reading.error}
    <p class="warning" role="alert">{reading.error.message}</p>
  {:else if animations}
    <Section title={t('CUTSCENE_Actor_Add_Animation')} tip={t('CUTSCENE_Actor_Add_Animation_TT')}>
      <Combo
        value={form.animation ?? ''}
        options={findAnimations}
        text={form.animation ?? t('CUTSCENE_Actor_Add_Animation_None')}
        label={t('CUTSCENE_Actor_Add_Animation')}
        placeholder={t('CUTSCENE_List_Filter_Hint')}
        tip={t('CUTSCENE_Actor_Add_Animation_TT')}
        onselect={(animation) => void (form.animation = animation)}
      />
      <Checkbox checked={form.loops} onchange={(on) => void (form.loops = on)} tip={t('CUTSCENE_Actor_Add_Loop_TT')}>
        {t('CUTSCENE_Actor_Add_Loop')}
      </Checkbox>
    </Section>
  {/if}

  <Section title={t('CUTSCENE_ActorsTool_Actions_Header')} tip={t('CUTSCENE_ActorsTool_Actions_Header_TT')}>
    {#if name.value?.name}<p>{t('CUTSCENE_ActorsTool_Actor_Name', name.value.name)}</p>{/if}
    {#if name.value?.refusal}<p class="invalid">{name.value.refusal}</p>{/if}
    {#if isHuman}<p class="warning">{t('CUTSCENE_Actor_Add_C0000_Warning')}</p>{/if}
    <div>
      <Button
        primary
        tip={t(
          isDummy
            ? 'CUTSCENE_ActorsTool_Add_Dummy_TT'
            : form.source === 'part'
              ? 'CUTSCENE_Actor_Add_TT'
              : 'CUTSCENE_ActorsTool_Character_Add_TT',
        )}
        disabled={!isReady}
        onclick={() => void add()}
      >
        {t(
          adding.running
            ? 'CUTSCENE_Actor_Add_Building'
            : isDummy
              ? 'CUTSCENE_ActorsTool_Add_Dummy'
              : 'CUTSCENE_Actor_Add',
        )}
      </Button>
    </div>
    {#if adding.running}
      <Progress value={adding.info?.progress ?? null} label={t('CUTSCENE_Actor_Add_Building')} />
    {/if}
    {#if adding.error}<p class="invalid" role="alert">{adding.error.message}</p>{/if}
  </Section>
{/if}

<style>
  .sources {
    display: flex;
    flex-wrap: wrap;
    gap: 0.2rem 1rem;
  }

  .parts {
    display: grid;
    height: 11rem;
    border: 1px solid var(--kit-line);
    resize: vertical;
    overflow: hidden;
  }

  .part {
    display: flex;
    align-items: center;
    height: 100%;
    padding: 0 0.4rem;
    cursor: pointer;
  }

  .used {
    opacity: 0.5;
    cursor: default;
  }

  .selected {
    background: var(--ImGui_Selection);
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .invalid {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
