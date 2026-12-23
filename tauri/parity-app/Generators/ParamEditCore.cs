using Andre.Formats;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.ParamEditor;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.ParamEditCoreFixtures;

/// <summary>
/// A small project of Sekiro, and what the actions of the Param Editor make of its params. Each case begins with the project
/// as it was loaded. What the C# reads from its windows (the selection, the paste menu) is done here in the same way.
/// </summary>
public sealed class ParamEditCore : IFixtureGenerator
{
    public string Crate => "ed-param";

    private const string GameParam = "param/gameparam/gameparam.parambnd.dcx";
    private static readonly string[] Names = ["BehaviorParam", "AtkParam_Npc", "AtkParam_Pc", "Bullet"];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ParamEditCore).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        // The paramdefs are read from the working directory, the rest from beside the program
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= Microsoft.Extensions.Logging.LoggerFactory.Create(_ => { });

        var temp = Directory.CreateTempSubdirectory("ParamEditCore").FullName;
        try
        {
            foreach (var folder in new[] { "game", "project" })
            {
                var path = Path.Join(temp, folder, GameParam);
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.WriteAllBytes(path, Build(folder == "project"));
            }
            var files = new[] { "game", "project" }.ToDictionary(f => $"{f}/{GameParam}", f => Convert.ToBase64String(File.ReadAllBytes(Path.Join(temp, f, GameParam))));
            fixtures.Json("edit_core/actions.json", new { Files = files, Loaded = Dump(Open(temp)), Cases = Cases(temp).ToArray() });
        }
        finally
        {
            Directory.Delete(temp, true);
        }
        fixtures.Json("edit_core/groups.json", Groups());
        fixtures.Json("edit_core/integers.json", Integers());
    }

    private static byte[] Build(bool isProject)
    {
        var defs = Path.Join("Assets", "PARAM", "SDT", "Defs");
        var files = Names.Select((name, index) => new BinderFile(Binder.FileFlags.Flag1, index, $"N:/GAME/data/param/{name}.param",
            Table(name, PARAMDEF.XmlDeserialize(Path.Join(defs, name switch { "BehaviorParam" => "BehaviorParam.xml", "Bullet" => "BulletParam.xml", _ => "AtkParam.xml" }), true), isProject).Write())).ToList();
        return new BND4 { Files = files, Version = "13010000" }.Write(DCXType.DCX_DFLT_10000_44_9);
    }

    private static Param Table(string name, PARAMDEF def, bool isProject)
    {
        var param = new Param(def, false, ulong.MaxValue)
        {
            Format2D = Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | Param.FormatFlags1.OffsetParamType,
            Format2E = Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
            ParamdefFormatVersion = 203
        };
        int[] ids = name == "AtkParam_Pc" ? [100, 101, 105, 105, 200, 1000] : [100, 100, 101, 200, 300, 301, 500, 2147483000];
        // Another order, a new row, and one is gone
        if (isProject)
            ids = name == "AtkParam_Pc" ? [100, 101, 105, 105, 200, 1000] : [500, 100, 100, 100, 101, 200, 300, 450, 2147483000];
        foreach (var id in ids)
        {
            var occurrence = param.Rows.Count(r => r.ID == id);
            var row = new Param.Row(id, id == 200 ? null : $"{name} {id} {occurrence}", param);
            var bytes = new byte[param.RowSize];
            new Random(id + occurrence * 7 + name.Length).NextBytes(bytes);
            if (isProject && id is 101 or 300)
                bytes[^1] ^= 0x10;
            row.SetRawData(bytes);
            foreach (var cell in row.Cells.Where(c => References.Contains(c.Def.InternalName)))
                cell.Value = occurrence == 1 ? -1 : id is 200 ? int.MaxValue - 5 : id + 7000;
            param.AddRow(row);
        }
        return param;
    }

    private static readonly HashSet<string> References = ["refId", "atkId_Bullet", "HitBulletID", "spEffectId0", "spEffectId1", "spEffectId2", "intervalCreateBulletId"];

    private static ProjectEntry Open(string temp)
    {
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor
            {
                ProjectName = "Test", ProjectType = ProjectType.SDT, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game")
            }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Handler = new ProjectEditorHandler(entry);
        var data = entry.Handler.ParamData = new ParamData(entry);
        data.SetupParamDefs().Wait();
        // SetupParamMeta finds the names of the files only with backslashes
        foreach (var (file, def) in data.ParamDefsByFilename)
        {
            var path = Path.Join("Assets", "PARAM", "SDT", "Param Meta", Path.GetFileName(file));
            var meta = new ParamMeta(data);
            if (File.Exists(path))
                meta.XmlDeserialize(path, def);
            data.ParamMeta.TryAdd(def, meta);
        }
        data.SetupParamCommutativityGroups().Wait();
        data.PrimaryBank = new("Primary", entry, entry.VFS.FS);
        data.VanillaBank = new("Vanilla", entry, entry.VFS.VanillaFS);
        data.PrimaryBank.Load().Wait();
        data.VanillaBank.Load().Wait();
        return entry;
    }

    /// <summary>The editor, without its windows.</summary>
    private static ParamEditorScreen Screen(ProjectEntry project)
    {
        var screen = (ParamEditorScreen)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorScreen));
        screen.Project = project;
        screen.ActionManager = new ActionManager();
        screen.ViewHandler = (ParamViewHandler)RuntimeHelpers.GetUninitializedObject(typeof(ParamViewHandler));
        screen.ViewHandler.Project = project;
        screen.ViewHandler.ParamEditorViews = [];
        return screen;
    }

    private static Dictionary<string, object> Dump(ProjectEntry entry) => entry.Handler.ParamData.PrimaryBank.Params.OrderBy(p => p.Key, StringComparer.Ordinal).ToDictionary(p => p.Key, p => Dump(p.Value));

    private static object Dump(Param param) => new
    {
        Rows = param.Rows.Select(r => $"{r.ID}:{r.Name ?? "-"}").ToArray(),
        Data = param.Rows.Select(r => Hash(r.GetRawData())).ToArray()
    };

    private static string Hash(IEnumerable<byte> data) => data.Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    private sealed record Case(string Kind, string Param, int[] Rows)
    {
        public int Offset;
        public int Amount = 1;
        public string[] References = [];
        public string Target;
        public bool Replace;
        public int Before;
    }

    private static IEnumerable<object> Cases(string temp)
    {
        int[][] selections = [[1], [0], [8], [5], [3, 1], [4, 5, 6], [7, 2, 0]];
        string[][] references = [[], ["Attack"], ["Behavior", "SpEffect"], ["Attack", "Bullet", "Behavior", "SpEffect", "Source"]];
        var cases = new List<Case>();
        foreach (var param in new[] { "BehaviorParam", "AtkParam_Npc", "Bullet" })
        {
            foreach (var (rows, index) in selections.Select((s, i) => (s, i)))
                foreach (var (offset, amount) in new[] { (1, 1), (1, 3), (100, 2), (0, 1), (0, 2), (-5, 2) })
                    if (!(rows.Contains(8) && offset != 0 && offset * amount > 600))
                        cases.Add(new("Duplicate", param, rows) { Offset = offset, Amount = amount, References = references[(index + amount) % 4] });
            foreach (var rows in selections)
            {
                cases.Add(new("Delete", param, rows));
                cases.Add(new("ResetRows", param, rows));
                foreach (var offset in new[] { 0, 1, 50, -50 })
                    cases.Add(new("Paste", param, rows) { Offset = offset });
                cases.Add(new("PasteAfter", param, rows) { Before = 2 });
                foreach (var before in new[] { 0, 4, 9 })
                    cases.Add(new("Move", param, rows) { Before = before });
            }
            cases.Add(new("Sort", param, []));
            cases.Add(new("ResetParam", param, []));
        }
        foreach (var rows in selections)
            foreach (var replace in new[] { true, false })
                foreach (var offset in new[] { 0, 4 })
                    cases.Add(new("DuplicateTo", "AtkParam_Npc", rows) { Target = "AtkParam_Pc", Replace = replace, Offset = offset });

        foreach (var one in cases)
        {
            var entry = Open(temp);
            var screen = Screen(entry);
            var before = System.Text.Json.JsonSerializer.Serialize(Dump(entry));
            Run(one, screen);
            var param = one.Target ?? one.Param;
            yield return new { one.Kind, one.Param, one.Rows, one.Offset, one.Amount, one.References, one.Target, one.Replace, one.Before, After = Dump(entry.Handler.ParamData.PrimaryBank.Params[param]) };
            while (screen.ActionManager.CanUndo())
                screen.ActionManager.UndoAction();
            if (System.Text.Json.JsonSerializer.Serialize(Dump(entry)) != before)
                throw new Exception($"{one} wasn't undone");
        }
    }

    private static void Run(Case one, ParamEditorScreen screen)
    {
        var data = screen.Project.Handler.ParamData;
        var settings = CFG.Current.ParamEditor;
        var param = data.PrimaryBank.Params[one.Param];
        var rows = one.Rows.Select(i => param.Rows[i]).ToList();
        var sorted = rows.OrderBy(param.IndexOfRow).ToList();
        switch (one.Kind)
        {
            case "Duplicate":
                settings.Param_Toolbar_Duplicate_Offset = one.Offset;
                settings.Param_Toolbar_Duplicate_Amount = one.Amount;
                settings.Param_Toolbar_Duplicate_AffectAttackField = one.References.Contains("Attack");
                settings.Param_Toolbar_Duplicate_AffectBulletField = one.References.Contains("Bullet");
                settings.Param_Toolbar_Duplicate_AffectBehaviorField = one.References.Contains("Behavior");
                settings.Param_Toolbar_Duplicate_AffectSpEffectField = one.References.Contains("SpEffect");
                settings.Param_Toolbar_Duplicate_AffectSourceField = one.References.Contains("Source");
                ParamRowDuplicate.DuplicateRows(screen, param, rows);
                break;
            case "DuplicateTo":
                var target = data.PrimaryBank.Params[one.Target];
                screen.ActionManager.ExecuteAction(new AddParamsAction(screen, target, "legacystring",
                    rows.Select(r => new Param.Row(r, target)).ToList(), false, one.Replace, -1, one.Offset, false));
                break;
            case "Delete":
                screen.ActionManager.ExecuteAction(new DeleteParamsAction(screen, param, sorted));
                break;
            case "ResetRows":
                ParamRowOperations.SetRowToDefault(screen, one.Param, rows);
                break;
            case "Paste":
                screen.ActionManager.ExecuteAction(new AddParamsAction(screen, param, "legacystring",
                    sorted.Select(r => new Param.Row(r) { ID = r.ID + one.Offset }).ToList(), false, false));
                break;
            case "PasteAfter":
                var used = param.Rows.Select(r => r.ID).ToHashSet();
                var next = param.Rows[one.Before].ID;
                var pasted = new List<Param.Row>();
                foreach (var row in sorted)
                {
                    do next++; while (used.Contains(next));
                    used.Add(next);
                    pasted.Add(new Param.Row(row) { ID = next });
                }
                pasted.Reverse();
                screen.ActionManager.ExecuteAction(new AddParamsAction(screen, param, "legacystring", pasted, false, false, one.Before + 1));
                break;
            case "Move":
                if (ReorderRowAction.WouldChangeOrder(param, sorted, one.Before))
                    screen.ActionManager.ExecuteAction(new ReorderRowAction(param, sorted, one.Before));
                break;
            case "Sort":
                screen.ActionManager.ExecuteAction(new ReorderRowAction(param, param.Rows.OrderBy(r => r.ID).ToList(), true));
                break;
            case "ResetParam":
                screen.ActionManager.ExecuteAction(ResetParamToVanillaAction.Create(screen, param, data.VanillaBank.Params[one.Param]));
                break;
        }
    }

    private static object Groups()
    {
        var def = PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", "SDT", "Defs", "BehaviorParam.xml"), true);
        int[][] lists = [[], [0], [0, 0, 1], [0, 0, 0, 5, 5, 7], [1, 1, 3], [5, 0, 0, 2, 5, 5, 1], [-3, -3, 0, 0, 4]];
        return lists.Select(ids =>
        {
            Param Make()
            {
                var param = new Param(def, false, ulong.MaxValue);
                foreach (var id in ids)
                    param.AddRow(new Param.Row(id, "", param));
                return param;
            }
            var param = Make();
            var places = new[] { -4, -3, 0, 1, 2, 5, 9 }.SelectMany(id => Enumerable.Range(0, 5).Select(index =>
            {
                var changed = Make();
                var row = new Param.Row(id, "new", changed);
                ParamRowGroups.InsertRowAtPosition(changed, row, id, index);
                return new { Id = id, Index = index, Found = ParamRowGroups.FindRowAtPosition(param, id, index) is { } found ? param.IndexOfRow(found) : -1, Insert = changed.IndexOfRow(row) };
            })).ToArray();
            return new
            {
                Ids = ids,
                Groups = ParamRowGroups.Build(param).Select(g => new { Id = g.Key, Rows = g.Value.Select(param.IndexOfRow).ToArray() }).ToArray(),
                Places = places
            };
        }).ToArray();
    }

    /// <summary>What a field makes of a text (ParamFieldInput.IntegerInput, which needs a window), with and without the setting to clamp.</summary>
    private static object Integers()
    {
        string[] texts = ["0", "1", "3", "4", "-1", "+5", " 7 ", "007", "127", "128", "255", "256", "-128", "-129", "32767", "32768", "65535", "65536", "2147483647",
            "2147483648", "-2147483648", "-2147483649", "4294967295", "4294967296", "99999999999999999999", "", " ", "-", "1.0", "1,000", "1e3", "0x10", "abc",
            "f", "f12", "f 12", "ff12", "f-3", "12f", "F12", "f99999999999"];
        (Type, int)[] types = [(typeof(sbyte), -1), (typeof(byte), -1), (typeof(short), -1), (typeof(ushort), -1), (typeof(int), -1), (typeof(uint), -1), (typeof(byte), 1), (typeof(byte), 2), (typeof(ushort), 9), (typeof(uint), 20)];
        var range = typeof(ParamFieldInput).GetMethod("GetIntegerRange", BindingFlags.NonPublic | BindingFlags.Static);
        return types.Select(t =>
        {
            var (min, max) = ((decimal, decimal))range.MakeGenericMethod(t.Item1).Invoke(null, [t.Item2]);
            string Parse(string text, bool clamp)
            {
                if (ParamUtils.IsFxrString(text))
                    text = ParamUtils.GetFxrId(text);
                if (!decimal.TryParse(text, NumberStyles.Integer, CultureInfo.InvariantCulture, out var number))
                    return null;
                if (number < min || number > max)
                    return clamp ? Math.Clamp(number, min, max).ToString() : null;
                return number.ToString();
            }
            return new { Type = t.Item1.Name, Bits = t.Item2, Min = min, Max = max, Values = texts.Select(text => new[] { text, Parse(text, false), Parse(text, true) }).ToArray() };
        }).ToArray();
    }
}
