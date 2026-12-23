using Andre.Formats;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using SoulsFormats.Util;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.ParamEditor;
using StudioCore.Interface;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.ParamFindersCompareFixtures;

/// <summary>
/// What the Data Finders, the Modified Filter and the comparison report of the C# give for a small Elden Ring project, its game
/// and another project.
/// </summary>
public sealed class ParamFindersCompare : IFixtureGenerator
{
    public string Crate => "ed-param";

    private static readonly string[] Params = ["GrassTypeParam", "EquipMtrlSetParam", "EquipParamAccessory", "SpEffectSetParam"];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ParamFindersCompare).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(b => { });
        LOC.Setup();
        LOC.Load();

        var temp = Directory.CreateTempSubdirectory("ParamFindersCompare").FullName;
        try
        {
            var files = new Dictionary<string, string>();
            foreach (var folder in new[] { "game", "project", "other" })
            {
                var bytes = Regulation(folder);
                Directory.CreateDirectory(Path.Join(temp, folder));
                File.WriteAllBytes(Path.Join(temp, folder, "regulation.bin"), bytes);
                files[$"{folder}/regulation.bin"] = Convert.ToBase64String(bytes);
            }
            var view = View(temp);
            fixtures.Json("finders_compare/files.json", files);
            fixtures.Json("finders_compare/versions.json", new { Old = Convert.ToBase64String(Gems(10501000)), New = Convert.ToBase64String(Gems(11601000)) });
            fixtures.Json("finders_compare/finds.json", Finds(view));
            fixtures.Json("finders_compare/filters.json", Filters(view));
            // Last, because it can rename the rows
            fixtures.Json("finders_compare/reports.json", Reports(view));
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private static ParamEditorView View(string temp)
    {
        ProjectEntry Entry(string folder)
        {
            var entry = new ProjectEntry
            {
                Descriptor = new ProjectDescriptor { ProjectName = folder, ProjectType = ProjectType.ER, ProjectPath = Path.Join(temp, folder), DataPath = Path.Join(temp, "game") }
            };
            entry.VFS = new ProjectVFS(entry);
            entry.VFS.Initialize();
            return entry;
        }
        var project = Entry("project");
        project.Handler = new ProjectEditorHandler(project);
        var data = project.Handler.ParamData = new ParamData(project);
        data.SetupParamDefs().Wait();
        // The META files are found by what is behind the last backslash, so only on Windows
        data.ParamDefsByFilename = data.ParamDefsByFilename.ToDictionary(d => d.Key.Replace('/', '\\'), d => d.Value);
        data.SetupParamMeta().Wait();
        data.SetupParamAnnotations().Wait();
        data.PrimaryBank = new("Primary", project, project.VFS.FS);
        data.VanillaBank = new("Vanilla", project, project.VFS.VanillaFS);
        data.AuxBanks["other"] = new("other", project, Entry("other").VFS.FS);
        foreach (var bank in new[] { data.PrimaryBank, data.VanillaBank, data.AuxBanks["other"] })
            bank.Load().Wait();
        data.RefreshAllParamDiffCaches(true);

        // The editor and the view would draw, so only the parts are made that the tools look at
        var view = (ParamEditorView)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorView));
        view.Project = project;
        view.Editor = (ParamEditorScreen)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorScreen));
        view.Editor.Project = project;
        view.Selection = new ParamSelection(null, project);
        view.MassEdit = (MassEdit)RuntimeHelpers.GetUninitializedObject(typeof(MassEdit));
        view.MassEdit.PSE = new(view);
        view.MassEdit.RSE = new(view);
        view.MassEdit.CSE = new(view);
        view.MassEdit.VSE = new(view);
        return view;
    }

    // ---- Data Finders ----

    private sealed record Found(object Search, string[] Targets, string[] Results);

    private static Found[] Finds(ParamEditorView view)
    {
        var results = new List<Found>();
        void Add(object search, IEnumerable<string> targets, IEnumerable<string> found) => results.Add(new(search, [.. targets], [.. found]));
        string Cells(params object[] cells) => string.Join("|", cells);

        foreach (var (text, exact, names, descriptions, targets) in FieldNames)
        {
            var finder = new FieldNameFinder(view, view.Project)
            {
                SearchText = text, MatchTextExactly = exact, IncludeCommunityNameInSearch = names, IncludeDescriptionInSearch = descriptions, TargetedParams = [.. targets]
            };
            finder.ConductSearch();
            Add(new { kind = "FieldNames", text, exact, communityNames = names, descriptions }, targets, finder.Results.Select(r => Cells(r.ParamName, r.FieldInternalName, r.FieldDisplayName)));
        }
        foreach (var (text, start, end, firstOnly, targets) in FieldValues)
        {
            var finder = new FieldValueFinder(view, view.Project)
            {
                SearchText = text ?? "", UseRangeMatchMode = text == null, RangeSearchText_Start = start, RangeSearchText_End = end, DisplayFirstMatchOnlyInResult = firstOnly, TargetedParams = [.. targets]
            };
            finder.ConductSearch();
            Add(new { kind = "FieldValues", text = text ?? "", range = text == null, start, end, firstOnly }, targets,
                finder.Results.Select(r => Cells(r.ParamName, r.RowID, r.RowName, r.FieldInternalName, r.FieldDisplayName, r.FieldValue)));
        }
        foreach (var (text, index, targets) in RowNames)
        {
            var finder = new RowNameFinder(view, view.Project) { SearchText = text, SearchIndex = index, TargetedParams = [.. targets] };
            finder.ConductSearch();
            Add(new { kind = "RowNames", text, index = index < 0 ? (int?)null : index }, targets, finder.Results.Select(r => Cells(r.ParamName, r.RowID, r.RowName)));
        }
        foreach (var (id, index, targets) in RowIds)
        {
            var finder = new RowIdFinder(view, view.Project) { SearchID = id, SearchIndex = index, TargetedParams = [.. targets] };
            finder.ConductSearch();
            Add(new { kind = "RowIds", id, index = index < 0 ? (int?)null : index }, targets, finder.Results.Select(r => Cells(r.ParamName, r.RowID)));
        }
        foreach (var text in ValueSets)
        {
            var finder = new ValueSetFinder(view, view.Project) { SearchText = text };
            finder.ConductSearch();
            Add(new { kind = "ValueSets", text }, [], finder.Results.Select(r => Cells(r.ParamName, r.FieldInternalName)));
        }
        foreach (var text in IdSets)
        {
            var finder = new IdSetFinder(view, view.Project) { SearchText = text };
            finder.ConductSearch();
            Add(new { kind = "IdSets", text }, [], finder.Results);
        }
        return [.. results];
    }

    private static readonly (string, bool, bool, bool, string[])[] FieldNames =
    [
        ("weight", false, false, false, []), ("weight", false, true, true, []), ("WEIGHT", false, false, false, []), ("weight", true, false, false, []), ("id", true, false, false, []),
        ("id", true, true, false, []), ("id", true, true, true, []), ("", false, false, false, []), ("", true, false, false, []), ("is drop", true, false, false, []), ("is drop", false, false, false, ["EquipParamAccessory"]),
        ("material cate", true, false, false, []), ("nt", true, false, false, []), ("effect the", true, false, true, []), ("sell price", false, true, false, []), ("e_i", false, false, false, []),
        ("e_i", true, false, false, []), ("model0Name", false, false, false, ["GrassTypeParam", "Nothing"]), ("weight", false, true, true, ["equipparamaccessory"]), ("shade1", true, false, false, []), ("nothing at-all", false, true, true, [])
    ];

    /// <summary>A text, or null for a range.</summary>
    private static readonly (string, string, string, bool, string[])[] FieldValues =
    [
        ("300", "", "", false, []), ("300", "", "", true, []), ("1", "", "", false, ["EquipParamAccessory"]), ("1", "", "", true, ["EquipParamAccessory"]), ("0.1", "", "", false, []), (" 300 ", "", "", false, []), ("300.0", "", "", false, []),
        ("-1", "", "", false, ["SpEffectSetParam", "EquipMtrlSetParam"]), ("-1.5", "", "", false, []), ("+300", "", "", false, []), ("1e10", "", "", false, []), ("NaN", "", "", false, []), ("grass_a", "", "", false, []),
        ("Grass_A", "", "", false, []), ("99999999999", "", "", false, []), ("x", "", "", false, []), ("", "", "", false, []), ("255", "", "", true, ["GrassTypeParam"]), (null, "100", "120", false, []), (null, "100", "120", true, []),
        (null, "120", "100", false, []), (null, "0.05", "0.5", false, ["EquipParamAccessory"]), (null, "-2", "-1", false, []), (null, "grass_a", "grass_b", false, []), (null, "250", "1000", false, []), (null, "a", "5", false, []),
        (null, "", "", false, []), (null, "-Infinity", "Infinity", true, ["EquipParamAccessory"])
    ];

    private static readonly (string, int, string[])[] RowNames =
    [
        ("Sword", -1, []), ("sword", -1, []), ("Sword Key", -1, []), ("", -1, []), ("Sword", 1, []), ("", 0, []), ("of", -1, ["EquipParamAccessory"]), ("鍵", -1, []), ("[Boss]", -1, []), ("ight", -1, []), ("Sword", -1, ["SpEffectSetParam"]),
        ("nobody", -1, []), ("Sword", 99, [])
    ];

    private static readonly (int, int, string[])[] RowIds = [(100, -1, []), (100, 1, []), (100, 0, ["EquipParamAccessory", "SpEffectSetParam"]), (-5, -1, []), (7, -1, []), (1000, -1, [])];

    private static readonly string[] ValueSets = ["100 200", "300", "1 0.1", "-1 100", "grass_a grass_b", "0 1 -1", "100 x", "200 200 100", "0.1"];

    private static readonly string[] IdSets = ["100 200", "100", "100 200 300 400", "1000", "100 7", "-5", "100 100"];

    // ---- Modified Filter ----

    private sealed record Filtered(string File, bool Active, Dictionary<string, int[]> Rows, int[] Totals);

    private static Filtered[] Filters(ParamEditorView view)
    {
        var bank = view.GetPrimaryBank();
        var path = Path.Join(view.Project.Descriptor.ProjectPath, ".smithbox", "Workflow", "Modified Filter", "Modified Filter.json");
        const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Instance;
        return [.. Rules.Select(rules =>
        {
            var filter = new ParamModifiedFilter(view, view.Project)
            {
                Store = new()
                {
                    Enabled = !rules.Off,
                    MatchMode = rules.All ? ModifiedFilterMatchMode.All : ModifiedFilterMatchMode.Any,
                    Rules = [.. rules.Of.Select(r => new ModifiedFilterRule { Enabled = !r.Off, ParamSelector = r.Params, RowSelector = r.Rows })]
                }
            };
            typeof(ParamModifiedFilter).GetMethod("RulesChanged", Hidden).Invoke(filter, null);
            var found = new Dictionary<string, int[]>();
            foreach (var (key, param) in bank.Params)
            {
                var rows = param.Rows.ToList();
                var matched = Enumerable.Range(0, rows.Count).Where(i => filter.RowMatches(key, rows[i])).ToArray();
                if (filter.ParamMatches(key) != matched.Length > 0)
                    throw new InvalidOperationException("A param matches without its rows");
                found[key] = matched;
            }
            return new Filtered(File.ReadAllText(path), filter.IsActive, found, (int[])typeof(ParamModifiedFilter).GetMethod("GetRuleTotals", Hidden).Invoke(filter, null));
        })];
    }

    private sealed record RuleSet(bool Off, bool All, params (bool Off, string Params, string Rows)[] Of);

    private static readonly RuleSet[] Rules =
    [
        new(false, false), new(false, false, (false, "", "")), new(true, false, (false, "", "")), new(false, false, (true, "", "")), new(false, false, (false, null, null)),
        new(false, false, (false, "EquipParamAccessory", "")), new(false, false, (false, " EquipParamAccessory ", "  id 100 ")), new(false, false, (false, "Equip.*", "prop weight .*")), new(false, false, (false, "equip.*", "")),
        new(false, false, (false, "EquipParamAccessory", "id 100"), (false, "EquipParamAccessory", "name .*Night.*")), new(false, true, (false, "EquipParamAccessory", "id 100"), (false, "EquipParamAccessory", "name .*Night.*")),
        new(false, true, (false, "Equip.*", ""), (true, "", "id 100"), (false, "", "!id 100")), new(false, true, (false, "EquipParamAccessory", ""), (false, "EquipMtrlSetParam", "")),
        new(false, false, (false, "param Equip.*", "modified && added")), new(false, false, (false, "modified", "prop nothing 1"), (false, "", "id 400")), new(false, false, (false, "Equip(", ""), (false, "", "id (")),
        new(false, false, (false, "", "modifiedfilter")), new(false, false, (false, "", "added"), (false, "", "conflicts"), (false, "", "vanillaprop weight 1")), new(false, false, (false, "", "name Sword's <Key> & \"鍵\" + `x`\\/")),
        new(false, false, (false, "EquipMtrlSetParam", "semijoin materialId01 EquipParamAccessory ID name .*Key.*")), new(false, false, (false, "!Equip.*", "")), new(false, false, (false, "auxparam other .*", ""))
    ];

    // ---- Comparison ----

    private sealed record Report(string Against, string[] Targets, bool OwnNames, string Text);

    private static Report[] Reports(ParamEditorView view)
    {
        var data = view.Project.Handler.ParamData;
        Report Make(string against, string[] targets, bool ownNames)
        {
            var tool = new ParamComparisonTool(view, view.Project)
            {
                // With the game the C# names the project itself
                TargetProject = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = against } },
                TargetProjectName = against,
                TargetedParams = [.. targets]
            };
            tool.GenerateReport();
            return new(against, targets, ownNames, tool.ReportText);
        }
        var reports = new List<Report>
        {
            Make("Vanilla", [], false), Make("other", [], false), Make("other", ["EquipMtrlSetParam", "SpEffectSetParam"], false), Make("Vanilla", ["GrassTypeParam", "Nothing"], false)
        };
        // As the option of the tool does, which doesn't wait for it
        if (!StudioCore.Editors.ParamEditor.RowNameHelper.ImportRowNamesTask(view.Project, data.PrimaryBank, "English").Result)
            throw new InvalidOperationException("No names were imported");
        reports.Add(Make("other", [], true));
        return [.. reports];
    }

    // ---- Params ----

    /// <summary>Three versions of the same params. Rows have what their ID and the folder say, so that some differ.</summary>
    private static byte[] Regulation(string folder) =>
        Regulation(11601000, Params.Where(name => folder != "other" || name != "SpEffectSetParam"), (param, name) => Add(param, name, folder));

    /// <summary>A param with fields that an old version doesn't have. A row of the new one differs only there. The C# ends the report about them with an error.</summary>
    private static byte[] Gems(ulong version) => Regulation(version, ["EquipParamGem"], (param, _) =>
    {
        var isNew = version > 11210015;
        AddRow(param, 100, "Quickstep", isNew ? [("sortId", 1), ("canMountWep_HandToHand", 1)] : [("sortId", 1)]);
        AddRow(param, 200, null, ("sortId", isNew ? 3 : 2));
    });

    private static byte[] Regulation(ulong version, IEnumerable<string> names, Action<Param, string> add)
    {
        var files = names.Select((name, index) =>
        {
            var def = PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", "ER", "Defs", $"{name}.xml"), true);
            var param = new Param(def, false, version)
            {
                Format2D = Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | Param.FormatFlags1.OffsetParamType,
                Format2E = Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
                ParamdefFormatVersion = 203
            };
            add(param, name);
            return new BinderFile(Binder.FileFlags.Flag1, index, $"N:/GAME/data/param/{name}.param", param.Write());
        }).ToList();
        var binder = new BND4 { Files = files, Version = $"{version}", Compression = DCXType.DCX_ZSTD };
        return SFUtil.EncryptERRegulation(binder, new byte[16]);
    }

    private static void AddRow(Param param, int id, string name, params (string Field, object Value)[] values)
    {
        var row = new Param.Row(id, name, param);
        foreach (var (field, value) in values)
        {
            var column = param[field];
            column.SetValue(row, value is byte[] ? value : Convert.ChangeType(value, column.ValueType, CultureInfo.InvariantCulture));
        }
        param.AddRow(row);
    }

    private static void Add(Param param, string name, string folder)
    {
        void Row(int id, string rowName, params (string Field, object Value)[] values) => AddRow(param, id, rowName, values);
        var (isProject, isOther) = (folder == "project", folder == "other");
        switch (name)
        {
            case "EquipParamAccessory":
                Row(100, "Sword", ("weight", 1), ("disableParamReserve2", new byte[] { 1, 2, 3 }), ("refId", 300), ("sellValue", isOther ? 7 : 5), ("isDrop", 1));
                Row(100, isProject ? "Sword of Night" : "Sword", ("weight", isProject ? 0.1 : 0.2), ("sellValue", -1));
                Row(200, null, ("weight", isProject ? -1.5 : isOther ? 0.25 : 1), ("refId", 300), ("sellValue", 1));
                Row(300, "[Boss] Key 鍵", ("weight", 0), ("disableParamReserve2", new byte[] { 0, 0, (byte)(isProject ? 9 : 1) }));
                if (isProject)
                    Row(400, "", ("weight", 1e-7), ("sellValue", 300), ("equipModelId", 300));
                Row(500, "sword (old)", ("weight", isOther ? 3 : -0.0f));
                if (!isProject)
                    Row(600, "Key", ("weight", 1e10));
                Row(1000, isProject ? "Mine" : "", ("weight", 0.5), ("sortId", isOther ? 1 : 2));
                if (isProject)
                    Row(1000, "Twice", ("weight", 0.5));
                Row(1010, null, ("weight", isProject ? float.NaN : 0.5f), ("basicPrice", isOther ? 0 : 1000));
                Row(-5, "10% up & <more>", ("weight", 0.5));
                break;
            case "EquipMtrlSetParam":
                Row(100, "first", ("materialId01", 100), ("itemNum01", 1), ("isDisableDispNum01", isProject ? 1 : 0), ("materialId02", 500));
                Row(200, isProject ? "second" : "2", ("materialId01", isProject ? 300 : 200), ("itemNum01", -1), ("materialId02", -1));
                Row(300, null, ("materialId01", 200), ("itemNum01", 100), ("materialId02", 77));
                Row(400, "Sword", ("materialId01", isOther ? 100 : isProject ? 1010 : 12345));
                break;
            case "GrassTypeParam":
                Row(1, "grass", ("model0Name", "grass_a"), ("flatTextureName", isProject ? "tex'1" : "tex"), ("baseDensity", 0.1), ("lodRange", 300));
                Row(2, null, ("model0Name", isOther ? "grass_c" : "grass_b"), ("billboardTextureName", "grass_a"), ("flatSlant", isProject ? -2 : 5), ("windCycle", 120));
                break;
            default:
                Row(100, "set", ("spEffectId1", 300), ("spEffectId2", isProject ? 100 : 101));
                Row(200, null, ("spEffectId1", 100));
                break;
        }
    }
}
