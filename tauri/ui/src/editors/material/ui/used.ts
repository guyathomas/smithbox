import { t } from '$lib/kit'

/** What the last scan of the models knows of a material that gets another name or goes. */
export function usedBy(models: number | null): string {
  if (models === null) return t('MAT_FileList_Used_By_Unknown')
  return models ? t('MAT_FileList_Used_By_Warning', models) : t('MAT_FileList_Used_By_None')
}
