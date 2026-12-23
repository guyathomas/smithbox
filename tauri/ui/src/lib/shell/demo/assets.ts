/** The program's own texts for the shell, without Rust. */
import { texts as kit, themes } from '$lib/kit/gallery/assets'

interface TextFile {
  Entries: { Key: string; Text: string }[]
}

const files = import.meta.glob<TextFile>(
  [
    '../../../../../../src/Smithbox.Data/Assets/Localization/English/{Logger,System,Input-Common,Program,*nsaved*,Param*,*Stub*,Editor*,Project*,Settings*,Map-Editor*,Model*,Text-Editor*,Preferences*}.json',
    '../../../../../assets/Localization/English/core-shell-ui.json',
  ],
  { eager: true, import: 'default' },
)

export const texts: Record<string, string> = {
  ...Object.fromEntries(Object.values(files).flatMap((file) => file.Entries.map(({ Key, Text }) => [Key, Text]))),
  ...kit,
}
export { themes }
