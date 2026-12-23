using Andre.Formats;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.ParamEditor;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;
using Patcher = StudioCore.Editors.ParamEditor.ParamDeltaPatcher;

namespace Smithbox.Parity.ParamDeltaPatcherFixtures;

/// <summary>
/// Many small params of Sekiro (vanilla.dcx) with random edits (mine.dcx, theirs.dcx): the patches for the edits of one, and
/// what they make of the game's params and of those with the other edits, with many combinations of the options. The odd
/// params are table params. To be small, the fixtures hold hashes of the patches and of the params.
/// </summary>
public sealed class ParamDeltaPatcher : IFixtureGenerator
{
    public string Crate => "ed-param";

    private const string GameParam = "param/gameparam/gameparam.parambnd.dcx";
    private const int Count = 48;
    private static readonly string[] Types = ["AiSoundParam", "BehaviorParam", "FarModelParam"];
    private static readonly string[] Texts = ["", "m10", "刀 \"<&+`'>", "ｱ\\", "0123456789abc"];

    private static string NameOf(int index) => $"Case{index:00}";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ParamDeltaPatcher).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        // The paramdefs are read from the working directory, the rest from beside the program
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= Microsoft.Extensions.Logging.LoggerFactory.Create(_ => { });

        var temp = Directory.CreateTempSubdirectory("ParamDeltaPatcher").FullName;
        try
        {
            string[] folders = ["vanilla", "mine", "theirs"];
            for (var i = 0; i < folders.Length; i++)
            {
                var path = Path.Join(temp, folders[i], GameParam);
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.WriteAllBytes(path, Build(i));
                fixtures.Bytes($"delta_patcher/{folders[i]}.dcx", File.ReadAllBytes(path));
            }
            var mine = Open(temp, "mine");
            var patches = Export(mine, out var hashes, out var sample);
            var odd = Odd(mine);
            fixtures.Bytes("delta_patcher/sample.json", Encoding.UTF8.GetBytes(Write(sample)));
            fixtures.Bytes("delta_patcher/odd.json", Encoding.UTF8.GetBytes(Write(odd)));
            fixtures.Json("delta_patcher/hashes.json", new
            {
                Exports = hashes,
                Imports = new[] { "vanilla", "theirs" }.ToDictionary(folder => folder, folder => Import(Open(temp, folder), patches)),
                Odd = new[] { "vanilla", "theirs" }.ToDictionary(folder => folder, folder => ImportOdd(Open(temp, folder), odd))
            });
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    #region Params
    private static byte[] Build(int version)
    {
        var defs = Types.Select(type => PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", "SDT", "Defs", $"{type}.xml"), true)).ToArray();
        var files = Enumerable.Range(0, Count).Select(index =>
        {
            var param = Table(index, defs[index % 3]);
            if (version > 0)
                Edit(param, new Random(index * 2 + version), index % 2 == 1);
            return new BinderFile(Binder.FileFlags.Flag1, index, $"N:/GAME/data/param/{NameOf(index)}.param", param.Write());
        }).ToList();
        return new BND4 { Files = files, Version = "13010000" }.Write(DCXType.DCX_DFLT_10000_44_9);
    }

    private static Param Table(int index, PARAMDEF def)
    {
        var param = new Param(def, false, ulong.MaxValue)
        {
            Format2D = Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | Param.FormatFlags1.OffsetParamType,
            Format2E = Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
            ParamdefFormatVersion = 203
        };
        var random = new Random(index);
        int[][] lists = [[0, 0, 1, 5, 10, 10, 10, 20], [1, 2, 3, 3, 7, 30], [0, 4, 4, 9], [10, 5, 5, 0, 0, 10, 40], [2, 2, 2, 6]];
        // The last one stays: C# compares repeated IDs behind it with the rows of the ID before
        foreach (var id in lists[random.Next(lists.Length)].Append(1000))
            param.AddRow(Fill(new Param.Row(id, random.Next(3) == 0 ? $"r{id}" : null, param), random));
        return param;
    }

    private static Param.Row Fill(Param.Row row, Random random)
    {
        foreach (var cell in row.Cells)
            Change(cell, random);
        return row;
    }

    private static void Change(Param.Cell cell, Random random)
    {
        cell.Value = cell.Value switch
        {
            sbyte => (sbyte)random.Next(-3, 4),
            byte => (byte)random.Next(3),
            int => random.Next(4) == 0 ? -1 : random.Next(4) * 1000,
            float => new[] { 0f, 0.1f, 1.5f, -0f, 1e20f }[random.Next(5)],
            byte[] bytes => bytes.Select((b, i) => (byte)(i < 2 ? random.Next(3) : 0)).ToArray(),
            string => Texts[random.Next(Texts.Length)],
            var value => value
        };
    }

    private static void Edit(Param param, Random random, bool isTable)
    {
        for (var i = random.Next(6); i > 0; i--)
        {
            var last = param.Rows.Count - 1;
            var row = param.Rows[random.Next(last)];
            switch (random.Next(8))
            {
                case 0 or 1 or 2:
                    var cells = row.Cells.ToArray();
                    Change(cells[random.Next(cells.Length)], random);
                    break;
                case 3 when last > 2:
                    param.RemoveRow(row);
                    break;
                case 4:
                    row.Name = $"new{random.Next(9)}";
                    break;
                case 5:
                    param.InsertRow(ParamRowGroups.GetSortedInsertIndex(param, 1), Fill(new Param.Row(random.Next(3), "added", param), random));
                    break;
                case 6:
                    var id = random.Next(40);
                    param.InsertRow(ParamRowGroups.GetSortedInsertIndex(param, id), Fill(new Param.Row(id, null, param), random));
                    break;
                case 7:
                    // Behind itself, as a duplicate in a table param
                    param.InsertRow(param.IndexOfRow(row) + (isTable ? 1 : 0), Fill(new Param.Row(row) { Name = "copy" }, random));
                    break;
            }
        }
    }
    #endregion

    #region Patches
    private static ProjectEntry Open(string temp, string project)
    {
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor
            {
                ProjectName = "Test", ProjectType = ProjectType.SDT, ProjectPath = Path.Join(temp, project), DataPath = Path.Join(temp, "vanilla")
            }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Handler = new ProjectEditorHandler(entry);
        var data = entry.Handler.ParamData = new ParamData(entry);
        data.SetupParamDefs().Wait();
        data.TableParamList = new TableParams { Params = Enumerable.Range(0, Count).Where(i => i % 2 == 1).Select(NameOf).ToList() };
        data.PrimaryBank = new("Primary", entry, entry.VFS.FS);
        data.VanillaBank = new("Vanilla", entry, entry.VFS.VanillaFS);
        data.PrimaryBank.Load().Wait();
        data.VanillaBank.Load().Wait();
        data.RefreshAllParamDiffCaches(false);
        return entry;
    }

    /// <summary>The tool, without its window.</summary>
    private static Patcher Tool(ProjectEntry project)
    {
        var screen = (ParamEditorScreen)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorScreen));
        screen.Project = project;
        screen.ViewHandler = (ParamViewHandler)RuntimeHelpers.GetUninitializedObject(typeof(ParamViewHandler));
        screen.ViewHandler.Project = project;
        screen.ViewHandler.ParamEditorViews = [];
        var view = (ParamEditorView)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorView));
        view.Editor = screen;
        view.Selection = new(screen, project);
        var tool = (Patcher)RuntimeHelpers.GetUninitializedObject(typeof(Patcher));
        tool.View = view;
        tool.Project = project;
        tool.Selection = new(tool);
        tool.ImportProgressModal = new("", tool);
        tool.ExportProgressModal = new("", tool);
        tool.Importer = new(tool);
        tool.Exporter = new(tool);
        return tool;
    }

    /// <summary>As the tool does. Its serializer isn't public.</summary>
    private static readonly JsonSerializerContext Json = (JsonSerializerContext)typeof(ParamDeltaPatch).Assembly.GetTypes().First(t => t.Name == "ParamEditorJsonSerializerContext")
        .GetProperty("Default", BindingFlags.Public | BindingFlags.Static).GetValue(null);

    private static string Write(ParamDeltaPatch patch) => JsonSerializer.Serialize(patch, typeof(ParamDeltaPatch), Json);

    /// <summary>The patches for each param: as it is exported now and, for a table param, as before groups existed.</summary>
    private static List<ParamDeltaPatch> Export(ProjectEntry entry, out object hashes, out ParamDeltaPatch sample)
    {
        var tool = Tool(entry);
        var settings = CFG.Current.ParamEditor;
        tool.Selection.ExportFileTag = "Täg & more";
        tool.Selection.CurrentParamMode = DeltaExportMode.All;
        ParamDeltaPatch Whole(DeltaSelectionMode rows, bool ignore)
        {
            tool.Selection.CurrentRowMode = rows;
            settings.ParamEditor_DeltaPatcher_Export_Ignore_Indexed_Rows = ignore;
            return tool.Exporter.BuildDeltaPatch();
        }
        var modified = Whole(DeltaSelectionMode.Modified, false);
        var all = Whole(DeltaSelectionMode.All, false);
        sample = Whole(DeltaSelectionMode.Modified, false);
        sample.Params = sample.Params.Take(8).ToList();

        var (primary, vanilla) = (entry.Handler.ParamData.PrimaryBank.Params, entry.Handler.ParamData.VanillaBank.Params);
        var older = primary.Where((_, i) => i % 2 == 1).Select(p => new ParamDelta { Name = p.Key, Rows = tool.Exporter.HandleRows(p.Value, vanilla[p.Key]) }).ToList();
        // Every second row
        var selected = primary.Select((p, i) =>
        {
            var rows = p.Value.Rows.Where((_, row) => row % 2 == 0).ToList();
            var delta = new ParamDelta { Name = p.Key };
            if (i % 2 == 1)
                delta.Groups = tool.Exporter.HandleGroups(p.Value, vanilla[p.Key], rows.Select(r => r.ID).ToHashSet());
            else
                delta.Rows = tool.Exporter.HandleSelectedRows(p.Value, rows);
            return delta;
        }).ToList();
        string[] Each(IEnumerable<ParamDelta> deltas) => deltas.Select(delta => Hash(Write(One(delta)))).ToArray();
        hashes = new
        {
            Modified = Hash(Write(modified)),
            ModifiedWithoutTables = Hash(Write(Whole(DeltaSelectionMode.Modified, true))),
            All = Hash(Write(all)),
            Params = Each(modified.Params),
            Selected = Each(selected),
            Older = Each(older)
        };
        return modified.Params.Concat(older).Select(One).ToList();
    }

    private static ParamDeltaPatch One(ParamDelta delta) => new() { ProjectType = ProjectType.SDT, Params = [delta] };

    private static ParamDeltaImportOptions Options(int bits) => new()
    {
        AddRows = (bits & 1) == 0, ModifyRows = (bits & 2) == 0, DeleteRows = (bits & 4) == 0, RestrictAdd = (bits & 8) != 0,
        RestrictModify = (bits & 16) != 0, AllowOverwrite = (bits & 32) == 0, Simple = (bits & 64) != 0
    };

    /// <summary>What an import makes of a param. It is taken back, so that the next one finds the same.</summary>
    private static string Run(Patcher tool, ParamDeltaPatch patch, int bits)
    {
        // A simple import adds the rows that the patch deletes. The Rust version doesn't
        if ((bits & 64) != 0)
            patch = One(new ParamDelta { Name = patch.Params[0].Name, Groups = patch.Params[0].Groups, Rows = patch.Params[0].Rows.Where(r => r.State != RowDeltaState.Deleted).ToList() });
        var param = tool.Project.Handler.ParamData.PrimaryBank.Params[patch.Params[0].Name];
        var before = Hash(Dump(param));
        var action = new ParamDeltaImportAction(tool.View.Editor, tool.Importer, patch, Options(bits));
        action.Execute();
        var after = Hash(Dump(param));
        action.Undo();
        if (Hash(Dump(param)) != before)
            throw new Exception($"{patch.Params[0].Name} wasn't undone");
        return after;
    }

    private static string[] Import(ProjectEntry entry, List<ParamDeltaPatch> patches)
    {
        var tool = Tool(entry);
        // The usual options, those of a merge, and others
        return patches.Select((patch, at) => string.Join(" ", Enumerable.Range(0, 12)
            .Select(i => Run(tool, patch, i switch { 0 => 32, 1 => 0, _ => (at * 37 + i * 11) % 128 })))).ToArray();
    }

    /// <summary>A name that isn't there is an empty one in the file.</summary>
    private static string Dump(Param param) => string.Join("\n", param.Rows.Select(r => $"{r.ID}:{r.Name}:{Convert.ToHexString(r.GetRawData())}"));

    private static string Hash(string text) =>
        ((uint)Encoding.UTF8.GetBytes(text).Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL)).ToString("x8");
    #endregion

    #region Odd patches
    /// <summary>What no export writes, but a file can hold: fields and rows that aren't there, texts that aren't values.</summary>
    private static ParamDeltaPatch Odd(ProjectEntry entry)
    {
        var patch = new ParamDeltaPatch { ProjectType = ProjectType.SDT, ParamVersion = 13010000 };
        var random = new Random(1);
        for (var index = 0; index < 12; index++)
        {
            var param = entry.Handler.ParamData.PrimaryBank.Params[NameOf(index)];
            var delta = new ParamDelta { Name = NameOf(index) };
            // Each place at most once, as C# fails when a row is overwritten twice
            var places = Enumerable.Range(0, 24).OrderBy(_ => random.Next()).Take(5).Select(i => (new[] { 0, 3, 5, 10, 50, -2 }[i / 4], i % 4 - (i == 7 ? 6 : 0))).ToList();
            foreach (var (id, place) in places)
                delta.Rows.Add(Row(param, id, place, random));
            if (random.Next(2) == 0)
                foreach (var id in new[] { 5, 0, 60 }.Take(random.Next(1, 4)))
                    delta.Groups.Add(new RowGroupDelta
                    {
                        ID = id, State = (RowDeltaState)new[] { 0, 1, 1, 2, 7 }[random.Next(5)],
                        Rows = Enumerable.Range(0, random.Next(4)).Select(i => Row(param, id, i, random)).ToList()
                    });
            patch.Params.Add(delta);
        }
        // Rows that are deleted and added again
        var again = entry.Handler.ParamData.PrimaryBank.Params[NameOf(14)];
        var rows = ParamRowGroups.BuildPositionMap(again).Keys.TakeLast(2).SelectMany(key => new[] { RowDeltaState.Deleted, RowDeltaState.Added }.Select(state =>
        {
            var row = Row(again, key.ID, key.Index, random);
            row.State = state;
            return row;
        }));
        patch.Params.Add(new ParamDelta { Name = NameOf(14), Rows = rows.ToList() });
        patch.Params.Add(new ParamDelta { Name = "Unknown", Rows = [new RowDelta { ID = 1 }] });
        return patch;
    }

    private static RowDelta Row(Param param, int id, int index, Random random)
    {
        string[] texts = ["1", " 7 ", "+2", "-3", "1.5", "300", "1,000", "", "abc", "1e2", "NaN", "0x10", "2147483648", "-0"];
        var columns = param.Columns.Where(c => c.Def.DisplayType != PARAMDEF.DefType.dummy8 || c.Def.ArrayLength == 1).ToList();
        var fields = Enumerable.Range(0, random.Next(4)).Select(_ => new FieldDelta
        {
            Field = random.Next(5) == 0 ? "unknown" : columns[random.Next(columns.Count)].Def.InternalName,
            Value = texts[random.Next(texts.Length)]
        });
        return new RowDelta
        {
            ID = id, Index = index, Name = new[] { null, "", " ", $"odd{id}" }[random.Next(4)], Fields = fields.ToList(),
            State = (RowDeltaState)new[] { 0, 0, 1, 1, 2, 7 }[random.Next(6)]
        };
    }

    private static string[] ImportOdd(ProjectEntry entry, ParamDeltaPatch patch)
    {
        var tool = Tool(entry);
        return patch.Params.SkipLast(1).Select(delta => string.Join(" ", Enumerable.Range(0, 32).Select(i => Run(tool, One(delta), i * 4)))).ToArray();
    }
    #endregion
}
