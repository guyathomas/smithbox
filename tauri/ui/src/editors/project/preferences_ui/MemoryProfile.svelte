<!-- How much of a map is read at once, and what that comes to on this machine. -->
<script lang="ts">
  import { callApp, resource } from '$lib/api'
  import { Select, t } from '$lib/kit'
  import type { OwnProps } from './definitions/define'
  import { memoryLimits, profiles } from './memory'

  let { settings }: OwnProps = $props()

  const cores = resource(() => callApp('settings/cores'), { outdated: () => false })

  const keyOf = (profile: string) => `PREF_Viewport_Load_Memory_Profile_${profile}`
  const profile = $derived(profiles[settings.Viewport_Load_Memory_Profile])
  const limits = $derived(memoryLimits(settings, cores.value ?? 1))
  const none = $derived(t('PREF_Viewport_Load_Memory_No_Limit'))
</script>

<div>
  <Select
    value={String(settings.Viewport_Load_Memory_Profile)}
    options={profiles.map((profile, at) => ({ value: String(at), label: t(keyOf(profile)) }))}
    label={t('PREF_Viewport_Load_Memory_Profile')}
    onselect={(value) => callApp('settings/set', { values: { Viewport_Load_Memory_Profile: Number(value) } })}
  />
</div>
{#if profile}<p>{t(`${keyOf(profile)}_TT`)}</p>{/if}
{#if cores.value !== undefined}
  <p>
    {t(
      'PREF_Viewport_Load_Memory_Profile_Summary',
      limits.budget ? `${limits.budget} MB` : none,
      limits.readers || none,
    )}
  </p>
{/if}

<style>
  div {
    width: 100%;
    max-width: 20rem;
  }

  p {
    margin: 0;
    color: var(--kit-muted);
  }
</style>
