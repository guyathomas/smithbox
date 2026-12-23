/** The C# program's own themes and texts, without Rust. Only for the gallery and the tests. */
import type { Colors } from '../backend.svelte'

type ThemeFile = Record<string, { X: number; Y: number; Z: number; W: number }>
interface TextFile {
  Entries: { Key: string; Text: string }[]
}

const themeFiles = import.meta.glob<ThemeFile>('../../../../../../src/Smithbox.Data/Assets/Themes/*.json', {
  eager: true,
  import: 'default',
})
const textFiles = import.meta.glob<TextFile>(
  [
    '../../../../../../src/Smithbox.Data/Assets/Localization/English/{Editor-Common,Interface}.json',
    '../../../../../assets/Localization/English/core-ui-kit.json',
  ],
  { eager: true, import: 'default' },
)

const color = (file: ThemeFile, name: string): Colors[string] => {
  const { X, Y, Z, W } = file[name]!
  return [X, Y, Z, W]
}

export const themes: Record<string, Colors> = Object.fromEntries(
  Object.entries(themeFiles).map(([path, file]) => {
    const colors = Object.fromEntries(Object.keys(file).map((name) => [name, color(file, name)]))
    // As UI.cs and core-settings do for a theme from before these two
    colors.ImGui_Vanilla_Modified_Text ??= color(file, 'ImGui_PrimaryChanged_Text')
    colors.ImGui_Vanilla_Added_Text ??= color(file, 'ImGui_AuxAdded_Text')
    return [path.replace(/^.*\/|\.json$/g, ''), colors]
  }),
)

export const texts: Record<string, string> = Object.fromEntries(
  Object.values(textFiles).flatMap((file) => file.Entries.map(({ Key, Text }) => [Key, Text])),
)
