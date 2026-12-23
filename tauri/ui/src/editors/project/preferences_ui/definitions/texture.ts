import { check, type Section } from './define'

export const texture: Section[] = [
  {
    title: 'PREF_Category_TextureViewer_File_List',
    items: [
      check('TextureViewer_File_List_Display_Character_Aliases'),
      check('TextureViewer_File_List_Display_Asset_Aliases'),
      check('TextureViewer_File_List_Display_Part_Aliases'),
      check('TextureViewer_File_List_Display_Low_Detail_Entries'),
    ],
  },
  {
    title: 'PREF_Category_TextureViewer_Texture_List',
    items: [check('TextureViewer_File_List_Display_Particle_Aliases')],
  },
]
