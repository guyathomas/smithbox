<script lang="ts">
  import { platform } from '$lib/api'
  import { Button, t } from '$lib/kit'
  import { report, shell } from '$lib/shell'

  const open = (link: string) => void platform.openLink(t(link)).catch(report)
</script>

<div>
  <p class="kit-selectable">{t('HELP_Current_Version', shell.version)}</p>
  <Button tip={t('HELP_Action_Go_To_Wiki_TT')} onclick={() => open('HELP_Wiki_Link')}>
    {t('HELP_Action_Go_To_Wiki')}
  </Button>
  <Button tip={t('HELP_Action_Go_To_Github_TT')} onclick={() => open('HELP_Github_Link')}>
    {t('HELP_Action_Go_To_Github')}
  </Button>
</div>

<style>
  div {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    padding: 0.5rem;
  }

  p {
    margin: 0;
  }
</style>
