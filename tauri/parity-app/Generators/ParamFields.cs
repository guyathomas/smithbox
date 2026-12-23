using Andre.Formats;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.ParamEditor;
using System.Reflection;

namespace Smithbox.Parity.ParamFieldsFixtures;

/// <summary>
/// What the field list shows for one row of a param of each game. ParamFieldWindow draws while it decides, so the order, the
/// groups and the chances are copied from it here, without the drawing; everything else is asked of the program.
/// </summary>
public sealed class ParamFields : IFixtureGenerator
{
    public string Crate => "ed-param";

    private sealed record Case(string Name, ProjectType Game, string File, ulong Version, Dictionary<string, object> Settings);

    private static IEnumerable<Case> Cases()
    {
        yield return new("des", ProjectType.DES, "ItemLotParam", 0, []);
        yield return new("ds1", ProjectType.DS1, "ItemLotParam", 0, new() { ["ParamEditor_FieldNameMode"] = ParamFieldNameMode.Community });
        yield return new("ds1r", ProjectType.DS1R, "LightBank", 0, []);
        yield return new("ds2", ProjectType.DS2, "ITEM_LOT_PARAM2", 0, []);
        yield return new("ds2s", ProjectType.DS2S, "WEAPON_STATS_AFFECT_PARAM", 0, new() { ["ParamEditor_Field_List_Field_Layout_Display_Type"] = FieldLayoutMode.Collapsible });
        yield return new("ds2s_lot", ProjectType.DS2S, "ITEM_LOT_PARAM2", 0, new() { ["ParamEditor_Field_List_Field_Layout_Display_Type"] = FieldLayoutMode.Separator });
        yield return new("bb", ProjectType.BB, "EquipParamWeapon", 0, new() { ["ParamEditor_Field_List_Allow_Rearrangement"] = false });
        yield return new("ds3", ProjectType.DS3, "AtkParam", 0, new() { ["ParamEditor_Field_List_Display_Padding"] = false });
        yield return new("sdt", ProjectType.SDT, "ItemLotParam", 0, new() { ["ParamEditor_FieldNameMode"] = ParamFieldNameMode.Source_Community });
        yield return new("er", ProjectType.ER, "EquipParamWeapon", 11601000, new() { ["ParamEditor_Field_List_Unsorted_Field_Placement"] = FieldLayoutUnsortedPlacement.Top });
        yield return new("er_old", ProjectType.ER, "GraphicsConfig", 10100000, []);
        yield return new("er_flat", ProjectType.ER, "NpcParam", 10701000, new() { ["ParamEditor_Field_List_Enable_Field_Layouts"] = false, ["ParamEditor_FieldNameMode"] = ParamFieldNameMode.Source });
        yield return new("ac6", ProjectType.AC6, "NpcParam", 16000100, []);
        yield return new("nr", ProjectType.NR, "ItemLotParam", 10201000, []);
        yield return new("db_nt", ProjectType.DB_NT, "KeyRepeat", 0, []);
        yield return new("db", ProjectType.DB, "SeActivationRangeParam", 0, []);
    }

    public void Generate(Fixtures fixtures)
    {
        var root = typeof(ParamFields).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(Environment.CurrentDirectory, "Assets"));
        Startup.Current ??= new Startup();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        foreach (var one in Cases())
        {
            CFG.Current = new CFG();
            foreach (var (name, value) in one.Settings)
                typeof(ParamEditorSettings).GetField(name).SetValue(CFG.Current.ParamEditor, value);
            // Always, to compare the offsets
            CFG.Current.ParamEditor.ParamEditor_Field_List_Display_Offsets = true;
            fixtures.Json($"param_fields/{one.Name}.json", Run(one));
        }
        CFG.Current = new CFG();
    }

    private static object Run(Case one)
    {
        var folder = Directory.CreateTempSubdirectory("ParamFields").FullName;
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = one.Game, ProjectPath = folder, DataPath = folder }
        };
        var data = new ParamData(entry);
        data.SetupParamDefs().Wait();
        Task.WaitAll(data.SetupParamAnnotations(), data.SetupParamEnums(), data.SetupFieldLayouts());
        Directory.Delete(folder);

        var def = PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", one.Game.ToString(), "Defs", $"{one.File}.xml"), true);
        def = data.ParamDefs[def.ParamType];
        // SetupParamMeta looks for a backslash in the path
        var meta = new ParamMeta(data);
        meta.XmlDeserialize(Path.Join(AppContext.BaseDirectory, "Assets", "PARAM", one.Game.ToString(), "Param Meta", $"{one.File}.xml"), def);
        data.ParamMeta[def] = meta;
        var param = new Param(def, false, one.Version);
        var bytes = new byte[param.RowSize];
        new Random(one.File.Length).NextBytes(bytes);
        for (var i = 0; i < bytes.Length; i++)
            bytes[i] &= (byte)(i % 4 == 3 ? 0x41 : 0x0F);
        var row = new Param.Row(1, "row", param);
        row.SetRawData(bytes);
        param.AddRow(row);
        if (one.Name == "ds2s_lot")
            param["lotDropType"].SetValue(row, Convert.ChangeType(3, param["lotDropType"].GetValue(row).GetType()));

        return new
        {
            one.Game, def.ParamType, one.Version,
            Settings = one.Settings.ToDictionary(s => s.Key, s => s.Value is Enum ? (int)s.Value : s.Value),
            Data = Convert.ToHexString(row.GetRawData()),
            Shown = new Window(one.Game, data, def, row).Show()
        };
    }

    /// <summary>`# group`, `= chance` or `offset label: value`, with `[bool]` and the enum's name for the value</summary>
    private sealed class Window(ProjectType game, ParamData data, PARAMDEF def, Param.Row row)
    {
        private readonly ParamEditorSettings _settings = CFG.Current.ParamEditor;
        private readonly ParamMeta _meta = data.GetParamMeta(def);
        private readonly ParamAnnotationEntry _annotations = data.GetParamAnnotations(def.ParamType);
        private readonly List<string> _shown = [];

        public List<string> Show()
        {
            // DisplayFields
            List<string> fieldOrder = _meta is { AlternateOrder: not null } && _settings.ParamEditor_Field_List_Allow_Rearrangement
                ? [.. _meta.AlternateOrder] : [];
            foreach (var field in def.Fields)
            {
                if (!fieldOrder.Contains(field.InternalName))
                    fieldOrder.Add(field.InternalName);
            }
            var groups = _settings.ParamEditor_Field_List_Enable_Field_Layouts
                ? data.FieldLayouts.Entries.FirstOrDefault(e => e.Name == _meta.FieldLayout) : null;
            if (groups == null)
            {
                fieldOrder.ForEach(RenderField);
                return _shown;
            }
            if (groups.TotalChanceLot != null)
                Chance(groups.TotalChanceLot, true);
            var grouped = new HashSet<string>(groups.Groups.SelectMany(g => g.Fields));
            if (_settings.ParamEditor_Field_List_Unsorted_Field_Placement is FieldLayoutUnsortedPlacement.Top)
                Unsorted(fieldOrder, grouped);
            foreach (var layout in groups.Groups)
            {
                var fields = fieldOrder.Where(f => layout.Fields.Any(gf => gf == f)).ToList();
                if (fields.Count == 0)
                    continue;
                if (_settings.ParamEditor_Field_List_Field_Layout_Display_Type is not FieldLayoutMode.Separator)
                    _shown.Add($"# {layout.GetName()}");
                if (layout.ChanceLot != null)
                    Chance(layout.ChanceLot, false);
                fields.ForEach(RenderField);
            }
            if (_settings.ParamEditor_Field_List_Unsorted_Field_Placement is FieldLayoutUnsortedPlacement.Bottom)
                Unsorted(fieldOrder, grouped);
            return _shown;
        }

        private void Unsorted(List<string> fieldOrder, HashSet<string> grouped)
        {
            var names = fieldOrder.Where(f => data.GetParamFieldMeta(_meta, f) is not { IsPaddingField: true } && f != "-" && !grouped.Contains(f)).ToList();
            if (names.Count == 0)
                return;
            if (_settings.ParamEditor_Field_List_Field_Layout_Display_Type is not FieldLayoutMode.Separator)
                _shown.Add("# Unsorted");
            names.ForEach(RenderField);
        }

        private void Chance(ChanceLotEntry lot, bool isTotal)
        {
            float current = 0, total = 0;
            foreach (var field in row.Columns)
            {
                if (!float.TryParse($"{field.GetValue(row)}", out var value))
                    continue;
                if (field.Def.InternalName == lot.TargetField)
                    current = value;
                if (lot.ChanceSet.Contains(field.Def.InternalName))
                    total += value;
            }
            if (game is ProjectType.DS2 or ProjectType.DS2S && def.ParamType == "ITEM_LOT_PARAM2"
                && $"{row.Columns.First(e => e.Def.InternalName == "lotDropType").GetValue(row)}" == "3")
                _shown.Add("= This lot always occurs.");
            else if ((isTotal ? total : current) == 0)
                _shown.Add("= This lot never occurs.");
            else
                _shown.Add($"= This lot has a {(isTotal ? $"{Math.Min(total, 100)}" : $"{Math.Round((current / total) * 100, 2)}")}% chance to occur.");
        }

        private void RenderField(string name)
        {
            foreach (var column in row.Columns.Where(c => c.Def.InternalName == name))
            {
                var meta = data.GetParamFieldMeta(_meta, column.Def);
                var context = new FieldMetaContext(null, _meta, meta, data.GetFieldAnnotation(_annotations, name), def.ParamType, name);
                if (!_settings.ParamEditor_Field_List_Display_Padding && context.IsPadding)
                    continue;
                var other = context.FieldAnnotation?.Name;
                var label = string.IsNullOrWhiteSpace(other) ? name : _settings.ParamEditor_FieldNameMode switch
                {
                    ParamFieldNameMode.Community => other,
                    ParamFieldNameMode.Source_Community => $"{name} ({other})",
                    ParamFieldNameMode.Community_Source => $"{other} ({name})",
                    _ => name
                };
                var offset = typeof(ParamFieldWindow).GetMethod("OffsetTextOfColumn", BindingFlags.NonPublic | BindingFlags.Instance)
                    .Invoke(new ParamFieldWindow(null, null, null), [column]);
                var value = row[column].Value;
                var text = value is byte[] array ? ParamUtils.Dummy8Write(array) : value.ToString();
                if (context.IsBool)
                    text += " [bool]";
                else if (context.DisplayProjectEnum && data.Enums.List.FirstOrDefault(e => e.Key == meta.ProjectEnumType) is { } options)
                    text += $" [{options.Key}: {options.Options.FirstOrDefault(o => o.Key == value.ToString())?.GetName()}]";
                _shown.Add($"0x{offset} {label}: {text}");
            }
        }
    }
}
