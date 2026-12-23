using Andre.Formats;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.ParamEditor;
using System.Collections;
using System.Globalization;
using System.IO.Compression;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;

namespace Smithbox.Parity.ParamUiTablesFixtures;

/// <summary>
/// What the table list of the Param Editor makes of a table param of Nightreign and of the file with the names of its groups.
/// Its window isn't drawn; the methods are called that its menus and keys lead to.
/// </summary>
public sealed class ParamUiTables : IFixtureGenerator
{
    public string Crate => "ed-param";

    private const string Name = "ItemTableParam";
    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance;

    /// <summary>A group in two places, one without weights, one without names, and an order that isn't that of the IDs.</summary>
    private static readonly (int Id, string Name, ushort Weight)[] Rows =
    [
        (100, "", 5), (100, "Sword", 15), (100, "Axe", 0), (101, "", 0), (101, "", 0), (300, "Far", 1), (200, "Low", 65535), (200, "", 1),
        (100, "Later", 20), (2147483000, "Last", 3)
    ];

    private static readonly (int Id, string Name)[] Names =
        [(150, "Unused"), (100, "Fire & \"Ice\" <'+`>\\/ 名前 \U0001F5E1 \t\u0001\u007f\u00a0\u2028"), (300, ""), (102, "Taken by nobody"), (200, "Second")];

    private sealed record Case(string Kind, int Group)
    {
        /// <summary>The new ID of a group.</summary>
        public int Id;
        public string Text;
        public int Offset;
        public int Amount = 1;
        public bool Allow;
        /// <summary>The selected rows, by index.</summary>
        public int[] Selected = [];
        /// <summary>Whether the param has names at all.</summary>
        public bool IsNamed = true;
    }

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ParamUiTables).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= Microsoft.Extensions.Logging.LoggerFactory.Create(_ => { });

        Packed(fixtures, "ui_tables/edits.json", new
        {
            Rows = Rows.Select(r => new { r.Id, r.Name, r.Weight }).ToArray(),
            Names = Names.Select(n => new { n.Id, n.Name }).ToArray(),
            Chances = Rows.Select(r => r.Id).Distinct().Select(id => new { Group = id, Rows = Chances(id) }).ToArray(),
            Cases = Cases().Select(Run).ToArray()
        });
        fixtures.Json("ui_tables/numbers.json", new { Offsets = Offsets(), Percents = Percents() });
    }

    /// <summary>A crate's fixtures stay under 2 MB, and these repeat themselves a lot.</summary>
    private static void Packed(Fixtures fixtures, string name, object value)
    {
        fixtures.Json(name, value);
        var path = Path.Join(fixtures.Directory, name);
        using var packed = new MemoryStream();
        using (var gzip = new GZipStream(packed, CompressionLevel.SmallestSize, true))
            gzip.Write(System.IO.File.ReadAllBytes(path));
        System.IO.File.Delete(path);
        fixtures.Bytes(name + ".gz", packed.ToArray());
    }

    private static IEnumerable<Case> Cases()
    {
        foreach (var group in new[] { 100, 101, 200, 300 })
        {
            foreach (var id in new[] { 100, 101, 102, 150, 199, -1 })
                yield return new("SetId", group) { Id = id };
            yield return new("SetId", group) { Id = 102, IsNamed = false };
            foreach (var text in new[] { "Second", "", "New name", " \"Quoted\" " })
                yield return new("Rename", group) { Text = text };
            yield return new("Rename", group) { Text = "First of all", IsNamed = false };
            yield return new("Delete", group);
            foreach (var (offset, amount) in new[] { (1, 1), (1, 3), (0, 1), (0, 2), (100, 1), (-1, 2), (1000, 3) })
                foreach (var allow in new[] { false, true })
                    yield return new("Duplicate", group) { Offset = offset, Amount = amount, Allow = allow };
        }
        foreach (var id in new[] { 0, -5, 100, 102, 250, 2147483000, int.MaxValue })
            yield return new("New", 100) { Id = id };
        foreach (var (group, selected) in new (int, int[])[] { (100, [1]), (100, [8, 0]), (100, [2, 1]), (101, [3, 4]), (300, [5]) })
            foreach (var amount in new[] { 1, 3 })
                yield return new("DuplicateRows", group) { Selected = selected, Offset = 7, Amount = amount };
    }

    private static object Run(Case one)
    {
        var (screen, view, param) = Open(one.IsNamed);
        var (table, settings) = (view.ParamTableWindow, CFG.Current.ParamEditor);
        settings.Param_Toolbar_Duplicate_Offset = one.Offset;
        settings.Param_Toolbar_Duplicate_Amount = one.Amount;
        settings.Param_TableGroupView_AllowDuplicateInject = one.Allow;
        var rows = param.Rows.ToArray();
        var before = Dump(table, param);
        table.UpdateTableGroupSelection(one.Group);
        switch (one.Kind)
        {
            case "SetId":
                table.ChangeGroupID(one.Group, one.Id);
                break;
            case "Rename":
                typeof(ParamTableWindow).GetMethod("ApplyNameChange", Hidden).Invoke(table, [one.Group, one.Text]);
                break;
            case "New":
                table.CreateNewGroup(one.Id);
                break;
            case "Delete":
                table.DeleteTableGroup();
                break;
            case "Duplicate":
                table.DuplicateTableGroup();
                break;
            case "DuplicateRows":
                foreach (var index in one.Selected)
                    view.Selection.AddRowToSelection(rows[index]);
                ParamRowDuplicate.ApplyDuplicate(view);
                break;
        }
        var steps = 0;
        var after = Dump(table, param);
        var (group, names) = (table.CurrentTableGroupID, File(table));
        for (; screen.ActionManager.CanUndo(); steps++)
            screen.ActionManager.UndoAction();
        if (!Dump(table, param).SequenceEqual(before))
            throw new Exception($"{one} wasn't undone");
        return new
        {
            one.Kind, one.Group, one.Id, one.Text, one.Offset, one.Amount, one.Allow, one.Selected, one.IsNamed,
            Steps = steps, Rows = string.Join("\n", after), NewGroup = group, GroupAfterUndo = table.CurrentTableGroupID,
            File = one.Kind is "SetId" or "Rename" ? names : null
        };
    }

    private static (ParamEditorScreen, ParamEditorView, Param) Open(bool isNamed)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = ProjectType.NR } };
        project.Handler = new ProjectEditorHandler(project);
        var data = project.Handler.ParamData = new ParamData(project);
        data.TableParamList = new() { Params = [Name] };
        data.TableGroupNames = new() { Groups = [] };
        if (isNamed)
            data.TableGroupNames.Groups.Add(new() { Param = Name, Entries = Names.Select(n => new TableGroupEntry { ID = n.Id, Name = n.Name }).ToList() });

        var param = new Param(PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", "NR", "Defs", $"{Name}.xml"), true), false, ulong.MaxValue);
        foreach (var (id, name, weight) in Rows)
        {
            var row = new Param.Row(id, name, param);
            row["chanceWeight"].Value.SetValue(weight);
            param.AddRow(row);
        }
        data.PrimaryBank = new("Primary", project, null) { _params = new() { [Name] = param } };
        data.VanillaBank = new("Vanilla", project, null) { _params = new() };

        // The editor, without its windows
        var screen = (ParamEditorScreen)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorScreen));
        screen.Project = project;
        screen.ActionManager = new ActionManager();
        var view = (ParamEditorView)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorView));
        (view.Editor, view.Project, view.Selection) = (screen, project, new(screen, project));
        view.ParamTableWindow = new(screen, project, view);
        screen.ViewHandler = (ParamViewHandler)RuntimeHelpers.GetUninitializedObject(typeof(ParamViewHandler));
        (screen.ViewHandler.Editor, screen.ViewHandler.Project, screen.ViewHandler.ParamEditorViews, screen.ViewHandler.ActiveView) = (screen, project, [view], view);
        view.Selection.SetActiveParam(Name);
        view.ParamTableWindow.UpdateTableSelection(Name);
        return (screen, view, param);
    }

    private static string[] Dump(ParamTableWindow table, Param param) =>
        param.Rows.Select(r => $"{r.ID}:{r.Name}:{r["chanceWeight"].Value.Value}").Concat(Entries(table)).ToArray();

    private static IEnumerable<string> Entries(ParamTableWindow table)
    {
        var group = table.Project.Handler.ParamData.TableGroupNames.Groups.FirstOrDefault();
        return group == null ? [] : group.Entries.Select(e => $"name {e.ID}:{e.Name}");
    }

    /// <summary>The file with the names, or null when the param has none.</summary>
    private static string File(ParamTableWindow table)
    {
        var folder = Directory.CreateTempSubdirectory("ParamUiTables").FullName;
        try
        {
            table.WriteTableGroupNames(folder);
            var file = Path.Join(folder, $"{Name}.json");
            return Path.Exists(file) ? Encoding.UTF8.GetString(System.IO.File.ReadAllBytes(file)) : null;
        }
        finally
        {
            Directory.Delete(folder, true);
        }
    }

    /// <summary>What the list of rows writes beside each row (DisplayTableEntryChance), with the weight and the total.</summary>
    private static string[] Chances(int group)
    {
        var (_, view, param) = Open(true);
        var table = view.ParamTableWindow;
        table.UpdateTableGroupSelection(group);
        var chances = (IDictionary)typeof(ParamTableWindow).GetField("RollChances", Hidden).GetValue(table);
        return param.Rows.Select(row =>
        {
            if (!chances.Contains(row))
                return "";
            var (weight, percent) = ((long, float))chances[row];
            return weight == 0 ? $"0% {weight} {table.TotalChance}" : $"{percent:F3}% {weight} {table.TotalChance}";
        }).ToArray();
    }

    /// <summary>The offset that is suggested when one is taken: the IDs, the first of which is the group, the offset, the amount and the free offset.</summary>
    private static object Offsets()
    {
        var find = typeof(ParamTableWindow).GetMethod("FindFreeDuplicateOffset", Hidden);
        int[][] lists = [[100], [100, 101, 102, 104], [100, 105, 110, 112, 120], [2147483646, 2147483647], [-3, -2, -1, 0, 1, 2, 3], [int.MinValue, 5]];
        return lists.SelectMany(ids => new[] { (0, 1), (1, 1), (1, 3), (5, 2), (-1, 1), (-1, 4), (3, 10) }.Select(o =>
            $"{string.Join(',', ids)} {o.Item1} {o.Item2} {find.Invoke(null, [ids.ToHashSet(), ids[0], o.Item1, o.Item2]) ?? "-"}")).ToArray();
    }

    /// <summary>The weight, the total and the percentage, also ones that end in the middle between two digits.</summary>
    private static object Percents()
    {
        (long, long)[] pairs = [(1, 1), (1, 3), (2, 3), (1, 1600), (3, 1600), (193, 1600), (5, 1600), (7, 1600), (1, 8), (1, 65536), (1, 200000), (1, 200001), (65535, 65536), (-1, 3), (3, -7),
            .. Enumerable.Range(1, 120).Select(i => ((long)(i * 2 + 1), 3200L))];
        return pairs.Select(p => $"{p.Item1} {p.Item2} {(float)p.Item1 / p.Item2 * 100:F3}").ToArray();
    }
}
