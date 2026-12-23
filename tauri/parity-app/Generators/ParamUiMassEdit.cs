using Andre.Formats;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using SoulsFormats.Util;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.ParamEditor;
using StudioCore.Interface;
using System.Globalization;
using System.IO.Compression;
using System.Reflection;
using System.Runtime.CompilerServices;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.ParamUiMassEditFixtures;

/// <summary>
/// What the planner of the structured mass edit finds and plans in a small Elden Ring project.
/// </summary>
public sealed class ParamUiMassEdit : IFixtureGenerator
{
    public string Crate => "ed-param";

    private const string Materials = "MaterialEx", Bones = "RuntimeBoneControlParam", Sets = "EquipMtrlSetParam";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ParamUiMassEdit).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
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

        var temp = Directory.CreateTempSubdirectory("ParamUiMassEdit").FullName;
        try
        {
            var files = new Dictionary<string, string>();
            foreach (var folder in new[] { "game", "project" })
            {
                var bytes = Regulation(folder == "project");
                Directory.CreateDirectory(Path.Join(temp, folder));
                File.WriteAllBytes(Path.Join(temp, folder, "regulation.bin"), bytes);
                files[$"{folder}/regulation.bin"] = Convert.ToBase64String(bytes);
            }
            Packed(fixtures, "ui_mass_edit/planner.json", Run(temp, files));
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    /// <summary>A crate's fixtures stay under 2 MB, and these repeat themselves a lot.</summary>
    private static void Packed(Fixtures fixtures, string name, object value)
    {
        fixtures.Json(name, value);
        var path = Path.Join(fixtures.Directory, name);
        using var packed = new MemoryStream();
        using (var gzip = new GZipStream(packed, CompressionLevel.SmallestSize, true))
            gzip.Write(File.ReadAllBytes(path));
        File.Delete(path);
        fixtures.Bytes(name + ".gz", packed.ToArray());
    }

    private static object Run(string temp, Dictionary<string, string> files)
    {
        var project = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor { ProjectName = "project", ProjectType = ProjectType.ER, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game") }
        };
        project.VFS = new ProjectVFS(project);
        project.VFS.Initialize();
        project.Handler = new ProjectEditorHandler(project);
        var data = project.Handler.ParamData = new ParamData(project);
        data.SetupParamDefs().Wait();
        data.SetupParamAnnotations().Wait();
        data.PrimaryBank = new("Primary", project, project.VFS.FS);
        data.VanillaBank = new("Vanilla", project, project.VFS.VanillaFS);
        data.PrimaryBank.Load().Wait();
        data.VanillaBank.Load().Wait();
        data.RefreshAllParamDiffCaches(true);

        // The view would draw, so only the parts are made that the planner looks at
        var view = (ParamEditorView)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorView));
        view.Project = project;
        view.MassEdit = (MassEdit)RuntimeHelpers.GetUninitializedObject(typeof(MassEdit));
        view.MassEdit.FieldOps = new MEValueOperation(view);

        var planner = new ParamStructuredMassEditPlanner(view);
        var bank = data.PrimaryBank;
        string Name(ParamMassEditMatch match) => $"{match.ParamKey}/{match.Param.IndexOfRow(match.Row)}";

        ParamMassEditFilter Everything() => new();
        List<ParamMassEditMatch> All(string[] names) => planner.Find(bank, names, null, Everything());

        return new
        {
            Files = files,
            Operators = Enum.GetValues<ParamMassEditFieldKind>().Select(k => new { Kind = $"{k}", Operators = string.Join(" ", ParamMassEditStep.GetOperators(k)) }),
            Complete = CompleteSteps().Select(s => new
            {
                Step = Written(s),
                Kinds = string.Join(" ", Enum.GetValues<ParamMassEditFieldKind>().Where(k => s.IsComplete(k)))
            }),
            Ids = IDs.Select(text => new { Text = text, Ranges = ParamStructuredMassEditPlanner.ParseIDs(text) is { } ranges ? string.Join(" ", ranges.Select(r => $"{r.Low}..{r.High}")) : null }),
            Fields = new[] { [Materials], new[] { Bones, Materials, Sets } }.Select(names => new
            {
                Params = names,
                OfParams = planner.GetFields(names.Select(n => bank.Params[n])).Select(Field),
                OfRows = planner.GetFields(All(names)).Select(Field)
            }).ToArray(),
            Finds = Filters().Select(entry =>
            {
                var problem = ParamStructuredMassEditPlanner.GetFilterProblem(entry.Filter);
                var limit = entry.Selected?.Select(index => bank.Params[entry.Params[0]].Rows[index]).ToHashSet();
                var found = problem == null ? planner.Find(bank, entry.Params, limit, entry.Filter) : [];
                return new { entry.Params, entry.Selected, Filter = Written(entry.Filter), Problem = problem, Found = string.Join(" ", found.Select(Name)) };
            }).ToArray(),
            Plans = Plans().Select(entry =>
            {
                var plan = planner.Plan(All(entry.Params), entry.Steps);
                return new
                {
                    entry.Params,
                    Steps = entry.Steps.Select(Written),
                    Changes = plan.Changes.Select(c => $"{Name(c.Match)} {c.Field}: {c.OldText} -> {c.NewText}"),
                    Skips = plan.Skips.GroupBy(s => s.Reason).Select(g => new { Reason = g.Key, Rows = string.Join(" ", g.Select(s => Name(s.Match))) }),
                    plan.RowCount,
                    plan.ParamCount,
                    plan.Unchanged
                };
            }).ToArray(),
            Labels = All([Bones, Sets, Materials]).Select(m => m.Label)
        };
    }

    private static string Field(ParamMassEditFieldInfo f) => string.Join("\t", f.Field, f.DisplayName, f.Kind, f.ValueType.Name, f.Count);

    private static string Written(ParamMassEditStep s) => string.Join("\t", s.Field, s.Operator, s.Value, s.Value2);

    private static object Written(ParamMassEditFilter f) => new
    {
        f.IDs,
        f.Name,
        f.ExactName,
        f.ModifiedOnly,
        Conditions = f.Conditions.Select(c => string.Join("\t", c.Field, c.Comparison, c.Value, c.Value2))
    };

    private static readonly string[] IDs =
    [
        "", "  ", "10", " 10 , 20 ", "10,,20", "10, 20, 100-199", "100..199", "199 - 100", "-5", "-5--1", "-5 .. -1", "5--1", "+5", "1 0", "10-", "-", "10-20-30", "a", "10, a", "3000000000", "1-3000000000", "1.5", "0x10", "1...3",
        ","
    ];

    private static IEnumerable<ParamMassEditStep> CompleteSteps() =>
        from op in Enum.GetValues<ParamMassEditOperator>()
        from field in new[] { null, "ID" }
        from values in new[] { ("", ""), (" ", " "), ("1", ""), ("", "1"), ("1", "2") }
        select new ParamMassEditStep(field ?? "", op, values.Item1, values.Item2);

    private static IEnumerable<(string[] Params, int[] Selected, ParamMassEditFilter Filter)> Filters()
    {
        string[] all = [Bones, Sets, Materials];
        ParamMassEditFilter With(params ParamMassEditCondition[] conditions) => new() { Conditions = [.. conditions] };
        ParamMassEditFilter One(string field, ParamMassEditComparison comparison, string value, string value2 = "") => With(new ParamMassEditCondition(field, comparison, value, value2));
        const ParamMassEditComparison Equal = ParamMassEditComparison.Equals, Not = ParamMassEditComparison.NotEquals, Contains = ParamMassEditComparison.Contains,
            AtLeast = ParamMassEditComparison.AtLeast, AtMost = ParamMassEditComparison.AtMost, Between = ParamMassEditComparison.Between;

        yield return (all, null, new());
        yield return (["Nothing", Sets], null, new());
        yield return ([Sets], [2, 0], new());
        yield return ([Sets], [], new());
        yield return (all, null, new() { IDs = "100, 300-350" });
        yield return (all, null, new() { IDs = "x" });
        yield return (all, null, new() { Name = "SECOND" });
        yield return (all, null, new() { Name = " second ", ExactName = true });
        yield return (all, null, new() { Name = "é" });
        // Both small sigmas are the same, but not a long s and an s, a dotless i and an i, or the Kelvin sign and a k
        foreach (var name in new[] { "ΟΔΌΣ", "οδόσ", "k", "\u212a", "s", "\u017f", "i", "\u0131" })
            yield return (all, null, new() { Name = name });
        yield return (all, null, new() { ModifiedOnly = true });
        yield return (all, null, new() { ModifiedOnly = true, IDs = "200", Name = "s" });
        foreach (var (field, comparison, value) in new[]
        {
            ("materialId01", Equal, "300"), ("materialId01", Equal, " 300.0 "), ("materialId01", Equal, "3e2"), ("materialId01", Equal, "x"), ("materialId01", Equal, ""), ("materialId01", Not, "300"), ("materialId01", Contains, "00"),
            ("materialId01", Equal, "1,000"), ("nothing", Not, "1"), (" materialId01 ", Equal, "300"), ("", Equal, "300"), ("MATERIALID01", Equal, "300"), ("materialParamValue0", Equal, "0.1"), ("materialParamValue0", Contains, "0.1"),
            ("materialParamValue0", AtLeast, "0.5"), ("materialParamValue0", AtMost, "0"), ("materialParamValue0", AtLeast, "-Infinity"), ("materialParamValue0", AtMost, "one"), ("materialParamValue0", AtLeast, ""), ("materialParamValue0", Not, "NaN"),
            ("paramName", Equal, "wood"), ("paramName", Contains, "O"), ("paramName", AtLeast, "1"), ("paramName", Not, ""), ("ID", AtLeast, "300"), ("ID", Contains, "0"), ("Name", Equal, ""), ("Name", Contains, "Sec"), ("Name", Equal, "FIRST"),
            ("pad", Equal, "[0|0|0|0|0|0|0|0]"), ("pad", Contains, "7"), ("pad", AtLeast, "0"), ("isDisableDispNum01", Equal, "1"), ("applyBone", Contains, "spine")
        })
            yield return (all, null, One(field, comparison, value));
        foreach (var (low, high) in new[] { ("100", "300"), ("300", "100"), ("100", ""), ("", "100"), ("a", "b"), ("-1e3", "150.5") })
            yield return (all, null, One("materialId01", Between, low, high));
        yield return ([Sets], null, With(new("materialId01", AtLeast, "150", ""), new("Name", Contains, "e", ""), new("", Between, "", "")));
        yield return (all, null, With(new("ID", AtLeast, "150", ""), new("materialId", Contains, "", "")));
    }

    private static IEnumerable<(string[] Params, ParamMassEditStep[] Steps)> Plans()
    {
        const ParamMassEditOperator Set = ParamMassEditOperator.Set, Add = ParamMassEditOperator.Add, Copy = ParamMassEditOperator.CopyField, Round = ParamMassEditOperator.Round,
            Random = ParamMassEditOperator.SetRandom, RandomInteger = ParamMassEditOperator.SetRandomInteger, Prefix = ParamMassEditOperator.Prefix, Suffix = ParamMassEditOperator.Suffix,
            Replace = ParamMassEditOperator.Replace, Multiply = ParamMassEditOperator.MultiplyBy, Divide = ParamMassEditOperator.DivideBy;
        string[] all = [Bones, Sets, Materials];
        static ParamMassEditStep Step(string field, ParamMassEditOperator op, string value = "", string value2 = "") => new(field, op, value, value2);

        yield return (all, []);
        // Every operator on a value of each kind
        var numbers = new[] { ("materialId01", Sets), ("itemNum01", Sets), ("isDisableDispNum01", Sets), ("materialParamValue0", Materials), ("ctrlType", Bones), ("ID", Bones) };
        foreach (var (field, param) in numbers)
        {
            foreach (var op in ParamMassEditStep.GetOperators(ParamMassEditFieldKind.Number).Except([Random, RandomInteger, Copy]))
                yield return ([param], [Step(field, op, " 1.5 ")]);
            yield return ([param], [Step(field, Add, "300")]);
            yield return ([param], [Step(field, Set, "x")]);
        }
        foreach (var (field, param) in new[] { ("Name", Sets), ("paramName", Materials), ("applyBone", Bones) })
        {
            foreach (var op in new[] { Set, Prefix, Suffix })
                yield return ([param], [Step(field, op, " e ")]);
            yield return ([param], [Step(field, Replace, "o", "00")]);
            yield return ([param], [Step(field, Set)]);
            yield return ([param], [Step(field, Multiply, "2")]);
        }
        yield return ([Materials], [Step("pad", Set, "[1|2|3|4|5|6|7|8]")]);
        yield return ([Materials], [Step("pad", Set, "[1]")]);
        yield return ([Materials], [Step("materialParamValue0", Round, "")]);
        yield return ([Materials], [Step("materialParamValue0", Round, "1")]);
        yield return ([Materials], [Step("materialParamValue0", Suffix, "5")]);
        yield return ([Sets], [Step("materialId01", Divide, "0")]);
        // More than the one bit of the field holds
        yield return ([Sets], [Step("isDisableDispNum01", Set, "2")]);
        yield return ([Sets], [Step("isDisableDispNum01", Copy, "itemNum01")]);
        // One random number is left when both ends are the same
        yield return ([Materials], [Step("materialParamValue0", Random, "0.25", " 0.25")]);
        yield return ([Sets], [Step("materialId01", RandomInteger, "7", "7.9")]);
        yield return ([Sets], [Step("materialId01", Random, "7", "x")]);
        yield return ([Sets], [Step("materialId01", RandomInteger, "", "")]);
        // Copies
        yield return ([Sets], [Step("materialId02", Copy, " materialId01 ")]);
        yield return ([Sets], [Step("Name", Copy, "ID")]);
        yield return ([Sets], [Step("itemNum01", Copy, "Name")]);
        yield return (all, [Step("ID", Copy, "materialId01")]);
        yield return (all, [Step("materialId01", Copy, "chrId"), Step("Name", Copy, "paramName")]);
        // Steps see what the ones before did
        yield return ([Sets], [Step("materialId01", Add, "1"), Step("materialId01", Multiply, "2"), Step("materialId02", Copy, "materialId01"), Step("materialId01", Set, "5")]);
        yield return ([Sets], [Step("materialId01", Add, "1"), Step("Name", Set, "x"), Step("materialId01", Add, "-1")]);
        yield return ([Sets], [Step("materialId01", Set, "5"), Step("materialId01", Set, "x"), Step("materialId01", Add, "1")]);
        // More than the one bit of the field holds, but only on the way
        yield return ([Sets], [Step("isDisableDispNum01", Add, "1"), Step("isDisableDispNum01", Add, "-1")]);
        yield return ([Sets], [Step("isDisableDispNum01", Set, "3"), Step("isDisableDispNum01", ParamMassEditOperator.AtMost, "1")]);
        yield return (all, [Step("materialId01", Set, "300"), Step("nothing", Set, "1"), Step("Name", Prefix, "+"), Step("paramName", Suffix, "!")]);
    }

    private static byte[] Regulation(bool isProject)
    {
        var files = new[] { Materials, Bones, Sets }.Select((name, index) =>
        {
            var def = PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", "ER", "Defs", $"{name}.xml"), true);
            var param = new Param(def, false, 11601000)
            {
                Format2D = Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | Param.FormatFlags1.OffsetParamType,
                Format2E = Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
                ParamdefFormatVersion = 203
            };
            Add(param, name, isProject);
            return new BinderFile(Binder.FileFlags.Flag1, index, $"N:/GAME/data/param/{name}.param", param.Write());
        }).ToList();
        var binder = new BND4 { Files = files, Version = "11601000", Compression = DCXType.DCX_ZSTD };
        return SFUtil.EncryptERRegulation(binder, new byte[16]);
    }

    private static void Add(Param param, string name, bool isProject)
    {
        void Row(int id, string rowName, params (string Field, object Value)[] values)
        {
            var row = new Param.Row(id, rowName, param);
            foreach (var (field, value) in values)
            {
                var column = param[field];
                column.SetValue(row, value is byte[] ? value : Convert.ChangeType(value, column.ValueType, CultureInfo.InvariantCulture));
            }
            param.AddRow(row);
        }
        switch (name)
        {
            case Sets:
                Row(100, "first", ("materialId01", 100), ("itemNum01", 1), ("isDisableDispNum01", 1), ("materialId02", 500));
                Row(200, isProject ? "Second" : "2", ("materialId01", isProject ? 300 : 200), ("itemNum01", -1), ("materialId02", -1));
                Row(300, null, ("materialId01", 300), ("itemNum01", 100));
                Row(300, "second", ("materialId01", 12345), ("materialId02", 12345));
                break;
            case Materials:
                Row(1, "ÉCLAIR", ("paramName", "Wood"), ("materialParamValue0", 0.1), ("pad", new byte[] { 1, 2, 3, 4, 5, 6, 7, 8 }));
                Row(200, "", ("paramName", isProject ? "stone" : "Stone"), ("materialParamValue0", 2.5));
                Row(300, "3", ("materialParamValue0", -1.05));
                break;
            default:
                Row(10, "bone", ("chrId", 100), ("ctrlType", 2), ("applyBone", "Spine1"), ("targetBone1", "Head"));
                Row(-20, "οδός \u017f\u0131 \u212a", ("chrId", 4000000000), ("ctrlType", 255));
                break;
        }
    }
}
