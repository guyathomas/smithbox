/** For the tests: the real texts and the settings of a new installation, as the C# program has them. */
import { texts as shared } from '$lib/shell/demo/assets'
import type { Settings } from '../../../bindings/sb-settings/settings'
import defaults from '../../../../../crates/sb-settings/tests/fixtures/settings/configuration/default.json'

interface TextFile {
  Entries: { Key: string; Text: string }[]
}

const files = import.meta.glob<TextFile>(
  [
    '../../../../../../src/Smithbox.Data/Assets/Localization/English/*.json',
    '../../../../../assets/Localization/English/*.json',
  ],
  { eager: true, import: 'default' },
)

export const texts: Record<string, string> = {
  ...Object.fromEntries(Object.values(files).flatMap((file) => file.Entries.map(({ Key, Text }) => [Key, Text]))),
  ...shared,
}

export const newSettings = () => structuredClone(defaults) as unknown as Settings
