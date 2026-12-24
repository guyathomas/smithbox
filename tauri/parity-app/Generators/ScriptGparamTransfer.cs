using Andre.IO.VFS;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.GparamEditor;
using StudioCore.Interface;
using System.Drawing;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Text.Json.Nodes;

namespace Smithbox.Parity.ScriptGparamTransferFixtures;

/// <summary>
/// The JSON that the GPARAM Editor copies and exports, what it says about texts that aren't quite that, and what pasting does
/// to a file with each mode. The files are made up.
/// </summary>
public sealed class ScriptGparamTransfer : IFixtureGenerator
{
    public string Crate => "ed-gparam";

    private static readonly string[] Types = ["Sbyte", "Short", "Int", "Byte", "Uint", "Float", "Bool", "Vector2", "Vector3", "Vector4", "Color"];
    private static readonly float[] Floats = [0, 1, -1, 0.5f, 2.25f, -3.75f, 100, 0.1f, 1e-7f, 1e20f];
    private static readonly float[] Times = [0, 6, 12.5f, 18];

    private readonly Random Random = new(20261225);

    private T Pick<T>(IReadOnlyList<T> from) => from[Random.Next(from.Count)];
    private bool Chance(int of) => Random.Next(of) == 0;

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ScriptGparamTransfer).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = assets;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(assets, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        LOC.Setup();
        LOC.Load();
        StudioCore.Smithbox.SbLoggerFactory ??= Microsoft.Extensions.Logging.LoggerFactory.Create(_ => { });

        var files = new[] { GPARAM.GparamVersion.V5, GPARAM.GparamVersion.V5, GPARAM.GparamVersion.V3, GPARAM.GparamVersion.V2 }.Select(version => NewFile(version).Write()).ToArray();
        var copies = Enumerable.Range(0, 48).Select(i => Copy(files, i)).ToArray();
        var texts = copies.Select(copy => copy.Text).Concat(Others(files)).ToArray();
        fixtures.Json("transfer/cases.json", new
        {
            Files = files.Select(Convert.ToBase64String).ToArray(),
            Copies = copies.Select(copy => copy.What).ToArray(),
            Texts = texts.Select(Read).ToArray(),
            Pastes = Enumerable.Range(0, 120).Select(_ => Paste(files, texts)).Where(paste => paste != null).ToArray()
        });
    }

    // ---- Files

    private GPARAM NewFile(GPARAM.GparamVersion version)
    {
        var file = new GPARAM { Version = version, WideStrings = version != GPARAM.GparamVersion.V2, Data30 = version == GPARAM.GparamVersion.V2 ? [] : [1, 2, 3, 4], Unk50 = version >= GPARAM.GparamVersion.V5 ? 2 : 0, Params = [], UnkParamExtras = [] };
        foreach (var key in new[] { "fog", "light & <sky>", "sea", "wind" }.Where(_ => !Chance(5)))
        {
            var group = new GPARAM.Param { Key = key, Name = version == GPARAM.GparamVersion.V2 ? key : $"霧 {key}" };
            if (version != GPARAM.GparamVersion.V2 && Chance(2))
                group.Comments = ["a comment", "\"another\""];
            foreach (var name in new[] { "near", "far", "color", "height" }.Where(_ => !Chance(4)))
                group.Fields.Add(NewField(name, Pick(Types), version));
            if (group.Fields.Count == 0)
                group.Fields.Add(NewField("near", "Float", version));
            file.Params.Add(group);
        }
        for (var i = 0; i < file.Params.Count; i++)
            if (version != GPARAM.GparamVersion.V2)
                file.UnkParamExtras.Add(new GPARAM.UnkParamExtra { GroupIndex = i, Ids = file.Params[i].Fields.SelectMany(field => field.Values).Select(value => value.ID).Distinct().Where(_ => !Chance(6)).Order().ToList() });
        return file;
    }

    private GPARAM.IField NewField(string key, string type, GPARAM.GparamVersion version)
    {
        var field = (GPARAM.IField)Activator.CreateInstance(typeof(GPARAM).GetNestedType($"{type}Field"));
        dynamic made = field;
        made.Key = key;
        made.Name = version == GPARAM.GparamVersion.V2 ? key : $"{key} name";
        for (var i = Random.Next(1, 5); i > 0; i--)
        {
            var row = field.CreateDefaultValue(Random.Next(6));
            row.TimeOfDay = version >= GPARAM.GparamVersion.V5 ? Pick(Times) : 0;
            row.Value = NewValue(type);
            if (!GparamUtils.IsSlotTaken(field, row.ID, row.TimeOfDay))
                field.InsertValueAt(field.Values.Count, row);
        }
        return field;
    }

    private object NewValue(string type)
    {
        float Float() => Pick(Floats);
        return type switch
        {
            "Sbyte" => (sbyte)Random.Next(-128, 128),
            "Short" => (short)Random.Next(-32768, 32768),
            "Int" => Random.Next(-5, 6),
            "Byte" => (byte)Random.Next(256),
            "Uint" => (uint)Random.Next(),
            "Float" => Float(),
            "Bool" => Chance(2),
            "Vector2" => new Vector2(Float(), Float()),
            "Vector3" => new Vector3(Float(), Float(), Float()),
            "Vector4" => new Vector4(Float(), Float(), Float(), Float()),
            "Color" => Color.FromArgb(Random.Next(256), Random.Next(256), Random.Next(256), Random.Next(256)),
            _ => throw new NotSupportedException(type)
        };
    }

    // ---- Copy

    private static ProjectEntry NewProject(GPARAM file, FileDictionaryEntry entry)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = file.Version == GPARAM.GparamVersion.V2 ? ProjectType.DS2S : ProjectType.ER, ProjectPath = "", DataPath = "" } };
        project.Handler = new ProjectEditorHandler(project);
        var data = project.Handler.GparamData = new GparamData(project);
        data.PrimaryBank = new GparamBank("Primary", project, EmptyVirtualFileSystem.Instance);
        data.PrimaryBank.Entries.Add(entry, new GparamWrapper(entry) { Gparam = file });
        return project;
    }

    private static readonly FileDictionaryEntry Entry = new() { Filename = "m10", Extension = "gparam" };

    /// <summary>Something that is selected, by its place. The file always is.</summary>
    private (GparamTransferTarget Target, object Shown) Select(GPARAM file)
    {
        var group = Chance(8) ? -1 : Random.Next(file.Params.Count);
        var fields = group < 0 ? [] : file.Params[group].Fields;
        var field = fields.Count == 0 || Chance(8) ? -1 : Random.Next(fields.Count);
        var rows = field < 0 ? [] : Enumerable.Range(0, fields[field].Values.Count).Where(_ => !Chance(3)).ToList();
        var target = new GparamTransferTarget
        {
            FileEntry = Entry,
            Gparam = file,
            Group = group < 0 ? null : file.Params[group],
            Field = field < 0 ? null : fields[field],
            Values = rows.Select(row => fields[field].Values[row]).ToList()
        };
        return (target, new { Group = group, Field = field, Rows = rows });
    }

    private (string Text, object What) Copy(byte[][] files, int i)
    {
        var at = Random.Next(files.Length);
        var file = GPARAM.Read(files[at]);
        var kind = (GparamTransferKind)(i % 4);
        var (target, shown) = Select(file);
        var payload = new GparamTransferService(null, NewProject(file, Entry)).BuildPayload(kind, target, out var error);
        return (payload?.ToJson(), new { File = at, Kind = kind.ToString(), Selected = shown, Error = error });
    }

    // ---- Texts

    /// <summary>What older versions wrote, several things at once, and what isn't right.</summary>
    private IEnumerable<string> Others(byte[][] files)
    {
        var file = GPARAM.Read(files[0]);
        var other = GPARAM.Read(files[1]);
        var source = new GparamTransferSource { File = "m20" };
        string Json(object value) => JsonSerializer.Serialize(value, GPARAMJson.Options);
        string Change(string text, Action<JsonNode> change)
        {
            var node = JsonNode.Parse(text);
            change(node);
            return node.ToJsonString();
        }

        var group = other.Params[0];
        var field = group.Fields[0];
        var fields = GparamTransferPayload.FromFields(group.Fields, "ER", source).ToJson();
        var groups = GparamTransferPayload.FromGroups(other.Params, "AC6", source).ToJson();
        yield return groups;
        yield return GparamTransferPayload.FromGroups(other.Params.Take(2), "ER", source).ToJson();
        yield return fields;
        yield return GparamTransferPayload.FromFields([field, field], "ER", source).ToJson();
        yield return GparamTransferPayload.FromGroups([group, group], "ER", source).ToJson();
        foreach (var some in other.Params.Concat(file.Params).SelectMany(e => e.Fields))
        {
            var values = some.Values.Concat(Chance(3) ? some.Values.Take(1) : []);
            yield return GparamTransferPayload.FromValues(some, values, "ER", source).ToJson();
        }

        // Older exports
        yield return Json(file);
        yield return Json(group);
        yield return JsonSerializer.Serialize<GPARAM.IField>(field, GPARAMJson.Options);
        yield return Json(new { FieldType = "Float", Value = new { ID = 3, TimeOfDay = 6, Value = 1.5 } });
        yield return Json(new { FieldType = "color", Value = new { ID = 3, Value = new { R = 1, B = 3 } } });

        // Changed by hand
        yield return Change(groups, node => node["Version"] = 2);
        yield return Change(groups, node => node["Format"] = "Smithbox.Param");
        yield return Change(groups, node => node["Items"] = new JsonArray());
        yield return Change(groups, node => node["Items"] = null);
        yield return Change(groups, node => node["Source"] = null);
        yield return Change(groups, node => node.AsObject().Remove("Game"));
        yield return Change(groups, node => node["Kind"] = "gRoUp");
        yield return Change(groups, node => node["Kind"] = 1);
        yield return Change(groups, node => node["Kind"] = "Nothing");
        yield return Change(groups, node => node["Items"][0]["Key"] = null);
        yield return Change(groups, node => node["Items"][0]["Comments"] = null);
        yield return Change(groups, node => node["Items"][0]["More"] = 5);
        yield return Change(groups, node => node["Items"][0] = null);
        yield return Change(groups, node => node["Items"][0]["Fields"][0]["$type"] = "quaternion");
        yield return Change(groups, node => node["Items"][0]["Fields"][0].AsObject().Remove("$type"));
        yield return Change(fields, node => node["Items"][0].AsObject().Remove("Key"));
        yield return Change(fields, node => node["Items"][0]["Capacity"] = 70000);
        yield return "";
        yield return " \n";
        yield return "fog";
        yield return "[1]";
        yield return "{}";
        yield return "{\"Format\":\"Smithbox.Gparam\"}";
        yield return "{\"Format\":\"Smithbox.Gparam\",\"Kind\":\"Values\",\"Items\":[{\"ID\":1,\"Value\":2}]}";
        yield return "{\"Format\":\"Smithbox.Gparam\",\"Kind\":\"Values\",\"FieldType\":\"half\",\"Items\":[{\"ID\":1,\"Value\":2}]}";
        yield return "{\"Format\":\"Smithbox.Gparam\",\"Kind\":\"Values\",\"FieldType\":\"INT\",\"Items\":[{\"ID\":1,\"Value\":2}]}";
        yield return "{\"Format\":\"Smithbox.Gparam\",\"Kind\":\"Values\",\"FieldType\":\"int\",\"Items\":[{\"ID\":1,\"Value\":2.5}]}";
        yield return "{\"Format\":\"Smithbox.Gparam\",\"Kind\":\"Values\",\"FieldType\":\"int\",\"Items\":[null]}";
        yield return "{\"Format\":\"Smithbox.Gparam\",\"Kind\":\"Values\",\"FieldType\":\"string\",\"Items\":[{\"ID\":1,\"Value\":\"a\"}]}";
        yield return "{\"Format\":\"Smithbox.Gparam\",\"Kind\":\"Gparam\",\"Items\":[{\"Version\":5,\"Data30\":[1,2]}]}";
    }

    /// <summary>How it is described, and how it is written again.</summary>
    private static object Read(string text)
    {
        var payload = GparamTransferPayload.Parse(text, out var error);
        // The rest is what .NET says about it
        var isInvalid = error?.StartsWith(LOC.Get("GPARAM_Transfer_Parse_Invalid", "|").Split('|')[0]) == true;
        return new { Text = text, Error = isInvalid ? "invalid" : error, Shown = payload == null ? null : GparamTransferCommands.DescribePayload(payload, "here") };
    }

    // ---- Paste

    private object Paste(byte[][] files, string[] texts)
    {
        var at = Random.Next(files.Length);
        var file = GPARAM.Read(files[at]);
        var text = Random.Next(texts.Length);
        var payload = GparamTransferPayload.Parse(texts[text], out _);
        if (payload == null)
            return null;
        var modes = new GparamPasteModes((GparamFilePasteMode)Random.Next(2), (GparamKeyedPasteMode)Random.Next(3), (GparamKeyedPasteMode)Random.Next(3), (GparamValuePasteMode)Random.Next(3));
        // A file without times keeps them until it is saved here, and has two values of one ID then. The port leaves them out
        var isReplaced = payload.Kind is GparamTransferKind.Gparam && modes.File is GparamFilePasteMode.ReplaceAll;
        if (file.Version < GPARAM.GparamVersion.V5 && !isReplaced)
            payload = GparamTransferPayload.Parse(Regex.Replace(texts[text], "(\"TimeOfDay\": ?)[-+.\\dEe]+", "${1}0"), out _);
        var (target, shown) = Select(file);
        // Most values don't fit a field that is chosen without looking
        if (payload.Kind is GparamTransferKind.Values && !Chance(4))
        {
            var fits = file.Params.SelectMany((group, g) => group.Fields.Select((field, f) => (group, field, g, f))).Where(e => payload.GetValues().All(e.field.AcceptsValue)).ToList();
            if (fits.Count > 0)
            {
                var (group, field, g, f) = Pick(fits);
                var rows = Enumerable.Range(0, field.Values.Count).Where(_ => !Chance(3)).ToList();
                if (!Chance(3))
                    rows = rows.Take(payload.Count).ToList();
                target = new GparamTransferTarget { FileEntry = Entry, Gparam = file, Group = group, Field = field, Values = rows.Select(row => field.Values[row]).ToList() };
                shown = new { Group = g, Field = f, Rows = rows };
            }
        }
        var service = new GparamTransferService(null, NewProject(file, Entry));
        var check = service.Check(payload, target, modes);
        string after = null;
        if (check.CanApply)
        {
            var create = typeof(GparamTransferService).GetMethod("CreateAction", BindingFlags.NonPublic | BindingFlags.Instance);
            var action = (EditorAction)create.Invoke(service, [payload, target, modes]);
            action?.Execute();
            after = Convert.ToBase64String(file.Write());
        }
        return new { File = at, Text = text, Selected = shown, Modes = new[] { modes.File.ToString(), modes.Group.ToString(), modes.Field.ToString(), modes.Values.ToString() }, check.Error, check.Warning, check.Description, After = after };
    }
}
