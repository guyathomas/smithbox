using Andre.Formats;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.ParamEditor;
using StudioCore.Interface;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using Binder = SoulsFormats.Binder;
using RowNameHelper = StudioCore.Editors.ParamEditor.RowNameHelper;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.ParamDataTransferFixtures;

/// <summary>
/// A small project of Sekiro, the CSV that the C# makes of its params, what imports of CSV and of names make of them, and the
/// files that an export of names writes. Each case begins with the project as it was loaded.
/// </summary>
public sealed class ParamDataTransfer : IFixtureGenerator
{
    public string Crate => "ed-param";

    private const string GameParam = "param/gameparam/gameparam.parambnd.dcx";
    private const string Resources = "ResourceItemParam";

    /// <summary>Between them they have every type of field that there is in Sekiro.</summary>
    private static readonly string[] Names = [Resources, "BehaviorParam", "CameraParam", "FarModelParam", "ItemLotParam", "MenuPropertyLayoutParam", "QwcChangeParam", "ToughnessParam"];

    private static readonly string[] RowNames = ["Plain", null, "", "null", "a, b", "semi;colon", "say \"hi\"", "two\nlines", "  lead", "trail ", "tab\there", "名前", "-5"];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ParamDataTransfer).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        // The paramdefs are read from the working directory, the rest from beside the program
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        Startup.Current.SetProgramLanguage = true;
        Startup.Current.Program_Language = "English";
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= Microsoft.Extensions.Logging.LoggerFactory.Create(_ => { });
        LOC.Setup();
        LOC.Load();

        fixtures.Json("data_transfer/parse.json", Parsed());
        var temp = Directory.CreateTempSubdirectory("ParamDataTransfer").FullName;
        try
        {
            foreach (var folder in new[] { "game", "project" })
            {
                var path = Path.Join(temp, folder, GameParam);
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.WriteAllBytes(path, Build(folder == "project"));
            }
            var files = new[] { "game", "project" }.ToDictionary(f => $"{f}/{GameParam}", f => Convert.ToBase64String(File.ReadAllBytes(Path.Join(temp, f, GameParam))));
            fixtures.Json("data_transfer/project.json", files);
            fixtures.Json("data_transfer/exports.json", Exports(temp).ToArray());
            fixtures.Json("data_transfer/imports.json", Imports(temp).ToArray());
            fixtures.Json("data_transfer/names.json", NameFiles(temp));
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    // ---- The project ----

    private static byte[] Build(bool isProject)
    {
        var files = Names.Select((name, index) => new BinderFile(Binder.FileFlags.Flag1, index, $"N:/GAME/data/param/{name}.param", Table(name, isProject).Write())).ToList();
        return new BND4 { Files = files, Version = "13010000" }.Write(DCXType.DCX_DFLT_10000_44_9);
    }

    private static Param Table(string name, bool isProject)
    {
        var def = PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", "SDT", "Defs", $"{name}.xml"), true);
        var param = new Param(def, false, ulong.MaxValue)
        {
            Format2D = Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | Param.FormatFlags1.OffsetParamType,
            Format2E = Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
            ParamdefFormatVersion = 203
        };
        // Those up to 5 have names in the application's files, and 12 has an empty one there
        int[] ids = name switch
        {
            Resources => [0, 1, 2, 3, 100, 100, 100, 50, 60, -7, 300, 2147483647],
            "BehaviorParam" => [0, 5, 12, 12, 100, 200],
            _ => [10, 20, -30]
        };
        if (isProject && name == Resources)
            ids = [.. ids, 4, 5];
        foreach (var id in ids)
        {
            var index = param.Rows.Count;
            var row = new Param.Row(id, isProject || index % 3 != 0 ? RowNames[index % RowNames.Length] : $"Game {id}", param);
            var bytes = new byte[param.RowSize];
            new Random(id + index * 7 + name.Length).NextBytes(bytes);
            row.SetRawData(bytes);
            foreach (var cell in row.Cells)
                if (Special(cell.Def, index) is { } value)
                    cell.Value = value;
            param.AddRow(row);
        }
        return param;
    }

    /// <summary>What random bytes don't make: whole texts, and the floats at the ends.</summary>
    private static object Special(PARAMDEF.Field field, int index)
    {
        string[] texts = ["m10_00", "", "a,b;c", " \"x\" ", "null", "道"];
        float[] floats = [float.NaN, float.PositiveInfinity, float.NegativeInfinity, float.MaxValue, float.MinValue, float.Epsilon, -0f, 0.1f, 1f / 3, 16777216, 1e-5f, -1.5e10f];
        return field.DisplayType switch
        {
            PARAMDEF.DefType.fixstr or PARAMDEF.DefType.fixstrW => texts[(index + field.InternalName.Length) % texts.Length],
            PARAMDEF.DefType.f32 when field.InternalName is "GetVelocityMin" or "FOV" => floats[index % floats.Length],
            PARAMDEF.DefType.f32 when field.InternalName is "GetVelocityMax" => floats[^(index % floats.Length + 1)],
            _ => null
        };
    }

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
        foreach (var def in data.ParamDefsByFilename.Values)
            data.ParamMeta.TryAdd(def, new ParamMeta(data));
        data.PrimaryBank = new("Primary", entry, entry.VFS.FS);
        data.VanillaBank = new("Vanilla", entry, entry.VFS.VanillaFS);
        data.PrimaryBank.Load().Wait();
        data.VanillaBank.Load().Wait();
        // The editor, without its windows
        var screen = (ParamEditorScreen)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorScreen));
        screen.Project = entry;
        screen.ActionManager = new ActionManager();
        screen.ViewHandler = (ParamViewHandler)RuntimeHelpers.GetUninitializedObject(typeof(ParamViewHandler));
        screen.ViewHandler.Project = entry;
        screen.ViewHandler.ParamEditorViews = [];
        entry.Handler.ParamEditor = screen;
        return entry;
    }

    private static object Dump(Param param) => new
    {
        Rows = param.Rows.Select(r => $"{r.ID}:{r.Name}").ToArray(),
        Data = param.Rows.Select(r => Hash(r.GetRawData())).ToArray()
    };

    private static string Hash(IEnumerable<byte> data) => data.Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    // ---- The text format ----

    private static object Parsed()
    {
        string[] texts =
        [
            "", "\n", "ID,Name\n1,a\n", "ID,Name\r\n1,a\r\n2,b", "a,b\n\n\r\n  \nc,d", " a , b\t,\tc ", "\"a,b\",\"c\"\"d\",\"\"", "1,\"two\nlines\",x\n2,y,z\n",
            "1,  \"quoted\",x", "1,\"a\"b,c", "1,\"a\" b,c", "a\"b,c\"\"d", ",,\n,\n", "\"\"\n1", "\"\"\"\"", "1,\"\"\"x\"\"\",2", "a\rb,c", "null,\"null\"", "1,\"  a  \",  b  ",
            "名,\"前\n名\"\n2", "1;2;\"3;4\"", "1\t2\t\"3\t4\"\n", "x\t y \tz", "\n\n5,6", "1,\"a\r\nb\"\r\n2,c"
        ];
        var parse = typeof(ParamIO).GetMethod("ParseCsv", BindingFlags.NonPublic | BindingFlags.Static);
        return (from text in texts
                from separator in new[] { ',', ';', '\t', ' ' }
                select new
                {
                    Text = text,
                    Separator = separator,
                    Records = ((System.Collections.IEnumerable)parse.Invoke(null, [text, separator])).Cast<object>().Select(Record).ToArray()
                }).ToArray();

        static object Record(object record)
        {
            T Get<T>(string name) => (T)record.GetType().GetField(name).GetValue(record);
            return new { Line = Get<int>("Line"), Fields = Get<string[]>("Fields"), Quoted = Get<bool[]>("Quoted") };
        }
    }

    // ---- Exports ----

    private static IEnumerable<object> Exports(string temp)
    {
        var project = Open(temp);
        var bank = project.Handler.ParamData.PrimaryBank;
        foreach (var name in Names)
        {
            var param = bank.Params[name];
            foreach (var separator in name is Resources or "FarModelParam" ? new[] { ',', ';', '\t', ' ', '.', 'E', '|', 'n' } : [','])
                yield return new { Param = name, Separator = separator, Text = ParamIO.GenerateCSV(project, param.Rows, param, separator) };
        }
        var resources = bank.Params[Resources];
        var some = new Dictionary<string, bool> { ["pad"] = true, ["ItemID"] = true, ["SfxIdOnMap"] = false };
        yield return new { Param = Resources, Separator = ',', Fields = new[] { "Name", "pad", "ItemID" }, Text = ParamIO.GenerateCSV(project, resources.Rows, resources, ',', true, some) };
        yield return new { Param = Resources, Separator = ',', Fields = new[] { "pad", "ItemID" }, Text = ParamIO.GenerateCSV(project, resources.Rows, resources, ',', false, some) };
        foreach (var field in new[] { "Name", "GetVelocityMin", "pad" })
            yield return new { Param = Resources, Separator = ';', Field = field, Text = ParamIO.GenerateSingleCSV(resources.Rows, resources, field, ';') };
    }

    // ---- Imports ----

    private sealed record Case(string Csv)
    {
        public string Param = Resources;
        public string Field;
        public char Separator = ',';
        public bool Append, Replace, IgnoreExisting, IgnoreMissing, EmptyNames, VanillaNames, SkipInvalid;
        /// <summary>Whether the count in the message is the same here: the C# also counts the cells of new rows, and lines that a later one overrules.</summary>
        public bool SameCount = true;
    }

    private static IEnumerable<object> Imports(string temp)
    {
        var bank = Open(temp).Handler.ParamData.PrimaryBank;
        var cases = new List<Case>();
        // What was exported changes nothing
        foreach (var name in Names)
            foreach (var separator in new[] { ',', ';', '\t', '.' })
                cases.Add(new(ParamIO.GenerateCSV(bank.Project, bank.Params[name].Rows, bank.Params[name], separator)) { Param = name, Separator = separator });
        cases.AddRange([
            new("ID,Name,ItemID\n"),
            new("ID,ItemID\n1,77\n100,5\n100,6\n100,7\n-7,8\n"),
            new("ID,Name,GetVelocity,SfxIdOnMap,ItemID\n3,\"Three, \"\"3\"\"\",1.5,-9,4294967295\n60,null,-0.25,2147483647,0\n"),
            new("ID,Name\n1,\"null\"\n2,null\n3,\n100,first\n100,\n100,third\n"),
            new("ID,Name,pad1,pad\r\n1,x,[1|2|3],[0|0|0|0|0|0|0|0|0|0|0|255]\r\n\r\n2, y ,[0|0|0],[1|1|1|1|1|1|1|1|1|1|1|1]\r\n"),
            new("ID,GetVelocityMin,GetVelocityMax,GetVelocity\n0,1E3, 5 ,+5\n1,NaN,Infinity,-Infinity\n2,-0,3.4028235E+38,1E-45\n3,.5,5.,0001\n"),
            new("ID,ActionUnlockType,ItemID\n1,127,0\n2,-128,1\n3,  7,  8 \n"),
            new("ID,LayoutPath,PropertyID\n10,\"a, b\",1\n20,,2\n-30,\" x \",3\n") { Param = "MenuPropertyLayoutParam" },
            new("ID,farPartsName,nearPartsName\n10,\"a, b\",名\n20,,m99_99_99_99\n") { Param = "FarModelParam" },
            new("ID,enableLuck01,enableLuck02,cumulateReset08,lotItemNum01\n10,1,0,1,65535\n20,0,1,0,0\n") { Param = "ItemLotParam" },
            new("ID;isRevive;ItemID\n1;5;6\n") { Separator = ';' },
            new("ID,ItemID\n1\n2,5\n"),
            new("ID,ItemID,SfxIdOnMap\n1,5\n2,5,6\n"),
            // Lines beyond the rows with their ID
            new("ID,ItemID,SfxIdOnMap\n1,5,1\n1,6,2\n") { SameCount = false },
            new("ID,ItemID\n100,1\n100,2\n100,3\n100,4\n") { SameCount = false },
            // New rows
            new("ID,Name,ItemID\n55,New,5\n") { SameCount = false },
            new("ID,Name,ItemID\n55,New,5\n-9,Low,6\n1000,\"High\"\"\",7\n61,,8\n56,null,9\n2,Old,10\n") { SameCount = false },
            new("ID,ItemID\n55,5\n400,6\n") { SameCount = false },
            new("ID,Name,ItemID\n55,New,5\n-9,Low,6\n1000,High,7\n2,Old,10\n") { SameCount = false, Append = true },
            new("ID,Name,ItemID\n55,New,5\n2,Old,10\n60,Sixty,3\n") { SameCount = false, Append = true, Replace = true },
            new("ID,ItemID,pad1\n2,10,[1|2|3]\n60,3,[3|2|1]\n1000,1,[0|0|0]\n") { SameCount = false, Append = true, Replace = true },
            new("ID,Name,ItemID\n55,New,5\n2,Old,10\n100,x,1\n") { SameCount = false, IgnoreExisting = true },
            new("ID,ItemID\n2,10\n") { IgnoreExisting = true },
            // What is wrong in it
            new(""), new("\n\n"), new("1,2\n"), new("Name,ID\na,1\n"), new("ID\n1\n"),
            new("ID,ItemID\n1,5\nx,6\n"), new("ID,ItemID\n1,5\n\n2.5,6\n"), new("ID,ItemID\n1,5\n9999999999,6\n"),
            new("ID,ItemID\n2,1\n1,abc\n"), new("ID,ItemID\n2,1\n1,\n"), new("ID,ItemID\n2,1\n1,-1\n"), new("ID,ItemID\n2,1\n1,4294967296\n"), new("ID,ItemID\n2,1\n1,1.5\n"),
            new("ID,ActionUnlockType\n1,128\n"), new("ID,GetVelocity\n1,\n"), new("ID,GetVelocity\n1,1.2.3\n"), new("ID,pad1\n1,[1|2]\n"), new("ID,pad1\n1,1\n"), new("ID,pad1\n1,[1|2|256]\n"),
            // One field
            new("ID,ItemID\n1,5\n100,6\n100,7\n") { Field = "ItemID" },
            new("1,5\n100,6\n100,7\n") { Field = "ItemID" },
            new("ID,Name,SfxIdOnMap,ItemID\n1,x,2,5\n2,y,3,6\n") { Field = "ItemID" },
            new("ID,Name\n1,x\n2,null\n3,\"null\"\n4,\"a, b\"\n") { Field = "Name" },
            new("1,x\n2,null\n") { Field = "Name" },
            new("ID,pad1\n1,[1|2|3]\n") { Field = "pad1" },
            new("ID,ItemID\n1,5\n") { Field = "SfxIdOnMap" },
            new("ID,ItemID\n1,5\n77,6\n") { Field = "ItemID" },
            new("ID,ItemID\n100,5\n100,5\n100,5\n100,5\n") { Field = "ItemID" },
            new("ID,ItemID\n1,5\n77,6\n100,1\n100,2\n100,3\n100,4\n") { Field = "ItemID", IgnoreMissing = true },
            new("ID,ItemID\n1,5\n77\n") { Field = "ItemID" },
            new("ID,ItemID\n1,5\nx,6\n77\n2,7\n") { Field = "ItemID", SkipInvalid = true },
            new("ID,ItemID\n1,5\nx,6\n") { Field = "ItemID" },
            new("ID,ItemID\n1,5\n2,x\n") { Field = "ItemID" },
            new("ID,Name\n0,n0\n1,n1\n2,n2\n3,n3\n100,n4\n100,n5\n100,n6\n50,n7\n") { Field = "Name", EmptyNames = true },
            new("ID,Name\n0,n0\n1,n1\n2,n2\n3,n3\n100,n4\n100,n5\n100,n6\n50,n7\n4,n8\n") { Field = "Name", VanillaNames = true },
        ]);
        foreach (var one in cases)
        {
            var project = Open(temp);
            var data = project.Handler.ParamData;
            var settings = CFG.Current.ParamEditor;
            settings.Param_CSV_Ignore_Existing_Rows = one.IgnoreExisting;
            var (message, action) = one.Field == null
                ? ParamIO.ApplyCSV(project, data.PrimaryBank, one.Csv, one.Param, one.Append, one.Replace, one.Separator)
                : ParamIO.ApplySingleCSV(project, data.PrimaryBank, one.Csv, one.Param, one.Field, one.Separator, one.IgnoreMissing, one.EmptyNames, one.VanillaNames, one.SkipInvalid);
            settings.Param_CSV_Ignore_Existing_Rows = false;
            if (action is { HasActions: true })
                project.Handler.ParamEditor.ActionManager.ExecuteAction(action);
            yield return new
            {
                one.Csv, one.Param, one.Field, one.Separator, one.Append, one.Replace, one.IgnoreExisting, one.IgnoreMissing, one.EmptyNames, one.VanillaNames, one.SkipInvalid, one.SameCount,
                Message = message, Failed = action == null, After = Dump(data.PrimaryBank.Params[one.Param])
            };
        }
    }

    // ---- Names ----

    private static object NameFiles(string temp)
    {
        Dictionary<string, string> Export(ParamRowNameExportType type, string param)
        {
            var folder = Directory.CreateDirectory(Path.Join(temp, "names")).FullName;
            if (!RowNameHelper.ExportRowNamesTask(Open(temp), folder, type, temp, param).Result)
                throw new Exception("The names weren't exported");
            var files = Directory.GetFiles(folder).OrderBy(f => f, StringComparer.Ordinal).ToDictionary(Path.GetFileName, f => Convert.ToBase64String(File.ReadAllBytes(f)));
            Directory.Delete(folder, true);
            return files;
        }

        object Import(string kind, Dictionary<string, string> files, bool emptyOnly, string param, Func<ProjectEntry, string, Task<bool>> run)
        {
            var folder = Directory.CreateDirectory(Path.Join(temp, "names")).FullName;
            foreach (var (name, text) in files)
                File.WriteAllText(Path.Join(folder, name), text);
            var project = Open(temp);
            CFG.Current.ParamEditor.Param_RowNameImport_ReplaceEmptyNamesOnly = emptyOnly;
            if (!run(project, folder).Result)
                throw new Exception("The names weren't imported");
            CFG.Current.ParamEditor.Param_RowNameImport_ReplaceEmptyNamesOnly = false;
            Directory.Delete(folder, true);
            var bank = project.Handler.ParamData.PrimaryBank;
            return new { Kind = kind, Files = files, EmptyOnly = emptyOnly, Param = param, After = Names.ToDictionary(n => n, n => bank.Params[n].Rows.Select(r => $"{r.ID}:{r.Name}").ToArray()) };
        }

        var json = new Dictionary<string, string>
        {
            [$"{Resources}.json"] = """{"Name":"ResourceItemParam","Entries":[{"ID":1,"Entries":["one"]},{"ID":100,"Entries":["a","","c","d"]},{"ID":9,"Entries":["none"]},{"ID":1,"Entries":["again"]},{"ID":2,"Entries":["two, \"2\""]}]}""",
            ["BehaviorParam.json"] = """{"Name":"BehaviorParam","Entries":[{"ID":12,"Entries":["x","y"]},{"ID":5,"Entries":[]}]}"""
        };
        var csv = new Dictionary<string, string> { ["names.csv"] = "1,one\n100,hundred\nx,no\n77,none\nline\n2,\n\n60,\"q\"\n" };
        var text = new Dictionary<string, string>
        {
            [$"{Resources}.txt"] = "0 zero\n1   one\n2\nno number\n100 a b\n\n100 c\n50 fifty\n",
            ["BehaviorParam.txt"] = "0 b0\r\n5 b5\r\n"
        };
        var imports = new List<object>();
        foreach (var emptyOnly in new[] { false, true })
        {
            imports.Add(Import("Json", json, emptyOnly, null, (project, folder) => RowNameHelper.ImportRowNamesTask(project, project.Handler.ParamData.PrimaryBank, "External", folder, "")));
            imports.Add(Import("Json", json, emptyOnly, "BehaviorParam", (project, folder) => RowNameHelper.ImportRowNamesTask(project, project.Handler.ParamData.PrimaryBank, "External", folder, "BehaviorParam")));
            imports.Add(Import("App", [], emptyOnly, Resources, (project, _) => RowNameHelper.ImportRowNamesTask(project, project.Handler.ParamData.PrimaryBank, "English", "", Resources)));
        }
        imports.Add(Import("Csv", csv, false, Resources, (project, folder) => RowNameHelper.ImportRowNamesTask_CSV(project, Path.Join(folder, "names.csv"), Resources)));
        imports.Add(Import("Text", text, false, null, (project, folder) => RowNameHelper.ImportRowNamesTask_Legacy(project, folder, "")));
        imports.Add(Import("Text", text, false, Resources, (project, folder) => RowNameHelper.ImportRowNamesTask_Legacy(project, folder, Resources)));
        return new { Json = Export(ParamRowNameExportType.JSON, ""), Text = Export(ParamRowNameExportType.Text, ""), One = Export(ParamRowNameExportType.Text, Resources), Imports = imports };
    }
}
