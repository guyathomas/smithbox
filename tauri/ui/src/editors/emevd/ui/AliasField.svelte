<!-- The name that the user gives to a file or an event, in its menu (`EmevdAliasMenu.cs`). -->
<script lang="ts">
  import type { ProjectApi } from '$lib/api'
  import { t, TextField, tooltip } from '$lib/kit'

  interface Props {
    api: ProjectApi
    /** The file or the event. */
    item: number
    value: string
    /** The name that the game has. */
    given?: string
  }

  let { api, item, value, given = '' }: Props = $props()
</script>

<div class="alias" {@attach tooltip(t('EMEVD_Alias_Confirm_TT'))}>
  <TextField
    {value}
    target={item}
    label={t('EMEVD_Alias_Name')}
    placeholder={t('EMEVD_Alias_Name')}
    oncommit={(text, item) => api.startTask('emevd/alias/set', { item, text }).done}
  />
  {#if given}<span>{t('EMEVD_Alias_Emeld_Name', given)}</span>{/if}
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
