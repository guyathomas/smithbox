import { check, named, type Section } from './define'

export const text: Section[] = [
  {
    title: 'PREF_Category_General',
    items: [
      named('TextEditor_Primary_Language_DES', 'textLanguages', {
        title: 'PREF_TextEditor_Primary_Language',
        games: ['DES'],
      }),
      named('TextEditor_Primary_Language_DS1', 'textLanguages', {
        title: 'PREF_TextEditor_Primary_Language',
        games: ['DS1'],
      }),
      named('TextEditor_Primary_Language_DS1R', 'textLanguages', {
        title: 'PREF_TextEditor_Primary_Language',
        games: ['DS1R'],
      }),
      named('TextEditor_Primary_Language_DS2', 'textLanguages', {
        title: 'PREF_TextEditor_Primary_Language',
        games: ['DS2'],
      }),
      named('TextEditor_Primary_Language_DS2S', 'textLanguages', {
        title: 'PREF_TextEditor_Primary_Language',
        games: ['DS2S'],
      }),
      named('TextEditor_Primary_Language_BB', 'textLanguages', {
        title: 'PREF_TextEditor_Primary_Language',
        games: ['BB'],
      }),
      named('TextEditor_Primary_Language_DS3', 'textLanguages', {
        title: 'PREF_TextEditor_Primary_Language',
        games: ['DS3'],
      }),
      named('TextEditor_Primary_Language_SDT', 'textLanguages', {
        title: 'PREF_TextEditor_Primary_Language',
        games: ['SDT'],
      }),
      named('TextEditor_Primary_Language_ER', 'textLanguages', {
        title: 'PREF_TextEditor_Primary_Language',
        games: ['ER'],
      }),
      named('TextEditor_Primary_Language_AC6', 'textLanguages', {
        title: 'PREF_TextEditor_Primary_Language',
        games: ['AC6'],
      }),
      named('TextEditor_Primary_Language_NR', 'textLanguages', {
        title: 'PREF_TextEditor_Primary_Language',
        games: ['NR'],
      }),
      named('TextEditor_Primary_Language_DB', 'textLanguages', {
        title: 'PREF_TextEditor_Primary_Language',
        games: ['DB'],
      }),
      named('TextEditor_Primary_Language_DB_NT', 'textLanguages', {
        title: 'PREF_TextEditor_Primary_Language',
        games: ['DB_NT'],
      }),
      check('TextEditor_Include_Vanilla_Cache'),
    ],
  },
  {
    title: 'PREF_Category_TextEditor_Container_List',
    items: [
      check('TextEditor_Container_List_Display_Obsolete_Containers'),
      check('TextEditor_Container_List_Hide_Unused_Containers'),
      check('TextEditor_Container_List_Display_Community_Names'),
      check('TextEditor_Container_List_Display_Source_Path'),
    ],
  },
  {
    title: 'PREF_Category_TextEditor_Text_File_List',
    items: [check('TextEditor_Text_File_List_Display_ID'), check('TextEditor_Text_File_List_Display_Community_Names')],
  },
  {
    title: 'PREF_Category_TextEditor_Text_Entry_List',
    items: [
      check('TextEditor_Text_Entry_List_Display_Null_Text'),
      check('TextEditor_Text_Entry_List_Truncate_Name'),
      check('TextEditor_Text_Entry_List_Ignore_ID_Check'),
    ],
  },
  {
    title: 'PREF_Category_TextEditor_Text_Entries',
    items: [check('TextEditor_Text_Entry_Enable_Grouped_Entries'), check('TextEditor_Text_Entry_Allow_Duplicate_ID')],
  },
  {
    title: 'PREF_Category_TextEditor_Text_Export',
    items: [
      check('TextEditor_Text_Export_Include_Grouped_Entries'),
      check('TextEditor_Text_Export_Enable_Quick_Export'),
    ],
  },
  {
    title: 'PREF_Category_TextEditor_Language_Sync',
    items: [check('TextEditor_Language_Sync_Display_Primary_Only')],
  },
  {
    title: 'PREF_Category_TextEditor_Text_Clipboard',
    items: [check('TextEditor_Text_Clipboard_Include_ID'), check('TextEditor_Text_Clipboard_Escape_New_Lines')],
  },
]
