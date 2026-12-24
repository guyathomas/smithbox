<!-- The name that the user gives to a file or a machine, in its menu (`EsdAliasMenu.cs`). -->
<script lang="ts">
  import type { ProjectApi } from '$lib/api'
  import { t, TextField, tooltip } from '$lib/kit'
  import type { Named } from '../../../bindings/ed-esd/esd_core'

  interface Props {
    api: ProjectApi
    of: Named
    value: string
    /** The name that the game has. */
    given?: string
  }

  let { api, of, value, given = '' }: Props = $props()
</script>

<div class="alias" {@attach tooltip(t('ESD_Alias_Confirm_TT'))}>
  <TextField
    {value}
    target={of}
    label={t('ESD_Alias_Name')}
    placeholder={t('ESD_Alias_Name')}
    oncommit={(name, of) => api.startTask('esd/alias/set', { of, name }).done}
  />
  {#if given}<span>{t('ESD_Alias_Edd_Name', given)}</span>{/if}
</div>

<style>
  .alias {
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
    width: 18rem;
    padding: 0.2rem 0.6rem;
  }

  span {
    color: var(--kit-muted);
  }
</style>
