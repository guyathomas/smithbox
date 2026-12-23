<!-- Deleting the copies that saves leave, and taking the project off the list. -->
<script lang="ts">
  import { ApiError, startAppTask } from '$lib/api'
  import { Button, confirm, ErrorPanel, t } from '$lib/kit'
  import type { BackupKind, FoundBackups } from '../../../bindings/ed-project/project_ui'
  import { editor } from './projects.svelte'
  import Section from './Section.svelte'

  let { guid }: { guid: string } = $props()

  let open = $state(false)
  let busy = $state(false)
  let result = $state<string[]>([])
  let failure = $state.raw<ApiError>()

  function question(kind: BackupKind, found: FoundBackups): string {
    if (kind === 'Folders') {
      return t(
        'PROJECT_Configuration_Dialog_Delete_Comprehensive_Backups',
        found.count,
        found.size,
        found.names[0],
        found.last,
      )
    }
    const names = found.names.map((name) => `\n${name}`).join('') + (found.count > found.names.length ? '\n....' : '')
    const kept = found.keptOriginals ? t('PROJECT_Configuration_Dialog_Backup_Bak_Excluded') : ''
    return t(
      'PROJECT_Configuration_Dialog_Delete_Backup_Files_Summary',
      found.bakCount,
      found.count - found.bakCount,
      found.size,
      names + kept,
    )
  }

  async function clean(kind: BackupKind) {
    result = []
    failure = undefined
    busy = true
    try {
      const found = await startAppTask('project/find-backups', { guid, kind }).done
      if (!found.count) {
        result = [
          t(`PROJECT_Configuration_Dialog_No_${kind === 'Files' ? 'Backup_Files' : 'Comprehensive_Backups'}`),
          ...(found.keptOriginals ? [t('PROJECT_Configuration_Dialog_Backup_Bak_Excluded').trim()] : []),
        ]
        return
      }
      const name = `PROJECT_Configuration_Action_Delete_${kind === 'Files' ? 'Backup_Files' : 'Comprehensive_Backups'}`
      if (!(await confirm({ title: t(name), text: question(kind, found), accept: t(name), danger: true }))) return
      const failed = await startAppTask('project/delete-backups', found.id).done
      result = [t('PROJECT_Backups_Deleted', found.count - failed.length), ...failed]
    } catch (error) {
      failure = ApiError.from(error)
    } finally {
      busy = false
    }
  }
</script>

<Section title={t('PROJECT_Overview_Maintenance')} tip={t('PROJECT_Overview_Maintenance_TT')} bind:open>
  <p>{t('PROJECT_Overview_Maintenance_Hint')}</p>
  <div class="buttons">
    <Button
      disabled={busy}
      tip={t('PROJECT_Configuration_Action_Delete_Backup_Files_TT')}
      onclick={() => void clean('Files')}
    >
      {t('PROJECT_Configuration_Action_Delete_Backup_Files')}
    </Button>
    <Button
      disabled={busy}
      tip={t('PROJECT_Configuration_Action_Delete_Comprehensive_Backups_TT')}
      onclick={() => void clean('Folders')}
    >
      {t('PROJECT_Configuration_Action_Delete_Comprehensive_Backups')}
    </Button>
  </div>
  {#if result.length}
    <div role="status">
      {#each result as line, at (at)}<p>{line}</p>{/each}
    </div>
  {/if}
  {#if failure}<ErrorPanel error={failure} />{/if}
  <div class="buttons remove">
    <Button icon="Trash" tip={t('PROJECT_Overview_Remove_Project_TT')} onclick={() => void editor.remove(guid)}>
      {t('PROJECT_Overview_Remove_Project')}
    </Button>
  </div>
</Section>

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }

  .remove :global(button) {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
