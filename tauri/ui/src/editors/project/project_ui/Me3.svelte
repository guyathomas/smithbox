<!-- A profile for Mod Engine 3, and starting the game with it. Not there for the games it doesn't know. -->
<script lang="ts">
  import { ApiError, callApp, platform, resource, startAppTask } from '$lib/api'
  import { Button, ErrorPanel, t } from '$lib/kit'
  import Section from './Section.svelte'

  let { guid, round }: { guid: string; round: number } = $props()

  const me3 = resource(
    () => {
      void round
      return startAppTask('project/me3', guid).done
    },
    { outdated: (event) => event.kind === 'settings-changed' || event.kind === 'projects-changed' },
  )

  let open = $state(true)
  let busy = $state(false)
  let failure = $state.raw<ApiError>()

  async function attempt(run: () => Promise<unknown>) {
    failure = undefined
    busy = true
    try {
      await run()
    } catch (error) {
      failure = ApiError.from(error)
    }
    busy = false
    me3.refresh()
  }

  async function createProfile() {
    if (!me3.value?.hasFolder) {
      const folder = await platform.pickFolder({
        title: t('PROJECT_Configuration_Dialog_Select_ME3_Profile_Dir'),
        place: 'me3-profiles',
      })
      if (folder === null) return
      await callApp('settings/set', { values: { Project_ME3_Profile_Directory: folder } })
      // One from before may be in it
      if ((await startAppTask('project/me3', guid).done).profile) return
    }
    await startAppTask('project/create-profile', guid).done
  }
</script>

{#if me3.value?.isSupported}
  {const profile = $derived(me3.value.profile)}
  <Section title={t('PROJECT_Overview_ME3')} tip={t('PROJECT_Overview_ME3_TT')} bind:open>
    <div class="buttons">
      <Button
        icon="Play"
        tip={t('PROJECT_Configuration_Action_Launch_Mod_TT')}
        disabled={busy || (!profile && t('PROJECT_No_Me3_Profile'))}
        onclick={() => void attempt(() => startAppTask('project/launch', guid).done)}
      >
        {t('PROJECT_Configuration_Action_Launch_Mod')}
      </Button>
      <Button
        icon="Plus"
        tip={t('PROJECT_Configuration_Action_Create_Mod_Profile_TT')}
        disabled={busy || (!!profile && t('PROJECT_Has_Me3_Profile', profile))}
        onclick={() => void attempt(createProfile)}
      >
        {t('PROJECT_Configuration_Action_Create_Mod_Profile')}
      </Button>
    </div>
    {#if failure}<ErrorPanel error={failure} />{/if}
  </Section>
{/if}

<style>
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
</style>
