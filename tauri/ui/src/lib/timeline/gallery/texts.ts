/** The texts of the three editors. */
interface TextFile {
  Entries: { Key: string; Text: string }[]
}

const files = import.meta.glob<TextFile>(
  '../../../../../../src/Smithbox.Data/Assets/Localization/English/{Animation-Editor,Cutscene-Editor-GUI,TimeAct-Editor}.json',
  { eager: true, import: 'default' },
)

export const texts: Record<string, string> = Object.fromEntries(
  Object.values(files).flatMap((file) => file.Entries.map(({ Key, Text }) => [Key, Text])),
)
