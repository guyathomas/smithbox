<!-- What is known about the bank and the selected sound or event (`SoundProperties.cs`). A right click copies a value. -->
<script lang="ts">
  import { ApiError, resource } from '$lib/api'
  import { Button, ContextMenu, EmptyState, ErrorPanel, Section, t, TextField } from '$lib/kit'
  import type { SoundFact, SoundLink } from '../../../bindings/ed-sound/ui'
  import { copyText, run, useSound } from './shared.svelte'

  const sound = useSound()
  const { api, view } = sound
  const panel = $derived(sound.panel)
  // Whatever changes the panel changes this too
  const answer = resource(() => {
    void sound.panel
    return api.call('sound/properties', { view: view.view })
  })
  const shown = $derived(answer.value)

  /** The decoder is asked about a sound once. */
  let asked: number | undefined
  $effect(() => {
    const id = panel?.toPlay
    if (id == null || id === asked || shown?.shown !== 'Sounds' || shown.decoder || shown.decoderError) return
    asked = id
    problem = undefined
    const done = api.startTask('sound/view/info', { view: view.view }).done
    done.catch((reason) => asked === id && (problem = ApiError.from(reason).message))
  })
  /** Why it can't be asked, such as without vgmstream. */
  let problem = $state<string>()
  const decoderError = $derived(shown?.decoderError ?? problem)

  const isEvent = $derived(shown?.shown === 'Events')
  const number = $derived(shown?.alias?.number)
  const stored = $derived(shown?.alias?.name ?? '')
  const setAlias = async (name: string) => {
    if (number === undefined) return
    await api.startTask('sound/set-alias', { number, name }).done
    answer.refresh()
  }

  const copy = (value: string) => [{ label: t('PROPS_Copy_Value'), onselect: () => copyText(value) }]
  const go = (link: SoundLink) => run(api.call('sound/view/go', { view: view.view, id: link.id }))
</script>

{#snippet facts(all: SoundFact[])}
  <dl>
    {#each all as { name, value }, at (at)}
      <dt>{name}</dt>
      <ContextMenu label={name} items={() => copy(value)}><dd>{value}</dd></ContextMenu>
    {/each}
  </dl>
{/snippet}

{#if answer.error && !shown}
  <ErrorPanel error={answer.error} onretry={answer.refresh} />
{:else if shown}
  <div class="page">
    <Section title={t('SOUND_Properties_Bank_Header')} tip={t('SOUND_Properties_Bank_Header_TT')}>
      {@render facts(shown.bank)}
    </Section>
    {#if shown.shown}
      {const header = $derived(isEvent ? 'SOUND_Properties_Event_Header' : 'SOUND_Properties_Sound_Header')}
      <Section title={t(header)} tip={t(`${header}_TT`)}>{@render facts(shown.facts)}</Section>

      {#if isEvent || shown.links.length}
        {const title = $derived(isEvent ? 'SOUND_Properties_Event_Sounds_Header' : 'SOUND_Properties_Played_By_Header')}
        <Section title={t(title)} tip={t(`${title}_TT`)}>
          <ul>
            {#each shown.links as link (link.id)}
              <li>
                <Button
                  plain
                  disabled={isEvent && !link.canPlay ? t('SOUND_Label_Empty') : false}
                  onclick={() => go(link)}
                  ondblclick={() => isEvent && link.canPlay && sound.play(link.id)}
                >
                  {link.text}
                </Button>
              </li>
            {:else}
              <li class="muted">{t('SOUND_Properties_Event_No_Sounds')}</li>
            {/each}
          </ul>
          {#if shown.more}<p class="muted">{t('SOUND_Properties_More', shown.more)}</p>{/if}
        </Section>
      {/if}

      {#if !isEvent}
        <Section title={t('SOUND_Properties_Alias_Header')} tip={t('SOUND_Properties_Alias_Header_TT')}>
          {#if number === undefined}
            <p class="muted">{t('SOUND_Alias_No_Sound_Id')}</p>
          {:else}
            <div class="alias">
              <TextField
                value={stored}
                target={number}
                label={t('SOUND_Properties_Alias_Header')}
                oncommit={(name) => setAlias(name.trim())}
              />
              <Button disabled={!stored} tip={t('SOUND_Alias_Clear_TT', number)} onclick={() => run(setAlias(''))}>
                {t('SOUND_Alias_Clear')}
              </Button>
            </div>
          {/if}
        </Section>
        <Section title={t('SOUND_Properties_Decoder_Header')} tip={t('SOUND_Properties_Decoder_Header_TT')}>
          {#if shown.decoder}
            {@render facts(shown.decoder)}
          {:else if decoderError}
            <p class="problem">{decoderError}</p>
          {:else}
            <p class="muted">{panel?.toPlay == null ? '-' : t('SOUND_Properties_Decoder_Reading')}</p>
          {/if}
        </Section>
      {/if}
    {/if}
  </div>
{:else if answer.value === null}
  <EmptyState title={t('SOUND_Sounds_Select_Bank')} />
{/if}

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: 0.7rem;
    padding: 0.5rem;
    overflow-y: auto;
  }

  dl {
    display: grid;
    grid-template-columns: minmax(6rem, auto) 1fr;
    gap: 0.2rem 0.8rem;
    margin: 0;
  }

  dt,
  .muted {
    color: var(--kit-muted);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
    white-space: pre-line;
    user-select: text;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  p {
    margin: 0;
  }

  .alias {
    display: flex;
    gap: 0.4rem;
  }

  .problem {
    color: var(--ImGui_Warning_Text_Color);
    white-space: pre-line;
  }
</style>
