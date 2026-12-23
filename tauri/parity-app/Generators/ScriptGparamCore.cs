using Andre.IO.VFS;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.GparamEditor;
using System.Drawing;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Text.Json;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.ScriptGparamCoreFixtures;

/// <summary>
/// What the actions of the GPARAM Editor make of small files, what is compared as equal, what the annotations say, and what
/// is loaded and saved. The files are made up, one for each version of the format.
/// </summary>
public sealed class ScriptGparamCore : IFixtureGenerator
{
    public string Crate => "ed-gparam";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ScriptGparamCore).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        // The lists of the files in the archives are read from the working directory
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= Microsoft.Extensions.Logging.LoggerFactory.Create(_ => { });

        fixtures.Json("gparam_core/edits.json", Runs().ToArray());
        fixtures.Json("gparam_core/values.json", new { Changes = Changes().ToArray(), Equal = Equal().ToArray() });
        fixtures.Json("gparam_core/annotations.json", Annotations(data));
        fixtures.Json("gparam_core/statuses.json", Statuses().ToArray());
        var temp = Directory.CreateTempSubdirectory("ScriptGparamCore").FullName;
        try
        {
            fixtures.Json("gparam_core/files.json", Files(temp).ToArray());
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    // ---- Values as the fixtures have them: the type and its numbers, those of floats as bits. A row has its ID and time first

    private static readonly string[] Types = ["Sbyte", "Short", "Int", "Long", "Byte", "Ushort", "Uint", "Ulong", "Float", "Double", "Bool", "Vector2", "Vector3", "Vector4", "Color", "String"];

    private static uint Bits(float value) => BitConverter.SingleToUInt32Bits(value);

    private static string Show(object value) => string.Join(" ", value switch
    {
        sbyte v => new object[] { "Sbyte", v },
        short v => new object[] { "Short", v },
        int v => new object[] { "Int", v },
        long v => new object[] { "Long", v },
        byte v => new object[] { "Byte", v },
        ushort v => new object[] { "Ushort", v },
        uint v => new object[] { "Uint", v },
        ulong v => new object[] { "Ulong", v },
        float v => new object[] { "Float", Bits(v) },
        double v => new object[] { "Double", BitConverter.DoubleToUInt64Bits(v) },
        bool v => new object[] { "Bool", v ? 1 : 0 },
        Vector2 v => new object[] { "Vector2", Bits(v.X), Bits(v.Y) },
        Vector3 v => new object[] { "Vector3", Bits(v.X), Bits(v.Y), Bits(v.Z) },
        Vector4 v => new object[] { "Vector4", Bits(v.X), Bits(v.Y), Bits(v.Z), Bits(v.W) },
        Color v => new object[] { "Color", v.R, v.G, v.B, v.A },
        string v => new object[] { "String", v },
        _ => throw new NotSupportedException()
    });

    private static string Show(GPARAM.IFieldValue row) => $"{row.ID} {Bits(row.TimeOfDay)} {Show(row.Value)}";

    private static readonly float[] Floats = [0, 1, -1, 0.5f, 2.25f, -3.75f, 100, 1e10f, 0.1f];

    private static object RandomValue(Random random, string type)
    {
        float Float() => Floats[random.Next(Floats.Length)];
        return type switch
        {
            "Sbyte" => (sbyte)random.Next(-128, 128),
            "Short" => (short)random.Next(-32768, 32768),
            "Int" => random.Next(4) == 0 ? int.MaxValue - 1 : random.Next(-5, 6),
            "Long" => random.NextInt64(long.MinValue, long.MaxValue),
            "Byte" => (byte)random.Next(256),
            "Ushort" => (ushort)random.Next(65536),
            "Uint" => (uint)random.Next(),
            "Ulong" => (ulong)random.NextInt64(),
            "Float" => Float(),
            "Double" => (double)Float() / 3,
            "Bool" => random.Next(2) == 1,
            "Vector2" => new Vector2(Float(), Float()),
            "Vector3" => new Vector3(Float(), Float(), Float()),
            "Vector4" => new Vector4(Float(), Float(), Float(), Float()),
            "Color" => Color.FromArgb(random.Next(256), random.Next(256), random.Next(256), random.Next(256)),
            "String" => new[] { "", "a", "abc", "text" }[random.Next(4)],
            _ => throw new NotSupportedException()
        };
    }

    // ---- Files

    private static readonly float[] Times = [0, 6, 12.5f, 18];

    private static float RandomTime(Random random, GPARAM file) => file.Version >= GPARAM.GparamVersion.V5 ? Times[random.Next(Times.Length)] : 0;

    private static GPARAM.IFieldValue RandomRow(Random random, GPARAM file, GPARAM.IField field)
    {
        var row = field.CreateDefaultValue(random.Next(6) * (random.Next(8) == 0 ? 100 : 1));
        row.TimeOfDay = RandomTime(random, file);
        row.Value = RandomValue(random, TypeOf(field));
        return row;
    }

    private static string TypeOf(GPARAM.IField field) => field.GetType().Name[..^"Field".Length];

    private static GPARAM.IField RandomField(Random random, GPARAM file, string key)
    {
        // Text isn't aligned in a file, and what comes after it is lost
        var type = Types[random.Next(Types.Length - 1)];
        var field = (GPARAM.IField)Activator.CreateInstance(typeof(GPARAM).GetNestedType($"{type}Field"));
        dynamic made = field;
        made.Key = key;
        made.Name = $"{key} name";
        made.Unk = (short)random.Next(3);
        for (var i = random.Next(5); i >= 0; i--)
        {
            var row = RandomRow(random, file, field);
            if (!GparamUtils.IsSlotTaken(field, row.ID, row.TimeOfDay))
                field.InsertValueAt(field.Values.Count, row);
        }
        return field;
    }

    private static GPARAM.Param RandomGroup(Random random, GPARAM file, string key)
    {
        var group = new GPARAM.Param { Key = key, Name = $"{key} name" };
        if (file.Version != GPARAM.GparamVersion.V2 && random.Next(2) == 0)
            group.Comments.Add($"about {key}");
        for (var i = random.Next(1, 4); i > 0; i--)
            group.Fields.Add(RandomField(random, file, $"{key}F{i}"));
        return group;
    }

    private static GPARAM NewFile(Random random, GPARAM.GparamVersion version)
    {
        var file = new GPARAM
        {
            Version = version,
            WideStrings = version != GPARAM.GparamVersion.V2,
            Data30 = version == GPARAM.GparamVersion.V2 ? [] : [1, 2, 3, 4],
            Unk40 = random.Next(5),
            Unk50 = version >= GPARAM.GparamVersion.V5 ? 2 : 0,
            Params = [],
            UnkParamExtras = []
        };
        return file;
    }

    private static GPARAM RandomFile(Random random, GPARAM.GparamVersion version)
    {
        var file = NewFile(random, version);
        for (var i = 0; i < 3; i++)
            file.Params.Add(RandomGroup(random, file, $"G{i}"));
        for (var i = 0; i < file.Params.Count; i++)
        {
            // Some IDs aren't listed, one isn't used, and a group has none or two lists
            var ids = file.Params[i].Fields.SelectMany(f => f.Values).Select(v => v.ID).Distinct().Where(_ => random.Next(4) != 0).ToList();
            ids.Add(77);
            for (var count = random.Next(5) switch { 0 => 0, 1 => 2, _ => 1 }; count > 0; count--)
                file.UnkParamExtras.Add(NewExtra(i, ids.OrderBy(_ => random.Next()).ToList(), version >= GPARAM.GparamVersion.V5 ? random.Next(9) : 0));
        }
        return GPARAM.Read(file.Write());
    }

    private static GPARAM.UnkParamExtra NewExtra(int group, List<int> ids, int unk)
    {
        var extra = new GPARAM.UnkParamExtra { GroupIndex = group, Unk0c = unk };
        extra.Ids.AddRange(ids);
        return extra;
    }

    private static string Save(GPARAM file) => Convert.ToBase64String(file.Write());

    /// <summary>A file with only this group, to bring it over to Rust.</summary>
    private static string Carry(GPARAM like, GPARAM.Param group)
    {
        var file = NewFile(new Random(0), like.Version);
        file.Params.Add(group);
        return Save(file);
    }

    private static ProjectEntry NewProject(ProjectType game, GPARAM file)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = "", DataPath = "" } };
        project.Handler = new ProjectEditorHandler(project);
        var data = project.Handler.GparamData = new GparamData(project);
        data.PrimaryBank = new GparamBank("Primary", project, EmptyVirtualFileSystem.Instance);
        if (file != null)
        {
            var entry = new FileDictionaryEntry { Filename = "test", Extension = "gparam" };
            data.PrimaryBank.Entries.Add(entry, new GparamWrapper(entry) { Gparam = file });
        }
        return project;
    }

    // ---- Edits

    private static IEnumerable<object> Runs()
    {
        var versions = new[] { (GPARAM.GparamVersion.V2, ProjectType.DS2S), (GPARAM.GparamVersion.V3, ProjectType.BB), (GPARAM.GparamVersion.V5, ProjectType.ER), (GPARAM.GparamVersion.V6, ProjectType.AC6) };
        for (var seed = 1; seed <= 12; seed++)
        {
            var (version, game) = versions[seed % 4];
            var random = new Random(seed);
            var file = RandomFile(random, version);
            var project = NewProject(game, file);
            var start = Save(file);
            var steps = new List<object>();
            var actions = new Stack<(EditorAction Action, string Before)>();
            for (var i = 0; i < 26; i++)
            {
                var before = Save(file);
                var (action, what) = RandomEdit(random, project, file);
                if (action == null)
                    continue;
                var isDone = !action.Execute().Equals(ActionEvent.NoEvent);
                var after = Save(file);
                steps.Add(new { Edit = what, Done = isDone, After = after == before ? null : after });
                if (isDone)
                    actions.Push((action, before));
            }
            while (actions.TryPop(out var action))
            {
                action.Action.Undo();
                if (Save(file) != action.Before)
                    throw new Exception($"{action.Action} isn't undone");
            }
            if (Save(file) != start)
                throw new Exception("The start isn't as it was");
            yield return new { Seed = seed, Game = game, Start = start, Steps = steps };
        }
    }

    private static List<T> Some<T>(Random random, IEnumerable<T> from) => from.Where(_ => random.Next(2) == 0).OrderBy(_ => random.Next()).ToList();

    private static (EditorAction, object) RandomEdit(Random random, ProjectEntry project, GPARAM file)
    {
        var next = $"N{random.Next(1000)}";
        if (file.Params.Count == 0)
        {
            var only = RandomGroup(random, file, next);
            return (new ImportParamAction(project, null, null, file, null, only), new { Kind = "ImportGroup", Group = Carry(file, only), Replace = (int?)null });
        }
        var g = random.Next(file.Params.Count);
        var group = file.Params[g];
        var kind = random.Next(16);
        if (kind == 0)
        {
            var annotations = Enumerable.Range(0, random.Next(1, 3)).Select(i => new GparamAnnotationEntry { ID = $"{next}A{i}", Name = $"New {i}", Description = "", Fields = NewFields(random) }).ToList();
            return (new AddGroupAction(project, file, annotations), new { Kind = "AddGroups", Groups = annotations });
        }
        if (kind == 1)
        {
            var fields = NewFields(random).Select(f => { f.ID = next + f.ID; return f; }).ToList();
            return (new AddFieldAction(project, file, group, fields), new { Kind = "AddFields", Place = new[] { g }, Fields = fields });
        }
        if (kind == 2)
        {
            var groups = random.Next(3) == 0 ? Some(random, file.Params) : [group];
            return (new DeleteGroupAction(project, file, groups), new { Kind = "DeleteGroups", Indices = groups.Select(p => file.Params.IndexOf(p)).ToArray() });
        }
        if (kind == 3)
        {
            var fields = Some(random, group.Fields);
            return (new DeleteFieldAction(project, file, group, fields), new { Kind = "DeleteFields", Place = new[] { g }, Indices = fields.Select(f => group.Fields.IndexOf(f)).ToArray() });
        }
        if (kind == 4)
        {
            var added = RandomGroup(random, file, random.Next(2) == 0 ? next : group.Key);
            var replace = random.Next(3) == 0;
            var target = random.Next(file.Params.Count);
            var carried = Carry(file, added);
            return (new ImportParamAction(project, null, null, file, null, added, replace ? file.Params[target] : null), new { Kind = "ImportGroup", Group = carried, Replace = replace ? target : (int?)null });
        }
        if (kind == 5 && random.Next(3) == 0)
        {
            var other = RandomFile(random, file.Version);
            return (new ImportGparamAction(project, null, null, file, other), new { Kind = "ImportFile", File = Save(other) });
        }
        if (kind == 6)
        {
            var added = RandomField(random, file, random.Next(2) == 0 || group.Fields.Count == 0 ? next : group.Fields[random.Next(group.Fields.Count)].Key);
            var target = group.Fields.Count > 0 && random.Next(3) == 0 ? random.Next(group.Fields.Count) : (int?)null;
            var carrier = new GPARAM.Param { Key = "carrier", Name = "carrier" };
            carrier.Fields.Add(added);
            var carried = Carry(file, carrier);
            return (new ImportFieldAction(project, null, null, file, group, null, added, target is { } t ? group.Fields[t] : null), new { Kind = "ImportField", Place = new[] { g }, Field = carried, Replace = target });
        }
        if (kind == 7)
        {
            var all = file.Params.SelectMany((p, pi) => p.Fields.SelectMany((f, fi) => f.Values.Select((v, vi) => (Field: f, Row: v, Place: new[] { pi, fi, vi })))).ToList();
            var isIdKept = random.Next(2) == 0;
            var entries = Some(random, all).Take(5).Select(e =>
            {
                var row = RandomRow(random, file, e.Field);
                return (e.Row, e.Place, New: row, Entry: new MassSetValuesAction.Entry(file, e.Row, row.Value, row.ID = isIdKept ? e.Row.ID : row.ID, row.TimeOfDay));
            }).ToList();
            return entries.Count == 0 ? (null, null) : (new MassSetValuesAction(project, entries.Select(e => e.Entry).ToList()), new { Kind = "SetRows", Rows = entries.Select(e => new { e.Place, Row = Show(e.New) }).ToArray() });
        }

        if (group.Fields.Count == 0)
            return (null, null);
        var fi = random.Next(group.Fields.Count);
        var field = group.Fields[fi];
        var place = new[] { g, fi };
        var rows = field.Values.Cast<GPARAM.IFieldValue>().ToList();
        var chosen = random.Next(2) == 0 && rows.Count > 0 ? [rows[random.Next(rows.Count)]] : Some(random, rows);
        var indices = chosen.Select(field.IndexOfValue).ToArray();
        switch (kind)
        {
            case 8:
            {
                var added = Enumerable.Range(0, random.Next(1, 4)).Select(_ => RandomRow(random, file, field)).ToList();
                var shown = added.Select(Show).ToArray();
                return (new AddValueAction(project, file, group, field, added), new { Kind = "AddRows", Place = place, Rows = shown });
            }
            case 9:
            {
                var offset = random.Next(-3, 4);
                return (new AddValueAction(project, file, group, field, chosen, 0, offset, true), new { Kind = "DuplicateBy", Place = place, Indices = indices, Offset = offset });
            }
            case 10:
            {
                var id = random.Next(-2, 8);
                var time = file.Version >= GPARAM.GparamVersion.V5 && random.Next(2) == 0 ? RandomTime(random, file) : (float?)null;
                return (new AddValueAction(project, file, group, field, chosen, id, 0, false, time), new { Kind = "DuplicateTo", Place = place, Indices = indices, Id = id, Time = time is { } t ? Bits(t) : (uint?)null });
            }
            case 11:
                return (new DeleteValueAction(project, file, group, field, chosen), new { Kind = "DeleteRows", Place = place, Indices = indices });
            case 12 when chosen.Count > 0:
            {
                var change = (ValueChangeType)random.Next(4);
                var value = RandomValue(random, TypeOf(field));
                return (new EditValueAction(project, file, group, field, chosen, value, change), new { Kind = "SetValues", Place = place, Indices = indices, Change = change, Value = Show(value) });
            }
            case 13 when chosen.Count > 0:
            {
                var id = random.Next(12);
                // C# makes the lists of IDs again even when every row has this one. That is no edit in Rust
                if (chosen.All(r => r.ID == id))
                    return (null, null);
                return (new EditValueIdAction(project, file, group, field, chosen, id), new { Kind = "SetIds", Place = place, Indices = indices, Id = id });
            }
            case 14:
            {
                var row = RandomRow(random, file, field);
                var target = rows.Count > 0 && random.Next(5) != 0 ? random.Next(rows.Count) : (int?)null;
                var how = target == null ? "End" : new[] { "Over", "After", "Before" }[random.Next(3)];
                var shown = Show(row);
                return (new InsertFieldValueAction(project, null, null, file, group, field, target is { } t ? rows[t] : null, row, how == "Over", how == "Before"), new { Kind = "ImportRow", Place = place, How = how, Target = target, Row = shown });
            }
            case 15:
            {
                var added = Enumerable.Range(0, random.Next(1, 6)).Select(_ => RandomRow(random, file, field)).ToList();
                return (new ReplaceValuesByIdAction(project, file, field, added), new { Kind = "ReplaceRows", Place = place, Rows = added.Select(Show).ToArray() });
            }
            default:
                if (file.Version < GPARAM.GparamVersion.V5 || chosen.Count == 0)
                    return (null, null);
                var time2 = RandomTime(random, file);
                return (new EditValueTimeOfDayAction(project, file, group, field, chosen, time2), new { Kind = "SetTimes", Place = place, Indices = indices, Time = Bits(time2) });
        }
    }

    private static List<GparamAnnotationFieldEntry> NewFields(Random random)
        => Some(random, Types.SkipLast(1)).Take(4).Select((type, i) => new GparamAnnotationFieldEntry { ID = $"F{i}", Name = $"Field {i}", Description = "", Enum = "", Type = $"{type}Field" }).ToList();

    // ---- Values

    /// <summary>What an edit makes of a value. Null when C# throws, with the value still as it was.</summary>
    private static IEnumerable<object> Changes()
    {
        object[] numbers =
        [
            (sbyte)-128, (sbyte)127, (short)-32768, (short)300, int.MinValue, int.MaxValue, 0, 16777217, long.MinValue, long.MaxValue, 9007199791611905L, (byte)0, (byte)255, (ushort)65535,
            uint.MaxValue, ulong.MaxValue, 9007199791611905UL, 0f, -0f, 0.5f, 1.5f, 2.5f, -0.5f, -1.5f, 127.4f, 127.5f, 255.5f, -128.5f, 1e10f, 3e9f, 9.3e18f, 1.9e19f, float.NaN, float.PositiveInfinity, float.MaxValue, float.Epsilon,
            0d, -0d, 0.1, 2.5, 3.5, -2.5, 254.5, 255.49999999999997, 255.5, 2147483647.4, 2147483647.5, -2147483648.5, 1e300, 1e-300, double.NaN, double.NegativeInfinity, 1.00000017881393432617187499, true, false
        ];
        object[] others = [new Vector2(1, 2), new Vector3(1, 2, 3), new Vector4(1, -2, float.NaN, -0f), Color.FromArgb(1, 2, 3, 4), "abc", ""];
        object[] olds = [(sbyte)100, (short)30000, 2000000000, 9000000000000000000L, (byte)200, (ushort)60000, 4000000000u, 18000000000000000000ul, 1.1f, 1.1, true, new Vector2(1.5f, -2), new Vector3(1.5f, -2, 0.1f), new Vector4(1.5f, -2, 0.1f, 1e30f), Color.FromArgb(200, 100, 50, 25), "old"];
        foreach (var old in olds)
        {
            foreach (var incoming in numbers.Concat(others))
            {
                // C# takes texts that are numbers, and writes numbers as text. No editor does that
                if (old is string != incoming is string)
                    continue;
                yield return new { Old = Show(old), Incoming = Show(incoming), Results = Enum.GetValues<ValueChangeType>().Select(change => Change(old, incoming, change)).ToArray() };
            }
        }
    }

    private static object Change(object old, object incoming, ValueChangeType change)
    {
        var type = Show(old).Split(' ')[0];
        var field = (GPARAM.IField)Activator.CreateInstance(typeof(GPARAM).GetNestedType($"{type}Field"));
        var row = field.CreateDefaultValue(0);
        row.Value = old;
        field.InsertValueAt(0, row);
        try
        {
            new EditValueAction(NewProject(ProjectType.ER, null), null, null, field, [row], incoming, change).Execute();
        }
        catch (Exception)
        {
            return null;
        }
        return Show(row.Value);
    }

    /// <summary>Pairs, and whether they are the same to `Equals` and to a set of rows (GparamUtils.UnlistedValues).</summary>
    private static IEnumerable<object> Equal()
    {
        object[] values =
        [
            0f, -0f, float.NaN, BitConverter.UInt32BitsToSingle(0xFFC00001), 1f, 0d, -0d, double.NaN, BitConverter.UInt64BitsToDouble(0xFFF8000000000001), new Vector2(0, 1), new Vector2(-0f, 1), new Vector2(float.NaN, 1),
            new Vector3(0, 1, 2), new Vector3(0, 1, -0f), new Vector3(0, 1, 0), new Vector3(0, 1, float.NaN), new Vector4(0, 0, 0, 0), new Vector4(0, 0, 0, -0f), new Vector4(0, float.NaN, 0, 0),
            Color.FromArgb(0, 0, 0, 0), Color.FromArgb(255, 0, 0, 0), 0, 0u, false, true, "", "a", "A", (byte)1, (sbyte)1
        ];
        for (var i = 0; i < values.Length; i++)
            for (var j = i; j < values.Length; j++)
                if (values[i].GetType() == values[j].GetType())
                    yield return new { A = Show(values[i]), B = Show(values[j]), Equal = Equals(values[i], values[j]), InSet = new HashSet<(string, int, float, object)> { ("a", 1, 0f, values[i]) }.Contains(("a", 1, -0f, values[j])) };
    }

    // ---- Comparison with the game

    private static IEnumerable<object> Statuses()
    {
        for (var seed = 100; seed < 112; seed++)
        {
            var random = new Random(seed);
            var vanilla = RandomFile(random, seed % 2 == 0 ? GPARAM.GparamVersion.V5 : GPARAM.GparamVersion.V3);
            var bytes = vanilla.Write();
            var file = GPARAM.Read(bytes);
            var project = NewProject(ProjectType.ER, file);
            for (var i = 0; i < seed - 100; i++)
                RandomEdit(random, project, file).Item1?.Execute();
            var temp = Directory.CreateTempSubdirectory("ScriptGparamCoreStatus").FullName;
            var entry = new FileDictionaryEntry { Path = "/test.gparam", Filename = "test", Extension = "gparam" };
            File.WriteAllBytes(Path.Join(temp, "test.gparam"), bytes);
            var bank = project.Handler.GparamData.VanillaBank = new GparamBank("Vanilla", project, new RealVirtualFileSystem(temp, false));
            bank.Entries.Add(entry, new GparamWrapper(entry));
            var compare = new GparamVanillaCompare(project);
            var statuses = file.Params.Select(p => new { Group = compare.GroupStatus(entry, p), Fields = p.Fields.Select(f => compare.FieldStatus(entry, p, f)).ToArray() }).ToArray();
            Directory.Delete(temp, true);
            yield return new { Vanilla = Convert.ToBase64String(bytes), File = Save(file), Statuses = statuses };
        }
    }

    // ---- Annotations

    private static object Annotations(string data)
    {
        var options = new JsonSerializerOptions { PropertyNameCaseInsensitive = false };
        var result = new Dictionary<string, object>();
        foreach (var game in new[] { ProjectType.AC6, ProjectType.BB, ProjectType.DS2, ProjectType.DS2S, ProjectType.DS3, ProjectType.ER, ProjectType.NR, ProjectType.SDT })
        {
            var project = NewProject(game, null);
            var loaded = project.Handler.GparamData;
            loaded.SetupGparamAnnotations().Wait();
            loaded.SetupGparamEnums().Wait();
            var english = loaded.Annotations.Entries.First(e => e.Key.Name == "English");
            var other = loaded.Annotations.Entries.First(e => e.Key.Name == "Test Language");
            var count = english.Value.Params.Count;
            // On Linux C# reads the files in the order of the disk. Windows lists them by name, as here
            var folder = Path.Join(data, "Assets", "GPARAM", ProjectUtils.GetGameDirectory(game), "Gparam Annotations", "English");
            var sorted = Directory.GetFiles(folder).OrderBy(Path.GetFileName, StringComparer.OrdinalIgnoreCase);
            english.Value.Params.Clear();
            foreach (var file in sorted)
            {
                var annotation = JsonSerializer.Deserialize<GparamAnnotationEntry>(File.ReadAllText(file), options);
                if (!english.Value.Params.Any(e => e.Name == annotation.Name))
                    english.Value.Params.Add(annotation);
            }
            if (english.Value.Params.Count != count)
                throw new Exception("Another number of annotations");

            CFG.Current.GparamEditor.GparamEditor_Annotation_Language = "English";
            var keys = english.Value.Params.SelectMany(p => new[] { p.ID, $"x{p.ID} y" }).Append("no such group").ToArray();
            var groups = Hash(keys.Select(key => $"{key}|{GparamMetaUtils.GetGroupName(project, key)}|{GparamMetaUtils.GetGroupDescription(project, key)}\n"));
            var fields = new List<string>();
            foreach (var param in english.Value.Params)
                foreach (var key in param.Fields.Select(f => f.ID).Append("no such field").Append(param.Fields.FirstOrDefault()?.ID + "2"))
                    fields.Add($"{param.ID}|{key}|{GparamMetaUtils.GetFieldName(project, param.ID, key)}|{GparamMetaUtils.GetFieldDescription(project, param.ID, key)}|{GparamMetaUtils.GetFieldEnum(project, param.ID, key)}|{(GparamMetaUtils.IsFieldBoolean(project, param.ID, key) ? 1 : 0)}|{GparamMetaUtils.GetFieldAnnotation(project, param.ID, key)?.Type}\n");
            result[game.ToString()] = new
            {
                Groups = english.Value.Params.Select(p => p.ID).ToArray(),
                Obsolete = english.Value.Params.Count(p => p.IsObsolete),
                GroupTexts = groups,
                FieldCount = fields.Count,
                FieldTexts = Hash(fields),
                Languages = loaded.GparamAnnotationLanguages.Languages.Select(l => l.Name).ToArray(),
                OtherLanguage = other.Value.Params.Count,
                Enums = loaded.Enums.List.OrderBy(e => e.Key, StringComparer.Ordinal).Select(e => $"{e.Key}|{e.GetName()}|{e.Options.Count}|{Hash(e.Options.Select(o => $"{o.Key}|{o.GetName()}\n"))}").ToArray()
            };
        }
        return result;
    }

    private static string Hash(IEnumerable<string> texts) => texts.SelectMany(System.Text.Encoding.UTF8.GetBytes).Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    // ---- Loading and saving

    private static IEnumerable<object> Files(string temp)
    {
        var random = new Random(7);
        foreach (var (game, version, name, compression) in new[]
        {
            (ProjectType.ER, GPARAM.GparamVersion.V5, "param/drawparam/m10_00_0000.gparam.dcx", DCXType.DCX_DFLT_11000_44_9_15),
            (ProjectType.DS3, GPARAM.GparamVersion.V3, "param/drawparam/default.gparam.dcx", DCXType.DCX_DFLT_10000_44_9),
            (ProjectType.DS2S, GPARAM.GparamVersion.V2, "filter/filter_m10_02_00_00.fltparam", DCXType.None),
            (ProjectType.BB, GPARAM.GparamVersion.V3, "param/drawparam/m21_00_0000.gparambnd.dcx", DCXType.DCX_DFLT_10000_44_9),
            (ProjectType.BB, GPARAM.GparamVersion.V3, "param/drawparam/m22_00_0000.gparam.dcx", DCXType.DCX_DFLT_10000_44_9)
        })
        {
            var stem = Path.GetFileName(name).Split('.')[0];
            var extension = Path.GetFileName(name).Split('.')[1];
            var file = RandomFile(random, version);
            byte[] bytes;
            if (extension == "gparambnd")
            {
                var other = RandomFile(random, version);
                bytes = new BND4
                {
                    Version = "07D7R6",
                    // With backslashes, as in the game, C# finds the file only on Windows
                    Files =
                    [
                        new BinderFile(Binder.FileFlags.Flag1, 0, "N:/SPRJ/data/param/drawparam/other.gparam", other.Write()),
                        new BinderFile(Binder.FileFlags.Flag1, 1, $"N:/SPRJ/data/param/drawparam/{stem}.gparam", file.Write()),
                        new BinderFile(Binder.FileFlags.Flag1, 2, "N:/SPRJ/data/param/drawparam/last.txt", new byte[] { 1, 2, 3 })
                    ]
                }.Write(compression);
            }
            else
            {
                bytes = file.Write(compression);
            }
            var folder = Path.Join(temp, stem);
            foreach (var part in new[] { "game", "project" })
                Directory.CreateDirectory(Path.Join(folder, part));
            var path = Path.Join(folder, "game", name);
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            File.WriteAllBytes(path, bytes);

            var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(folder, "project"), DataPath = Path.Join(folder, "game") } };
            project.VFS = new ProjectVFS(project);
            project.VFS.Initialize();
            project.Handler = new ProjectEditorHandler(project);
            var data = project.Handler.GparamData = new GparamData(project);
            var bank = data.PrimaryBank = new GparamBank("Primary", project, project.VFS.FS);
            var entry = new FileDictionaryEntry { Path = "/" + name, Filename = stem, Extension = extension };
            bank.Entries.Add(entry, new GparamWrapper(entry));
            if (!bank.LoadGraphicsParamNow(entry))
                throw new Exception($"{name} isn't loaded");
            var gparam = bank.Entries[entry].Gparam;
            var loaded = Convert.ToBase64String(gparam.Write(DCXType.None));
            new DeleteFieldAction(project, gparam, gparam.Params[0], [gparam.Params[0].Fields[0]]).Execute();
            var isDirty = bank.Entries[entry].IsDirty;
            bank.SaveAllGraphicsParams().Wait();
            var saved = File.ReadAllBytes(Path.Join(folder, "project", name));
            yield return new { Game = game, Path = name, Data = Convert.ToBase64String(bytes), Loaded = loaded, IsDirty = isDirty, IsDirtyAfterSave = bank.Entries[entry].IsDirty, Saved = Convert.ToBase64String(saved) };
        }
    }
}
