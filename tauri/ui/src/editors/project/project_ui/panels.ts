import { platform, startAppTask } from '$lib/api'
import { t } from '$lib/kit'
import { defineMenus, definePanels, report } from '$lib/shell'

async function openStorage() {
  await platform.openFolder(await startAppTask('project/storage-folder').done)
}

defineMenus({
  editor: 'project',
  file: () => [
    {
      label: t('PROJECT_Action_Open_Project_Storage'),
      tip: t('PROJECT_Action_Open_Project_Storage_TT'),
      icon: 'FolderOpen',
      onselect: () => void openStorage().catch(report),
    },
  ],
})

export default definePanels({
  'project/projects': {
    title: 'PROJECT_Window_Project_Editor',
    closable: false,
    load: () => import('./Projects.svelte'),
  },
})
