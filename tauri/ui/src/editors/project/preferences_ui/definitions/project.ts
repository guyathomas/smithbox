import { check, number, path, folder, type Section } from './define'

export const project: Section[] = [
  {
    title: 'PREF_Category_General',
    items: [
      check('Project_Enable_Auto_Load'),
      check('Project_Enable_Automatic_Auto_Load_Assignment'),
      check('Project_Enable_Backup_Saves'),
      check('Project_Check_Files_On_Save'),
      path('Project_Default_Mod_Directory', folder('DIALOG_Select_Project_Directory')),
      path('Project_Default_Data_Directory', folder('DIALOG_Select_Data_Directory')),
      check('Project_Scan_Directory_For_Additions'),
      check('Project_Scan_Directory_Strict_Mode'),
      check('Project_VFS_Prefer_Loose_Files'),
    ],
  },
  {
    title: 'PREF_Category_Automatic_Save',
    items: [
      check('Project_Enable_Automatic_Save'),
      number('Project_Automatic_Save_Interval', { min: 5, max: 3600 }),
      check('Project_Automatic_Save_Include_Map_Editor'),
      check('Project_Automatic_Save_Include_Param_Editor'),
      check('Project_Automatic_Save_Include_Text_Editor'),
      check('Project_Automatic_Save_Include_Gparam_Editor'),
      check('Project_Automatic_Save_Include_Material_Editor'),
    ],
  },
  {
    title: 'PREF_Category_ME3',
    items: [
      path('Project_ME3_Profile_Directory', folder('DIALOG_Select_Directory')),
      path('Project_ME3_Executable_Path', {
        pick: 'file',
        button: 'DIALOG_Select',
        title: 'DIALOG_Select',
        extensions: ['exe'],
      }),
    ],
  },
]
