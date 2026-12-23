using Andre.Formats;
using SoulsFormats;
using StudioCore.Editors.ParamEditor.Upgrader;
using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.ParamUpgraderFixtures;

/// <summary>
/// Three versions of a regulation with random params and a project made from the oldest, the diffs that the C# makes between the
/// versions, and what it makes of the project when it is brought to the newest. Each param is a case of its own. Everything is in
/// one packed file, because the versions have most of their bytes in common.
/// </summary>
public sealed class ParamUpgrader : IFixtureGenerator
{
    public string Crate => "ed-param";

    private const int Count = 90;
    private static readonly ulong[] Versions = [11000001, 11000002, 11000003];

    private Random random;
    private readonly Dictionary<string, PARAMDEF> defs = [];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        random = new Random(20240917);
        var files = new List<BinderFile>();
        void Put(string name, byte[] data) => files.Add(new BinderFile(Binder.FileFlags.Flag1, files.Count, name, data));
        void PutText(string name, IEnumerable<string> lines) => Put(name, Encoding.UTF8.GetBytes(string.Join('\n', lines)));

        foreach (var (type, fields) in Defs)
        {
            var xml = Xml(type, fields);
            defs[type] = ReadDef(xml);
            Put($"{type}.xml", Encoding.UTF8.GetBytes(xml));
        }
        var context = new RegulationLoadContext { Game = UpgraderGame.ER, ParamDefs = defs };

        var binders = Regulations();
        foreach (var (name, binder) in new[] { "1", "2", "3", "project" }.Zip(binders))
            Put($"{name}.bnd", binder);
        var loaded = binders.Select(data => RegulationSnapshot.Load(BND4.Read(data), context)).ToArray();

        var chain = new List<RegulationDiff>();
        foreach (var (older, newer) in loaded.Zip(loaded.Skip(1).Take(2)))
        {
            var report = new RegulationDiffReport();
            var diff = RegulationDiffBuilder.Build(older, newer, context, "Fixture", report);
            chain.Add(diff);
            PutText($"{older.Version}-{newer.Version}.json", [RegulationDiffIO.Serialize(diff)]);
            PutText($"{older.Version}-{newer.Version}.notes", report.Notes);
        }

        var versions = RegulationUpgradeChain.RebuildVersions(loaded[2].Params, chain, context);
        var conflicts = new List<UpgradeConflict>();
        var result = RegulationUpgradeChain.Upgrade(loaded[3].Params, chain, versions, conflicts);
        PutText("result", result.Select(p => $"{p.Key} {RegulationFields.Hash(p.Value)} {Convert.ToHexString(SHA256.HashData(p.Value.Write()))}"));
        PutText("conflicts", conflicts.SelectMany(c => c.RowConflict
            ? [$"{c.ToVersion} {c.Param} {c.RowID}"]
            : c.Fields.Select(f => $"{c.ToVersion} {c.Param} {c.RowID} {f.Field}|{f.ModValue}|{f.OldValue}|{f.NewValue}")));
        PutText("chains", Chains());

        fixtures.Bytes("upgrader/cases.bnd.dcx", new BND4 { Files = files, Version = "1", Compression = DCXType.DCX_DFLT_11000_44_9 }.Write());
    }

    // In version 2 a field moves, a new one comes, one gets another type, and a type changes; in version 3 there are more
    private static readonly (string Type, string[] Fields)[] Defs =
    [
        ("PLAIN_ST", ["s32 id", "f32 weight", "u8 flagA:1", "u8 kind:3", "u8 rest:4", "dummy8 pad[3]", "u16 count", "s16 count2", "fixstr label[6]", "b32 isOn", "u32 mask"]),
        ("MOVE_ST", ["s32 oldRef -2", "s32 newRef 2-", "u8 flag:1", "u8 more:2 2-", "u8 bits:5", "u8 mode", "s16 speed", "f32 rate 3-", "s32 oldRef_2 -3", "s32 other", "s32 oldRef_2nd 3-"]),
        ("TYPE_ST", ["s16 value -2", "u16 value 2-", "u8 dup", "s8 small", "f64 big", "angle32 angle", "dummy8 bytes[4] -3", "dummy8 bytes[6] 3-", "fixstrW name[4]", "u8 tail"]),
        ("SIZE_ST", ["s32 first", "f32 gone -2", "f32 gone2 -2", "u32 added 2-", "s32 filled 2-", "u8 unused -3", "u8 unused2 -3", "s16 end"]),
        // Where a value went isn't clear, but for `ref`, whose name says it
        ("SPLIT_ST", ["s32 split -2", "s32 half 2-", "s32 other 2-", "s16 left -3", "s16 right -3", "s16 joined 3-", "s32 ref -3", "s32 ref_new 3-", "s32 copy 3-", "u8 last"]),
        ("OLD_ST", ["s32 a", "u16 b", "u16 c", "f32 d"]),
        ("NEW_ST", ["s32 a", "u16 b", "u16 c", "f32 d", "u32 e"])
    ];

    /// <summary>`-2` is a field until version 2, `2-` one from there on.</summary>
    private static string Xml(string type, string[] fields)
    {
        static string Field(string text)
        {
            var parts = text.Split(' ');
            var number = parts.Length > 2 ? Versions[int.Parse(parts[2].Trim('-')) - 1] : 0;
            var gate = number == 0 ? "" : parts[2].StartsWith('-') ? $" RemovedVersion=\"{number}\"" : $" FirstVersion=\"{number}\"";
            return $"<Field Def=\"{parts[0]} {parts[1]}\"{gate} />";
        }
        return $"<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<PARAMDEF XmlVersion=\"2\"><ParamType>{type}</ParamType><DataVersion>1</DataVersion><BigEndian>False</BigEndian>"
            + $"<Unicode>True</Unicode><FormatVersion>203</FormatVersion><Fields>{string.Concat(fields.Select(Field))}</Fields></PARAMDEF>";
    }

    private static PARAMDEF ReadDef(string xml)
    {
        var path = Path.GetTempFileName();
        File.WriteAllText(path, xml);
        var def = PARAMDEF.XmlDeserialize(path, true);
        File.Delete(path);
        return def;
    }

    /// <summary>The three versions and the project.</summary>
    private byte[][] Regulations()
    {
        var binders = Enumerable.Range(0, 4).Select(i => new BND4 { Version = Versions[i % 3].ToString() }).ToArray();
        void Add(int binder, string name, byte[] data) =>
            binders[binder].Files.Add(new BinderFile(Binder.FileFlags.Flag1, binders[binder].Files.Count, $"N:/GAME/{name}.param", data));

        for (var i = 0; i < Count; i++)
        {
            var name = $"P{i:00}";
            var type = Defs[i % 6].Type;
            // Changes in nearly all rows are only looked for in params with 20 of them
            var oldest = NewParam(type, i % 9 == 0 ? 40 : random.Next(0, 8));
            var middle = Next(oldest, type == "OLD_ST" && i % 4 == 1 ? "NEW_ST" : type, 1);
            var newest = Next(middle, middle.ParamType, 2);
            var project = i % 10 == 9 ? oldest : Changed(oldest, 0, random.Next(2, 12));
            Param[] all = [oldest, middle, newest, project];
            for (var binder = 0; binder < 4; binder++)
            {
                var isMissing = i switch
                {
                    3 => binder is 1 or 2,
                    4 => binder is 0 or 3,
                    5 => binder is 2,
                    6 => binder is 0 or 1 or 3,
                    7 => binder is 3,
                    8 => binder is 0 or 1 or 2,
                    _ => false
                };
                var data = all[binder].Write();
                // Can't be read in the oldest version, and in the newest
                if (i == 13 && binder is 0 or 3 || i == 14 && binder is 2)
                    data = data[..40];
                if (!isMissing)
                    Add(binder, name, data);
            }
        }
        return binders.Select(b => b.Write()).ToArray();
    }

    private Param NewParam(string type, int rows)
    {
        var param = Empty(type, 0);
        param.Format2D = Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | Param.FormatFlags1.OffsetParamType;
        param.Format2E = Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04;
        param.ParamdefFormatVersion = 203;
        for (var i = 0; i < rows; i++)
        {
            var row = new Param.Row(random.Next(0, rows * 2) * 10, Name(), param);
            foreach (var column in param.Columns)
                if (random.Next(3) > 0)
                    SetValue(row, column, random.Next(5) == 0);
            if (param["right"] is { } right)
                right.SetValue(row, param["left"].GetValue(row));
            param.AddRow(row);
        }
        // Rows with the same ID need not be beside each other, and IDs not in order
        return random.Next(6) == 0 ? param : Ordered(param, param.Rows.OrderBy(r => r.ID));
    }

    private Param Empty(string type, int version) => new(defs[type], false, Versions[version]) { ParamType = type };

    private static Param Ordered(Param param, IEnumerable<Param.Row> rows)
    {
        var result = Like(param);
        foreach (var row in rows.ToList())
            result.AddRow(new Param.Row(row, result));
        return result;
    }

    private static Param Like(Param param)
    {
        var result = new Param(param);
        result.ClearRows();
        return result;
    }

    /// <summary>The next version of a param: with its layout, and some changes.</summary>
    private Param Next(Param older, string type, int version)
    {
        var empty = Empty(type, version);
        empty.Format2D = older.Format2D;
        empty.Format2E = older.Format2E;
        empty.ParamdefFormatVersion = older.ParamdefFormatVersion;
        var moves = new Dictionary<string, string>
        {
            ["newRef"] = "oldRef", ["oldRef_2nd"] = "oldRef_2", ["half"] = "split", ["other"] = "split", ["joined"] = "left", ["ref_new"] = "ref", ["copy"] = "ref"
        };
        var filled = random.Next(3) == 0;
        foreach (var row in older.Rows)
        {
            var next = new Param.Row(row.ID, row.Name, empty);
            foreach (var column in empty.Columns)
            {
                var from = older.Columns.FirstOrDefault(c => c.Def.InternalName == column.Def.InternalName && RegulationFields.SameShape(c, column))
                    ?? (moves.TryGetValue(column.Def.InternalName, out var name) ? older[name] : null);
                if (from != null)
                    column.SetValue(next, from.GetValue(row));
                else if (column.Def.InternalName is "filled" or "rate" && (filled || random.Next(3) > 0))
                    column.SetValue(next, Convert.ChangeType(-1, column.ValueType));
            }
            empty.AddRow(next);
        }
        if (empty.Rows.Count >= 20 && empty.Columns.FirstOrDefault(c => c.Def.InternalName is "count" or "other" or "end" or "a") is { } field)
        {
            // Nearly all rows get another value
            foreach (var row in empty.Rows.Skip(1))
                field.SetValue(row, Convert.ChangeType(version * 7, field.ValueType));
        }
        return random.Next(4) == 0 ? empty : Changed(empty, version, random.Next(0, 10));
    }

    /// <summary>With some rows changed, added, removed, renamed or in another order.</summary>
    private Param Changed(Param param, int version, int changes)
    {
        var rows = param.Rows.Select(r => new Param.Row(r, param)).ToList();
        for (var i = 0; i < changes; i++)
        {
            // Mostly the same few rows and fields, so that the project and the game change the same ones
            var at = random.Next(random.Next(3) > 0 ? Math.Min(rows.Count + 1, 3) : rows.Count + 1);
            var row = at < rows.Count ? rows[at] : null;
            var column = param.Columns[random.Next(random.Next(3) > 0 ? 3 : param.Columns.Count)];
            switch (random.Next(14))
            {
                case 0 when row != null:
                    rows.RemoveAt(at);
                    break;
                case 1 when row != null:
                    row.Name = Name();
                    break;
                case 2 when row != null:
                    rows.Insert(random.Next(2) == 0 ? at : rows.Count, new Param.Row(row, param) { Name = Name() });
                    break;
                case 3 or 4:
                    // Few IDs, so that the project and the game can both add one
                    var added = new Param.Row(random.Next(0, 5) * 10 + 5, Name(), param);
                    SetValue(added, column, false);
                    rows.Insert(at, added);
                    break;
                case 5 when row != null && random.Next(3) == 0:
                    rows.RemoveAt(at);
                    rows.Insert(random.Next(rows.Count + 1), row);
                    break;
                case 6 when row != null:
                    var data = row.GetRawData();
                    data[random.Next(data.Length)] = (byte)random.Next(256);
                    row.SetRawData(data);
                    break;
                default:
                    if (row != null)
                        SetValue(row, column, random.Next(4) == 0);
                    break;
            }
        }
        return Ordered(param, rows);
    }

    private string Name() => random.Next(6) switch { 0 => null, 1 => "", 2 => "剣 +'<1>", 3 => "Sword", _ => $"Row {random.Next(5)}" };

    private void SetValue(Param.Row row, Param.Column column, bool isRare)
    {
        object value = column.Def.DisplayType switch
        {
            PARAMDEF.DefType.f32 or PARAMDEF.DefType.angle32 => isRare
                ? BitConverter.UInt32BitsToSingle(random.Next(2) == 0 ? 0xFFFFFFFF : (uint)random.NextInt64(1L << 32))
                : Pick(0f, -0f, 1f, 0.1f, 1.5f, 1e10f, 1e-7f),
            PARAMDEF.DefType.f64 => isRare ? BitConverter.Int64BitsToDouble(random.NextInt64()) : Pick(0.0, -0.0, 0.1, 1e300, double.NaN, double.PositiveInfinity),
            PARAMDEF.DefType.fixstr => Pick("", "a", "ab\"c", "abcdef"),
            PARAMDEF.DefType.fixstrW => Pick("", "é", "剣b", "abcd"),
            PARAMDEF.DefType.dummy8 => Enumerable.Range(0, column.Def.ArrayLength).Select(_ => (byte)random.Next(isRare ? 256 : 2)).ToArray(),
            _ when column.IsBitField => Convert.ChangeType(random.Next(1 << column.Def.BitSize), column.ValueType),
            _ when column.ValueType == typeof(byte[]) => Enumerable.Range(0, column.Def.ArrayLength).Select(_ => (byte)random.Next(3)).ToArray(),
            _ when column.ValueType == typeof(byte) => (byte)random.Next(isRare ? 256 : 3),
            _ when column.ValueType == typeof(sbyte) => (sbyte)random.Next(-2, 2),
            _ when column.ValueType == typeof(ushort) => (ushort)random.Next(isRare ? 65536 : 3),
            _ when column.ValueType == typeof(uint) => (uint)random.Next(isRare ? int.MaxValue : 3),
            _ when column.ValueType == typeof(short) => (short)random.Next(-2, isRare ? 30000 : 2),
            _ => random.Next(-2, isRare ? int.MaxValue : 2)
        };
        column.SetValue(row, value);
    }

    private T Pick<T>(params T[] values) => values[random.Next(values.Length)];

    /// <summary>Which diffs lead from a version to another: `from-to` of each diff, the versions, and their indices or the version that none leads to.</summary>
    private IEnumerable<string> Chains()
    {
        for (var i = 0; i < 60; i++)
        {
            var diffs = Enumerable.Range(0, random.Next(0, 12)).Select(_ =>
            {
                var from = random.Next(1, 8);
                return new RegulationDiff { FromVersion = (ulong)from, ToVersion = (ulong)random.Next(from + 1, 9) };
            }).ToList();
            var (first, last) = ((ulong)random.Next(1, 5), (ulong)random.Next(4, 9));
            var chain = RegulationUpgradeChain.FindChain(diffs, first, last, out var missing);
            var result = chain == null ? $"missing {missing}" : string.Join(' ', chain.Select(d => diffs.FindIndex(o => ReferenceEquals(o, d))));
            yield return $"{string.Join(' ', diffs.Select(d => $"{d.FromVersion}-{d.ToVersion}"))};{first};{last};{result}";
        }
    }
}
