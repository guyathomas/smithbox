using Andre.Formats;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.FaceGenEditor;
using StudioCore.Editors.ParamEditor;
using StudioCore.Interface;
using System.Globalization;
using System.IO.Compression;
using System.Reflection;
using System.Text.Encodings.Web;
using System.Text.Json;

namespace Smithbox.Parity.VisualFacegenCoreFixtures;

/// <summary>
/// What the FaceGen Editor does without its windows: the groups of the fields, who has which face, the check, face files, what they
/// give rows of the same and of other games, and random faces. The games are the made-up ones of the package core-composition, whose
/// fixtures have to be there, with more rows. One gzipped .json has all of them.
/// </summary>
public sealed class VisualFacegenCore : IFixtureGenerator
{
    public string Crate => "ed-facegen";

    private static readonly ProjectType[] Games =
        [ProjectType.DES, ProjectType.DS1, ProjectType.DS1R, ProjectType.BB, ProjectType.DS3, ProjectType.SDT, ProjectType.ER, ProjectType.NR];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(VisualFacegenCore).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var given = Path.GetFullPath(Path.Join(root, "..", "crates", "ed-preview", "tests", "fixtures", "composition"));
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(Environment.CurrentDirectory, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        LOC.Setup();
        LOC.Load();

        var temp = Directory.CreateTempSubdirectory("VisualFacegenCore").FullName;
        try
        {
            var cases = Games.Select(game => new Case(game, given, Path.Join(temp, game.ToString()))).ToArray();
            var files = cases.SelectMany(c => c.Save()).ToArray();
            var answers = new
            {
                Files = files.Select(f => f.Text).ToArray(),
                Games = cases.Select(c => c.Answers(files.Select(f => f.File).ToArray())).ToArray(),
                Loads = Loads(temp).ToArray(),
                Names = Names(temp).ToArray()
            };
            var options = new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };
            using var stream = new MemoryStream();
            using (var gzip = new GZipStream(stream, CompressionLevel.SmallestSize))
                JsonSerializer.Serialize(gzip, answers, options);
            fixtures.Bytes("facegen_core.json.gz", stream.ToArray());
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    /// <summary>What is said of files that aren't right. The words of the JSON reader are its own, so only whether there are any</summary>
    private static IEnumerable<object> Loads(string temp)
    {
        string[] texts =
        [
            "{}", "null", "[]", "", "{\"Format\":\"Other\"}", "{\"Format\":null}", "{\"Version\":2}", "{\"Version\":1,\"Name\":\"A\",\"Shape\":[1,2.5]}", "{\"Fields\":{\"a\":1,\"b\":2.5}}",
            "{\"Fields\":{\"a\":\"x\"}}", "{\"Name\":\"A\",\"More\":[1]}", "{\"SourceId\":1.5}", "{\"name\":\"small\"}", "\uFEFF{\"Name\":\"mark\"}", "{\"Saved\":\"2024-05-06T07:08:09\"}"
        ];
        foreach (var text in texts)
        {
            var path = Path.Join(temp, "load.face.json");
            File.WriteAllText(path, text);
            var file = FaceFile.Load(path, out var error);
            var known = error == LOC.Get("FACEGEN_Library_Not_Face_File") || (error ?? "").Contains("newer", StringComparison.OrdinalIgnoreCase);
            yield return new { Text = text, Read = file != null, file?.Name, file?.Shape, file?.Fields, Error = known ? error : error == null ? null : "" };
        }
    }

    private static IEnumerable<object> Names(string temp)
    {
        var folder = Path.Join(temp, "names");
        Directory.CreateDirectory(folder);
        foreach (var name in new[] { "Face", " Face ", "", "  ", "Face", "a.b", "a/b" })
        {
            var path = FaceFile.NewPath(folder, name);
            File.WriteAllText(path, "");
            yield return new { Name = name, File = Path.GetFileName(path) };
        }
    }
}

/// <summary>The project of one game</summary>
internal sealed class Case
{
    private readonly ProjectType _game;
    private readonly Random _random;
    private readonly ProjectEntry _project;
    private readonly string _folder;
    private readonly Dictionary<string, Param> _params = [], _vanilla = [];
    private readonly Dictionary<string, object> _written = [];

    public Case(ProjectType game, string given, string folder)
    {
        (_game, _folder, _random) = (game, folder, new Random((int)game * 17 + 3));
        using var fixture = JsonDocument.Parse(File.ReadAllBytes(Path.Join(given, $"{game}.json")));
        Directory.CreateDirectory(Path.Join(folder, "project"));
        foreach (var file in fixture.RootElement.GetProperty("Files").EnumerateObject())
        {
            var path = Path.Join(folder, "game", file.Name);
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            File.Copy(Path.Join(given, file.Value.GetString()), path);
        }
        _project = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(folder, "project"), DataPath = Path.Join(folder, "game") }
        };
        _project.VFS = new ProjectVFS(_project);
        _project.VFS.Initialize();
        _project.Locator = new ProjectFileLocator(_project);
        _project.Locator.Initialize(null, true).Wait();
        _project.Handler = new ProjectEditorHandler(_project);
        _project.Handler.ProjectData = new ProjectData(_project);
        var data = _project.Handler.ParamData = new ParamData(_project);
        data.SetupParamDefs().Wait();
        Task.WaitAll(data.SetupParamAnnotations(), data.SetupFieldLayouts());
        foreach (var param in fixture.RootElement.GetProperty("Params").EnumerateObject())
        {
            _params[param.Name] = Table(param.Name, param.Value);
            _vanilla[param.Name] = Table(param.Name, param.Value);
        }
        foreach (var name in FaceParams)
            More(data, name);
        People();
        Menu();
        data.PrimaryBank = new("Primary", _project, _project.VFS.FS) { _params = _params };
        data.VanillaBank = new("Vanilla", _project, _project.VFS.FS) { _params = _vanilla };
    }

    private string[] FaceParams => new[] { "FaceParam", "FaceGenParam" }.Where(_params.ContainsKey).ToArray();

    private string Asset(string folder, string name) => Path.Join(AppContext.BaseDirectory, "Assets", "PARAM", _game.ToString(), folder, $"{name}.xml");

    private Param Empty(string name)
    {
        var def = PARAMDEF.XmlDeserialize(Asset("Defs", name), true);
        return new Param(_project.Handler.ParamData.ParamDefs.GetValueOrDefault(def.ParamType, def), false, ulong.MaxValue);
    }

    private Param Table(string name, JsonElement rows)
    {
        var param = Empty(name);
        foreach (var given in rows.EnumerateArray())
        {
            var row = new Param.Row(given.GetProperty("Id").GetInt32(), given.GetProperty("Name").GetString(), param);
            row.SetRawData(new byte[param.RowSize]);
            foreach (var field in given.GetProperty("Fields").EnumerateObject())
                Set(row, field.Name, field.Value.GetDouble());
            param.AddRow(row);
        }
        return param;
    }

    private static void Set(Param.Row row, string field, double value)
    {
        if (row[field] is { } cell)
            cell.SetValue(Convert.ChangeType(value, cell.Value.GetType()));
    }

    private void Written(string name) =>
        _written[name] = _params[name].Rows.Select(r => new { r.ID, r.Name, Data = Convert.ToHexString(r.GetRawData()) }).ToArray();

    /// <summary>Changes some of the faces and adds others that are like each other, so that a slider has a usual value</summary>
    private void More(ParamData data, string name)
    {
        // SetupParamMeta looks for a backslash in the path
        var param = _params[name];
        var meta = new ParamMeta(data);
        if (File.Exists(Asset("Param Meta", name)))
        {
            meta.XmlDeserialize(Asset("Param Meta", name), param.AppliedParamdef);
            data.ParamMeta[param.AppliedParamdef] = meta;
        }
        var fields = param.AppliedParamdef.Fields.Where(f => f.DisplayType == PARAMDEF.DefType.u8 && f.BitSize == -1).Select(f => f.InternalName).ToArray();
        for (var i = 0; i < 4; i++)
            Set(param.Rows[_random.Next(3)], fields[_random.Next(fields.Length)], _random.Next(100));
        for (var i = 0; i < 9; i++)
        {
            var row = new Param.Row(param.Rows[i % 2]) { ID = 1000 + i / 2 * 3, Name = i == 4 ? "" : $"More {i}" };
            for (var k = 0; k < 5; k++)
                Set(row, fields[_random.Next(fields.Length)], _random.Next(256));
            param.AddRow(row);
        }
        Written(name);
    }

    private void People()
    {
        if (!_params.TryGetValue("CharaInitParam", out var people) || people.Rows[0]["npcPlayerFaceGenId"] == null)
            return;
        foreach (var (row, i) in people.Rows.Select((r, i) => (r, i)))
            Set(row, "npcPlayerFaceGenId", i % 9 == 0 ? -1 : _random.Next(7) == 0 ? _random.Next(5000, 5004) : _params[FaceParams[0]].Rows[_random.Next(12)].ID);
        Written("CharaInitParam");
    }

    /// <summary>The menu of the character creator, of which only some rows have a slider</summary>
    private void Menu()
    {
        if (!File.Exists(Asset("Defs", "CharMakeMenuTopParam")))
            return;
        var menu = Empty("CharMakeMenuTopParam");
        for (var i = 0; i < 300; i++)
        {
            var row = new Param.Row(i, i % 11 == 0 ? " " : $" Slider {i} ", menu);
            row.SetRawData(new byte[menu.RowSize]);
            Set(row, "commandType", i % 5 == 0 ? 2 : 1);
            Set(row, "faceParamId", i % 13 == 0 ? i / 2 : i);
            menu.AddRow(row);
        }
        _params["CharMakeMenuTopParam"] = menu;
        Written("CharMakeMenuTopParam");
    }

    public IEnumerable<(FaceFile File, string Text)> Save()
    {
        foreach (var name in FaceParams)
            foreach (var index in new[] { 1, 7 })
            {
                var row = _params[name].Rows[index];
                var file = FaceFile.FromRow(_project, name, _params[name], row, $"{_game} <{row.ID}> é");
                file.Saved = new DateTime(2024, 5, 6, 7, 8, 9);
                var path = Path.Join(_folder, "face.face.json");
                file.Save(path);
                yield return (file, File.ReadAllText(path));
            }
    }

    private static string[] Values(IEnumerable<(string Field, object Value)> values) =>
        values.Select(v => $"{v.Field}={Convert.ToDouble(v.Value, CultureInfo.InvariantCulture)}").ToArray();

    public object Answers(FaceFile[] files)
    {
        var users = FaceGenParams.GetUsers(_project);
        var check = FaceCheck.Run(_project);
        static string Row(string param, Param.Row row) => $"{param} {FaceGenParams.RowLabel(row.ID, row.Name)}";
        return new
        {
            Game = _game.ToString(),
            Params = _written,
            Referenced = FaceGenParams.GetReferencedFaceParam(_project),
            Users = users.ByFace.OrderBy(u => u.Key).ToDictionary(u => u.Key.ToString(), u => u.Value.Select(x => Row(x.ParamName, x.Row)).ToArray()),
            Missing = users.Missing.Select(x => $"{Row(x.ParamName, x.Row)} {x.FaceId}").ToArray(),
            Issues = check.Issues.Select(i => $"{i.Kind} {Row(i.ParamName, i.Row)}: {i.Detail} {i.FaceId}").ToArray(),
            All = check.Faces,
            check.UnusedFaces,
            Faces = FaceParams.Select(name => Face(name, files)).ToArray()
        };
    }

    private object Face(string name, FaceFile[] files)
    {
        var param = _params[name];
        var groups = FaceGenLayout.Build(_project, param);
        var fields = param.AppliedParamdef.Fields.Select(f => f.InternalName).ToArray();
        return new
        {
            Param = name,
            Groups = groups.Select(g => new { g.Title, Fields = g.Fields.Select(f => $"{f.Kind} {f.Name} {f.Green} {f.Blue}").ToArray() }).ToArray(),
            Captions = fields.Where(f => FaceGenMenu.Caption(_project, f) != null).ToDictionary(f => f, f => FaceGenMenu.Caption(_project, f)),
            // Arrays of bytes are never equal in C#, but it asks only for fields that it shows
            Modified = param.Rows.Select(r => fields.Where(f => r[f]?.Value is not byte[] && FaceGenParams.DiffersFromVanilla(r, FaceGenParams.GetVanillaRow(_project, name, r), f)).ToArray()).ToArray(),
            Imports = files.SelectMany((file, i) => Imports(name, param, file, i)).ToArray(),
            Random = Random(param, groups).ToArray()
        };
    }

    private IEnumerable<object> Imports(string name, Param param, FaceFile file, int index)
    {
        var same = file.Game == ProjectUtils.GetGameDirectory(_project);
        FaceImportOptions[] all = same
            ? [new() { Shape = true, Colours = true, Parts = true, Other = true }, new() { Shape = true, Colours = false, Parts = false, Other = false }]
            : index % 2 == 0 ? [new() { Shape = true, Colours = true, Parts = true, Other = true }] : [new() { Shape = false, Colours = true, Parts = false, Other = false }];
        foreach (var options in all)
        {
            var plan = FaceImport.Build(_project, name, param, param.Rows[0], file, options);
            yield return new { File = index, Options = new[] { options.Shape, options.Colours, options.Parts, options.Other }, Values = Values(plan.Values), plan.Notes };
        }
    }

    private IEnumerable<object> Random(Param param, List<FaceFieldGroup> groups)
    {
        FaceRandomiseOptions[] all =
        [
            new(), new() { Strength = 1, AroundCurrent = false }, new() { Strength = 0.2f, Colours = false, Parts = false }, new() { Strength = 0 },
            new() { Strength = 3, LockedGroups = [groups[0].Title] }
        ];
        foreach (var (options, i) in all.Select((o, i) => (o, i)))
        {
            // One goes on where the last face ended, as for several rows
            var random = new Random(1000 + i);
            var faces = new[] { 1, 8 }.Select(r => Values(FaceRandomiser.Generate(_project, param, param.Rows[r], groups, options, random, r == 8))).ToArray();
            yield return new { Seed = 1000 + i, options.Strength, options.AroundCurrent, options.Parts, options.Colours, Locked = options.LockedGroups.ToArray(), Faces = faces };
        }
    }
}
