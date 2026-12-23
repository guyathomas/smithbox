using System.Collections;
using System.Drawing;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.MetadataEditor;
using StudioCore.Interface;

namespace Smithbox.Parity.MapQueryCoreFixtures;

/// <summary>
/// What the map search and the mass edit do: the fields of every kind of entry, how values are compared and changed,
/// what searches find in a small project, and the files a mass edit writes. The maps are those of sb-msb's fixtures,
/// which have every kind of entry. Long lists are written as a hash.
/// </summary>
public sealed class MapQueryCore : IFixtureGenerator
{
    private const BindingFlags All =
        BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;

    public string Crate => "sb-maps";

    private Fixtures _fixtures;

    private static readonly (ProjectType Game, string[] Files)[] Maps =
    [
        (ProjectType.DES, ["des/full", "des/names", "des/branches"]),
        (ProjectType.DS1, ["ds1/full", "ds1/names", "ds1/branches"]),
        (ProjectType.DS2S, ["ds2/le/full", "ds2/le/names", "ds2/scholar/full", "ds2/scholar/branches"]),
        (ProjectType.BB, ["bb/full", "bb/names", "bb/branches"]),
        (ProjectType.DS3, ["ds3/full", "ds3/names", "ds3/branches"]), (ProjectType.SDT, ["sdt/full", "sdt/names"]),
        (ProjectType.ER, ["er/full", "er/names", "er/versions"]),
        (ProjectType.NR, ["nr/full", "nr/names", "nr/versions"]),
        (ProjectType.AC6, ["ac6/full", "ac6/names", "ac6/branches"]),
        (ProjectType.DB_NT, ["db_nt/full", "db_nt/names"]),
    ];

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        _fixtures = fixtures;

        var data = Path.GetFullPath(Path.Join(Repository, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        LOC.Setup();
        LOC.Load();

        Numbers();
        Comparisons();
        Operations();

        var temp = Directory.CreateTempSubdirectory("MapQueryCore").FullName;
        try
        {
            Fields(temp);
            Searches(temp);
            Edits(temp);
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private void Write(string name, object value) => _fixtures.Json($"query_core/{name}.json", value);

    private static string Hash(ReadOnlySpan<byte> data)
    {
        var hash = 0xcbf29ce484222325UL;
        foreach (var b in data)
            hash = (hash ^ b) * 0x100000001b3UL;
        return hash.ToString("x16");
    }

    private static string Hash(IEnumerable<string> lines) => Hash(Encoding.UTF8.GetBytes(string.Join("\n", lines)));

    // ---- Values ----

    private enum Small : byte { None, One, Two, Four = 4, Last = 255 }

    private enum Wide : uint { Zero, First, None = 0xFFFFFFFF }

    private enum Signed : short { Minus = -1, Zero, Plus }

    private static readonly Type[] Enums = [typeof(Small), typeof(Wide), typeof(Signed)];

    private static readonly Type[] Types =
    [
        typeof(sbyte), typeof(byte), typeof(short), typeof(ushort), typeof(int), typeof(uint), typeof(long),
        typeof(ulong), typeof(float), typeof(double),
        typeof(bool), typeof(string), typeof(Vector2), typeof(Vector3), typeof(Vector4), typeof(Color), .. Enums
    ];

    /// <summary>A value from the text that the fixture has for it. Only a string can be null.</summary>
    private static object Parse(Type type, string text)
    {
        float[] Parts() => text.Split(", ").Select(t => float.Parse(t, CultureInfo.InvariantCulture)).ToArray();
        if (type == typeof(string))
            return text;
        if (type.IsEnum)
            return Enum.ToObject(type, long.Parse(text));
        if (type == typeof(Vector2))
            return new Vector2(Parts());
        if (type == typeof(Vector3))
            return new Vector3(Parts());
        if (type == typeof(Vector4))
            return new Vector4(Parts());
        if (type == typeof(Color) && Parts() is var c)
            return Color.FromArgb((int)c[3], (int)c[0], (int)c[1], (int)c[2]);
        return Convert.ChangeType(text, type, CultureInfo.InvariantCulture);
    }

    private static readonly MsbQueryMatcher Matcher = new(null);

    private static MsbQueryField Field(string type, string text)
    {
        var valueType = Types.First(t => t.Name == type);
        return (MsbQueryField)typeof(MsbQueryMatcher).GetMethod("CreateField", All)
            .Invoke(Matcher, ["Field", null, valueType, Parse(valueType, text), null, null, -1]);
    }

    private static readonly string[] NumberTexts =
    [
        "", " ", "0", "1", "-1", "+1", "--1", "+-1", "1.5", ".5", "5.", ".", "-.5", "-", "+", "1e5", "1E+5", "1e-5",
        "1e", "1e+", "e5", ".e5", "1.e5", "1e5.0", "1 000", "1,000", "1_000", " 7 ", "\t7\n",
        "7\0", "7\0\0", "7 \0", "7\0 ", "\07", "\u00a07\u3000", "0x10", "10h", "1f", "1d", "१", "１", "true", "True",
        "TRUE", " false ", "False\0", "\0true", "t", "yes", "NaN", "nan", "-NaN", "+nan", "- NaN", "Infinity",
        "infinity",
        "INFINITY", "+Infinity", "-Infinity", "-infinity", "inf", "-inf", "+inf", "∞", "-∞", "Infinit", "1e308",
        "1.7976931348623157e308", "1.7976931348623159e308", "1e309", "-1e309", "1e400", "4.9e-324", "2e-324", "1e-400",
        "1e99999999999999999999", "0e99999999999999999999", "1e-99999999999999999999", "9007199254740993",
        "9223372036854775807", "18446744073709551615", "340282346638528859811704183484516925440", "0.1",
        "0.30000000000000004",
        "00012", "-0", "1\u00002", "−1", "1'000", "(1)", "$1", "1%", "1;2", "123456789012345678901234567890.123456789"
    ];

    private void Numbers()
    {
        var random = new Random(1);
        var singles = new List<uint>();
        foreach (var value in new[]
                 {
                     0f, -0f, 1, -1, 0.1f, 0.5f, 100, 123456.7f, 1234567, 9999999, 10000000, 12345678, 16777216,
                     99999990, 100000000, 123456792, 1e15f, 1e16f, 0.001f, 0.0001f, 0.00012345f, 0.00001f,
                     0.000099999f, 1e-10f, float.MaxValue,
                     float.MinValue, float.Epsilon, 1.17549435E-38f, float.NaN, float.PositiveInfinity,
                     float.NegativeInfinity, 3.14159274f, 33.3333321f, 65504, 1.0000001f, 4294967296, 5.0E+07f,
                     2.5e-5f
                 })
            singles.Add(BitConverter.SingleToUInt32Bits(value));
        for (var i = 0; i < 200; i++)
            singles.Add((uint)random.NextInt64(1L << 32));
        for (var i = 0; i < 200; i++)
        {
            var value = (random.NextDouble() - 0.5) * Math.Pow(10, random.Next(-6, 12));
            singles.Add(BitConverter.SingleToUInt32Bits((float)value));
        }

        var doubles = new List<ulong>();
        foreach (var value in new[]
                 {
                     0d, -0d, 0.1, 1e14, 1e15, 1e16, 123456789012345, 1234567890123456, 12345678901234567, 0.0001,
                     0.00001, 0.30000000000000004, double.MaxValue, double.Epsilon, double.NaN,
                     double.NegativeInfinity, 1e100, 1.5e-7, 100000
                 })
            doubles.Add(BitConverter.DoubleToUInt64Bits(value));
        for (var i = 0; i < 100; i++)
            doubles.Add((ulong)random.NextInt64(long.MinValue, long.MaxValue));

        Write("numbers", new
        {
            Singles = singles
                .Select(bits => $"{bits:x8} {MsbQueryMatcher.FormatValue(BitConverter.UInt32BitsToSingle(bits))}"),
            Doubles = doubles
                .Select(bits => $"{bits:x16} {MsbQueryMatcher.FormatValue(BitConverter.UInt64BitsToDouble(bits))}"),
            // A text and the bits of its number, or null
            Parsed = NumberTexts.Select(t => new[]
            {
                t, MsbQueryMatcher.TryParseNumber(t, out var number)
                    ? BitConverter.DoubleToUInt64Bits(double.IsNaN(number) ? double.NaN : number).ToString("x16")
                    : null
            }),
            Lists = new[] { "", "1", "1,2", "1, 2 ,3", "1,", ",", "1,,2", "a,1", "1,a", "true,False", "1;2", " ,1",
                "NaN, Infinity" }
                .Select(t => new { Text = t, Numbers = MsbQueryMatcher.ParseNumbers(t) })
        });
    }

    private static object EnumTypes() => Enums.Select(e => new
    {
        e.Name, Repr = Enum.GetUnderlyingType(e).Name,
        Options = Enum.GetValues(e).Cast<object>().ToDictionary(v => v.ToString(), v => Convert.ToInt64(v))
    });

    private static readonly (string Type, string[] Values)[] Compared =
    [
        ("Byte", ["0", "1", "10", "255"]), ("Int32", ["0", "1", "-5", "100", "1000000", "-1"]),
        ("UInt32", ["4294967295"]), ("Int64", ["9007199254740993", "9223372036854775807"]),
        ("UInt64", ["18446744073709551615"]),
        ("Single", ["0", "-0", "1", "1.5", "0.1", "100", "1E+20", "NaN", "Infinity", "-Infinity", "16777217"]),
        ("Double", ["0.1", "1E+300"]), ("Boolean", ["True", "False"]),
        ("String",
        [
            null, "", " ", "abc", "Abc Def", "10", "1,2", "true", " 5 ", "NaN", "m10_00_00_00", "a+b", "1.50", "Straße",
            "ᾼſı"
        ]),
        ("Vector2", ["1, 2", "0, 0"]),
        ("Vector3", ["1, 2, 3", "1, 1, 1", "0.1, 0, -5", "NaN, 1, 2"]), ("Vector4", ["1, 2, 3, 4"]),
        ("Color", ["1, 2, 3, 4", "255, 0, 0, 255"]), ("Small", ["1", "2", "3", "255"]), ("Wide", ["4294967295", "7"]),
        ("Signed", ["-1", "1"])
    ];

    private static readonly string[] ComparedWith =
    [
        null, "", " ", "0", "1", "1.0", "01", "1e0", "+1", "-1", "-5", "5", "0.1", "1.5", "1,2", "1, 2", "1,2,3",
        "1, 2,3 ", "1,1,1", "1,1", "1,2,3,4", "2", "10", "100", "true", "True", "false", "abc", "ABC", " abc ",
        "abc def",
        "abc|10", "!abc", "!1", "a+b", "a", "NaN", "nan", "Infinity", "-Infinity", "∞", "1 2", "1,", ",", "255",
        "4294967295", "9007199254740992", "9223372036854775808", "1e20", "100000000000000000000", "1e400", "16777216",
        "One", "one", "None", "minus", "one|two", "(1)", "M10_00", "m10+00", "STRASSE", "straße", "1.50", "ᾳſı",
        "ᾼSI"
    ];

    private static readonly (string, string)[] Ranges =
    [
        ("0", "1"), ("1", "0"), ("1", ""), ("", "1"), (null, "1"), ("1", null), ("", ""), ("a", "b"), ("a", "1"),
        ("1", "a"), ("-5", "5"), ("0.1", "0.1"), (" 1 ", " 2 "), ("NaN", "1"), ("1", "NaN"), ("NaN", ""),
        ("-Infinity", "Infinity"), ("1,2", "3"),
        ("true", "5"), ("99", "101"), ("1e19", "1e21"), ("0", "4294967295")
    ];

    private void Comparisons()
    {
        var fields = Compared.SelectMany(c => c.Values.Select(v => Field(c.Type, v))).ToArray();
        string Against(MsbQueryComparison comparison, string value, string value2, bool exact)
        {
            var matches = fields.Select(f => MsbQueryMatcher.Compare(comparison, value, value2, exact, f));
            return string.Concat(matches.Select(m => m ? '1' : '0'));
        }
        var comparisons = Enum.GetValues<MsbQueryComparison>().Where(c => c != MsbQueryComparison.Between).ToArray();
        Write("comparisons", new
        {
            Enums = EnumTypes(),
            Values = Compared.SelectMany(c => c.Values.Select(v =>
            {
                var field = Field(c.Type, v);
                return new[] { c.Type, v, field.ValueText, field.EnumName, field.Shown };
            })),
            // A digit for each value. "!" is for the exact ones
            Cases = ComparedWith.Select(text => new
            {
                Text = text,
                Matches = comparisons.SelectMany(c => new[] { (c, false), (c, true) })
                    .ToDictionary(c => $"{c.Item1}{(c.Item2 ? "!" : "")}", c => Against(c.Item1, text, null, c.Item2))
            }),
            Ranges = Ranges.Select(r => new[]
            {
                r.Item1, r.Item2, Against(MsbQueryComparison.Between, r.Item1, r.Item2, false)
            })
        });
    }

    // ---- Operations ----

    /// <summary>Gives the same numbers in the same order each time.</summary>
    private sealed class FixedRandom(double[] numbers) : Random
    {
        private int _next;

        public override double NextDouble() => numbers[_next++ % numbers.Length];
    }

    private static readonly double[][] Drawn = [[0, 0.25, 0.5, 0.75], [0.9999999999999999, 0.1], [0.5]];

    private static readonly (string Type, string[] Values)[] Edited =
    [
        ("SByte", ["0", "-128", "127", "3"]), ("Byte", ["0", "255", "7"]), ("Int16", ["-32768", "5"]),
        ("UInt16", ["0", "65535"]), ("Int32", ["0", "-5", "2147483647", "-2147483648"]),
        ("UInt32", ["0", "4294967295"]),
        ("Int64", ["0", "9007199254740993", "9223372036854775807", "-9223372036854775808"]),
        ("UInt64", ["0", "18446744073709551615"]),
        ("Single", ["0", "-0", "0.1", "-2.5", "3.4028235E+38", "NaN", "Infinity"]), ("Double", ["0.1", "1E+308"]),
        ("Vector2", ["1, -2"]), ("Vector3", ["0.1, 0, -5", "NaN, 1, 2"]), ("Vector4", ["1, 2, 3, 3.4028235E+38"]),
        ("Boolean", ["True", "False"]), ("Small", ["1", "3"]), ("Wide", ["4294967295"]), ("Signed", ["0"]),
        ("String", [null, "", "abc abc", "A{0}b"]), ("Color", ["1, 2, 3, 4"])
    ];

    private static readonly string[] Operands =
    [
        null, "", " ", "0", "1", "-1", "2", "0.5", "1.5", "2.5", "-0.5", "-2.5", "0.49999999999999994", "255", "256",
        "127.5", "-128.5", "1e10", "9223372036854775807", "9223372036854775808", "18446744073709551616", "3.4028235e38",
        "3.4028236e38", "1e39", "1e308", "NaN", "Infinity", "-0", "abc", "true", " 3 ", "1,2", "1, 2, 3", "1,2,3,4",
        "2,0"
    ];

    private static readonly (string, string)[] TwoOperands =
    [
        ("1", "3"), ("3", "1"), ("0", "0"), ("0.2", "0.8"), ("1.5", "1.6"), ("-3", "-1"), ("250", "260"), ("a", "1"),
        ("1", "a"), ("", ""), (null, null), ("NaN", "1"), ("0", "Infinity"), ("-1e10", "1e10"), ("true", "2"),
        ("0", "1e39")
    ];

    private static readonly string[] TextOperands = [null, "", "abc", "B", " a", "{1}", "ä"];

    private static readonly (string, string)[] Replacements =
    [
        ("abc", "x"), ("abc", null), ("ABC", "x"), (null, "x"), ("", "x"), (" ", ""), ("b", "bb")
    ];

    private static readonly string[] Flags = [null, "", "true", "FALSE", " True ", "1", "0", "2", "yes", "-1", "01"];

    private static readonly string[] EnumTexts =
    [
        null, "", " ", "One", "one", " TWO ", "None", "NoName", "0", "1", "3", "255", "256", "-1", "-2", "+1",
        "4294967295", "4294967296", "65535", "65536", "32768", "-32768", "-32769", "99999999999999999999", "One, Two",
        "one,two", "One,", ",One", "One,3", "1,2", "1.0", "Plus", "first", "1 ", "0x1"
    ];

    private void Operations()
    {
        var reasons = new List<string>();
        var random = new[] { MsbMassEditOperator.SetRandom, MsbMassEditOperator.AddRandom };
        var results = new List<object>();
        foreach (var (type, values) in Edited)
        {
            var valueType = Types.First(t => t.Name == type);
            var kind = MsbMassEditStep.GetKind(valueType);
            foreach (var value in values)
            {
                foreach (var op in Enum.GetValues<MsbMassEditOperator>())
                {
                    var isAllowed = MsbMassEditStep.GetOperators(kind).Contains(op)
                        && kind != MsbMassEditFieldKind.Unsupported;
                    IEnumerable<(string, string)> operands = (kind, op) switch
                    {
                        _ when !isAllowed => [("1", "2")],
                        (_, MsbMassEditOperator.Toggle) => [("", "")],
                        (_, MsbMassEditOperator.SetRandom or MsbMassEditOperator.AddRandom) => TwoOperands,
                        (MsbMassEditFieldKind.Text, MsbMassEditOperator.Replace) => Replacements,
                        (MsbMassEditFieldKind.Text, _) => TextOperands.Select(t => (t, (string)null)),
                        (MsbMassEditFieldKind.Bool, _) => Flags.Select(t => (t, (string)null)),
                        (MsbMassEditFieldKind.Enum, _) => EnumTexts.Select(t => (t, (string)null)),
                        _ => Operands.Select(t => (t, (string)null)),
                    };
                    var drawn = random.Contains(op) ? Drawn : Drawn[..1];
                    string Applied(MsbMassEditStep step)
                        => string.Join(" / ", drawn.Select(numbers => Apply(valueType, value, step, numbers, reasons)));
                    results.Add(new
                    {
                        Type = type, Value = value, Operator = op,
                        Results = string.Join("\n", operands.Select(o => Applied(new("Field", op, o.Item1, o.Item2))))
                    });
                }
            }
        }
        double[] floats =
        [
            0.5, 1.5, 2.5, -0.5, -1.5, 0.49999999999999994, 4503599627370495.5, 4503599627370496.5, 4503599627370497,
            9007199254740993, 1e300, double.MaxValue, -1e-300, double.NaN
        ];
        string Convert(Type type, double number) => MsbMassEditStep.TryConvertNumber(type, number, out var result,
            out var reason) ? MsbMassEditPlanner.FormatValue(result) : reason;
        var numeric = Types.Where(t => MsbMassEditStep.GetKind(t) == MsbMassEditFieldKind.Number);
        Write("operations", new
        {
            Enums = EnumTypes(), Drawn, Operands, TwoOperands = TwoOperands.Select(Pair), TextOperands,
            Replacements = Replacements.Select(Pair), Flags, EnumTexts,
            Operators = Enum.GetValues<MsbMassEditFieldKind>()
                .ToDictionary(k => k.ToString(), MsbMassEditStep.GetOperators),
            Kinds = Types.ToDictionary(t => t.Name, MsbMassEditStep.GetKind),
            Floats = floats.Select(BitConverter.DoubleToUInt64Bits).Select(b => b.ToString("x16")),
            Rounded = numeric.Select(type => string.Join("|", floats.Select(f => Convert(type, f)))),
            Reasons = reasons, Results = results
        });
    }

    private static string[] Pair((string, string) pair) => [pair.Item1, pair.Item2];

    /// <summary>The value after a step, or "!" and the number of the reason why there is none.</summary>
    private static string Apply(Type type, string text, MsbMassEditStep step, double[] numbers, List<string> reasons)
    {
        if (!step.TryApply(type, Parse(type, text), new FixedRandom(numbers), out var result, out var reason))
        {
            if (!reasons.Contains(reason))
                reasons.Add(reason);
            return $"!{reasons.IndexOf(reason)}";
        }
        if (result != null && result.GetType() != type)
            throw new InvalidOperationException($"{type} became {result.GetType()}");
        return MsbMassEditPlanner.FormatValue(result);
    }

    // ---- Fields ----

    private static string Repository => typeof(MapQueryCore).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
        .First(a => a.Key == "ProjectDirectory").Value;

    private static byte[] MapFile(string name)
        => File.ReadAllBytes(Path.Join(Repository, "..", "crates", "sb-msb", "tests", "fixtures", $"{name}.msb"));

    private static ProjectEntry Open(ProjectType game, string folder)
    {
        Directory.CreateDirectory(Path.Join(folder, "project"));
        Directory.CreateDirectory(Path.Join(folder, "game"));
        var project = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor
            {
                ProjectName = "Test", ProjectType = game,
                ProjectPath = Path.Join(folder, "project"), DataPath = Path.Join(folder, "game")
            }
        };
        project.VFS = new ProjectVFS(project);
        project.VFS.Initialize();
        project.Handler = new ProjectEditorHandler(project);
        project.Handler.ProjectData = new ProjectData(project);
        project.Handler.MapData = new MapData(project);
        project.Handler.MapData.PrimaryBank = new MapBank("Primary", project, project.VFS.FS);
        return project;
    }

    private static string Line(MsbQueryField field) => string.Join("|", field.Path, field.Name, field.DisplayName,
        field.ValueText, field.Shown, field.ValueType.Name, MsbMassEditStep.GetKind(field.ValueType),
        $"{field.Owner.GetType().FullName}.{field.Property.Name}[{field.Index}]");

    /// <summary>What is known of a few fields, in each form that names can have.</summary>
    private static void AddMeta(MsbMeta meta)
    {
        void Add(string type, params (string Field, MapEntityPropertyFieldMeta Meta)[] fields)
        {
            foreach (var field in fields)
                field.Meta.IsEmpty = false;
            var known = fields.ToDictionary(f => f.Field, f => f.Meta);
            meta._MsbMetas.Add(type, new MapEntityPropertyMeta { IsEmpty = false, Fields = known });
        }
        Add("Part_Enemy", ("NPCParamID", new() { AltName = "NPC Param" }), ("ThinkParamID", new() { AltName = "" }),
            ("EntityGroupIDs", new() { AltName = "Groups" }));
        Add("Part_Part", ("EntityID", new() { AltName = "Entity ID" }), ("InstanceID", new() { IndexProperty = true }),
            ("EntityGroupIDs", new() { AltName = "Not this" }), ("Position", new() { AltName = "Place" }));
        Add("Region_Region", ("RegionID", new() { IndexProperty = true, AltName = "Region" }),
            ("EntityID", new() { AltName = "Entity ID" }));
        Add("MSB_Shape", ("Radius", new() { AltName = "Size" }));
        Add("Event_PatrolInfo", ("WalkRegionNames", new() { AltName = "Way" }));
    }

    private void Fields(string temp)
    {
        var files = new Dictionary<string, object>();
        foreach (var (game, names) in Maps)
        {
            var project = Open(game, Path.Join(temp, $"fields-{game}"));
            project.Handler.MapData.Meta = new MsbMeta(project);
            project.Handler.MapData.Meta.Setup().Wait();
            var withMeta = new MsbQueryMatcher(project);
            foreach (var name in names)
            {
                var msb = MsbGameAdapter.For(game).Read(MapFile(name));
                files.Add(name, new
                {
                    Game = game,
                    // The entry, how many fields it has, their hash and that with what is known of them
                    Entries = Matcher.GetEntries("map", msb).Select(e =>
                    {
                        var fields = Matcher.GetFields(e.Object);
                        var known = name.EndsWith("full") ? Hash(withMeta.GetFields(e.Object).Select(Line)) : "";
                        var hash = Hash(fields.Select(Line));
                        return $"{e.Category} {e.Index} {e.TypeName} {e.Name}|{fields.Count}|{hash}|{known}";
                    })
                });
            }
        }
        Write("fields", files);

        // Some whole lists, with what is known of a few fields
        var er = Open(ProjectType.ER, Path.Join(temp, "fields"));
        er.Handler.MapData.Meta = new MsbMeta(er);
        AddMeta(er.Handler.MapData.Meta);
        var matcher = new MsbQueryMatcher(er);
        var entries = matcher.GetEntries("map", MsbGameAdapter.For(ProjectType.ER).Read(MapFile("er/full")));
        string[] shown = ["Enemy", "PatrolInfo", "Sound", "Other"];
        Write("lists", new
        {
            Meta = entries.SelectMany(e => Owners(e.Object)).Distinct()
                .SelectMany(type => type.GetProperties().Select(p => (type, p.Name)))
                .Select(p => (p.type, p.Name, Meta: er.Handler.MapData.Meta.GetFieldMeta(p.Name, p.type)))
                .Where(p => p.Meta.AltName != "" || p.Meta.IndexProperty)
                .Select(p => $"{p.type.FullName}|{p.Name}|{p.Meta.AltName}|{p.Meta.IndexProperty}"),
            Lists = entries.Where(e => e.Index % 2 == 1 && shown.Contains(e.TypeName))
                .Select(e => new
                {
                    Entry = $"{e.Category} {e.Index} {e.TypeName} {e.Name}",
                    Fields = matcher.GetFields(e.Object).Select(Line)
                }),
        });
    }

    /// <summary>The types of the objects that have the fields of an object.</summary>
    private static IEnumerable<Type> Owners(object obj) => Matcher.GetFields(obj).Select(f => f.Owner.GetType())
        .Append(obj.GetType());

    // ---- Searches ----

    private static void AddMap(ProjectEntry project, string name, byte[] data)
    {
        var entry = MapEntry(project, name);
        if (data != null)
        {
            var path = Path.Join(project.Descriptor.DataPath, entry.Path);
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            File.WriteAllBytes(path, data);
        }
        var bank = project.Handler.MapData.PrimaryBank;
        bank.Maps.Add(entry, new MapWrapper(project, entry, bank.TargetFS));
    }

    private static FileDictionaryEntry MapEntry(ProjectEntry project, string name)
    {
        var (folder, extension) = project.Descriptor.ProjectType switch
        {
            ProjectType.DES or ProjectType.DS2S => ($"/map/{name}", "msb"),
            ProjectType.DS1 => ("/map/MapStudio", "msb"),
            _ => ("/map/mapstudio", "msb.dcx")
        };
        return new()
        {
            Filename = name, Folder = folder, Path = $"{folder}/{name}.{extension}", Extension = extension.Split('.')[0]
        };
    }

    private static MsbQueryRunner Runner(ProjectEntry project)
    {
        // The view would draw, so only the part is made that the edit looks at
        var view = (MapEditorView)RuntimeHelpers.GetUninitializedObject(typeof(MapEditorView));
        view.Selection = new MapSelection(view, project);
        return new MsbQueryRunner(view, project);
    }

    private static MsbQueryRun Run(ProjectEntry project, IMsbQueryFilter filter, int max)
    {
        var bank = project.Handler.MapData.PrimaryBank;
        var adapter = MsbGameAdapter.For(project.Descriptor.ProjectType);
        var runner = Runner(project);
        var run = new MsbQueryRun { MaxResults = max };
        var sources = bank.Maps.OrderBy(m => m.Key.Filename)
            .Select(m => new MsbQuerySource(m.Key.Filename, runner.GetMapAlias(m.Key.Filename), m.Key, null)).ToList();
        Type[] parameters =
        [
            typeof(MsbQueryRun), typeof(MsbQueryMatcher), typeof(MsbGameAdapter),
            typeof(Andre.IO.VFS.VirtualFileSystem), typeof(IMsbQueryFilter), typeof(List<MsbQuerySource>),
            typeof(CancellationToken)
        ];
        object[] arguments =
        [
            run, new MsbQueryMatcher(project), adapter, bank.TargetFS, filter, sources, CancellationToken.None
        ];
        typeof(MsbQueryRunner).GetMethod("Run", All, parameters).Invoke(runner, arguments);
        return run;
    }

    private static MSBE SmallMap()
    {
        var msb = new MSBE();
        foreach (var name in new[] { "c0000", "c1000", "c1001" })
            msb.Models.Enemies.Add(new() { Name = name });
        msb.Models.MapPieces.Add(new() { Name = "m000010" });
        msb.Models.Assets.Add(new() { Name = "AEG001_001" });
        for (var i = 0; i < 5; i++)
        {
            var enemy = new MSBE.Part.Enemy
            {
                Name = $"c100{i % 2}_900{i}", ModelName = $"c100{i % 2}", NPCParamID = 10000000 + i * 100,
                ThinkParamID = i - 1, EntityID = (uint)(1000 + i), Position = new(i, 0.5f * i, -i)
            };
            enemy.EntityGroupIDs[i] = 1042;
            msb.Parts.Enemies.Add(enemy);
        }
        msb.Parts.DummyEnemies.Add(new() { Name = "c1000_9100", ModelName = "c1000", NPCParamID = 10000000 });
        msb.Parts.MapPieces.Add(new() { Name = "m000010_9000", ModelName = "m000010" });
        msb.Parts.Assets.Add(new() { Name = "AEG001_001_9000", ModelName = "AEG001_001" });
        msb.Parts.Assets.Add(new() { Name = "AEG001_001_9001", ModelName = "AEG001_001", EntityID = 1042 });
        var box = new MSB.Shape.Box { Width = 10, Depth = 1042, Height = 3 };
        msb.Regions.Sounds.Add(new() { Name = "Sound of the 1042", Shape = box });
        msb.Regions.Others.Add(new() { Name = "Way 1", EntityID = 7 });
        msb.Regions.Others.Add(new() { Name = "Way 2", Shape = new MSB.Shape.Sphere { Radius = 0.1f } });
        msb.Events.Treasures.Add(new() { Name = "Treasure", TreasurePartName = "AEG001_001_9001", ItemLotID = 1042 });
        var patrol = new MSBE.Event.PatrolInfo { Name = "Patrol" };
        (patrol.WalkRegionNames[0], patrol.WalkRegionNames[1]) = ("Way 1", "Way 2");
        msb.Events.PatrolInfo.Add(patrol);
        return msb;
    }

    private static ProjectEntry SearchedProject(string folder, byte[] small)
    {
        var project = Open(ProjectType.ER, folder);
        project.Handler.MapData.Meta = new MsbMeta(project);
        AliasEntry[] Entries(params (string, string)[] aliases)
            => aliases.Select(a => new AliasEntry { ID = a.Item1, Name = a.Item2 }).ToArray();
        var aliases = project.Handler.ProjectData.Aliases;
        aliases[ProjectAliasType.Characters] =
            [.. Entries(("c1000", "Soldier"), ("C1001", "Knight"), ("aeg001_001", ""))];
        aliases[ProjectAliasType.Assets] = [.. Entries(("AEG001_001", "Chest"), ("c1001", "Not this"))];
        aliases[ProjectAliasType.MapPieces] = [.. Entries(("m000010", "Rock"))];
        aliases[ProjectAliasType.MapNames] = [.. Entries(("m10_00_00_00", "Limgrave"), ("M10_01_00_00", "Stormveil"))];
        AddMap(project, "m10_01_00_00", small);
        AddMap(project, "m10_00_00_00", small);
        AddMap(project, "m10_02_00_00", null);
        AddMap(project, "m10_03_00_00", [1, 2, 3, 4]);
        AddMap(project, "m60_00_00_00", MapFile("er/full"));
        return project;
    }

    private static readonly MsbQuery Everything = new("", MsbQueryCategory.All, "", "", "", "", false);

    private static MsbQuery Values(string map, string field, MsbQueryComparison comparison, string value,
        string value2 = "")
        => Everything with { Map = map, Field = field, Comparison = comparison, Value = value, Value2 = value2 };

    private static readonly (MsbQuery Query, int Max)[] Queries =
    [
        (Everything with { Map = "m10" }, 0), (Everything with { Map = "limgrave" }, 0),
        (Everything with { Map = "Limgrave", Exact = true }, 0),
        (Everything with { Map = "m10_00_00_0", Exact = true }, 0),
        (Everything with { Map = "!limgrave", Category = MsbQueryCategory.Events }, 0),
        (Everything with { Map = "m10", Category = MsbQueryCategory.Parts }, 0),
        (Everything with { Map = "m10", Category = MsbQueryCategory.Parts, IgnoreDummies = true }, 0),
        (Everything with { Category = MsbQueryCategory.Regions, Type = "sound" }, 0),
        (Everything with { Type = "Enemy", Exact = true }, 0), (Everything with { Type = "enemy" }, 0),
        (Everything with { Name = "soldier" }, 0), (Everything with { Name = "knight|chest" }, 0),
        (Everything with { Name = "c1000+9002" }, 0),
        (Everything with { Name = "Rock", Exact = true }, 0), (Everything with { Name = "Not this" }, 0),
        (Everything with { Name = "way" }, 3), (Everything with { Name = "way" }, 4),
        (Everything with { Map = " ", Name = "way" }, 5),
        (Everything with { Value = "1042" }, 0), (Everything with { Value = "1042", Exact = true }, 0),
        (Everything with { Map = "m10", Field = "EntityID" }, 0),
        (Values("m10", "EntityID", MsbQueryComparison.Greater, "1000"), 0),
        (Values("m10", "NPCParamID", MsbQueryComparison.Between, "10000100", "10000300"), 0),
        (Values("m10", "NPCParamID", MsbQueryComparison.Between, "", "10000100"), 0),
        (Values("m10_00", "Position", MsbQueryComparison.Equals, "1,0.5,-1"), 0),
        (Values("m10_00", "position", MsbQueryComparison.Equals, "2"), 0),
        (Everything with { Map = "m10_00", Field = "EntityGroupIDs[2]" }, 0),
        (Everything with { Map = "m10_00", Field = "EntityGroupIDs[2]", Exact = true }, 10),
        (Everything with { Map = "m10_00", Field = "Shape.Radius" }, 0),
        (Everything with { Field = "WalkRegionNames", Value = "way 2" }, 0),
        (Everything with { Field = "Shape.Children[1].RegionName" }, 0),
        (Everything with { Field = "Name", Exact = true }, 0),
        (Everything with { Field = "ID+!Group+!Param+!Event", Type = "Treasure" }, 0),
        (Everything with { Type = "Enemy", Value = "true" }, 7), (Everything with { Field = "nothing" }, 0),
        (Values("m10_00", "ModelName", MsbQueryComparison.NotEquals, "c1000"), 0),
        (Values("m60", "", MsbQueryComparison.Less, "0") with { Type = "Enemy" }, 0)
    ];

    private static MsbMassEditFilter Find(string map, MsbQueryCategory category, string type, string name,
        params MsbMassEditCondition[] conditions)
        => new() { Map = map, Category = category, Type = type, Name = name, Conditions = [.. conditions] };

    private static readonly MsbMassEditFilter[] Finds =
    [
        Find("m10_00", MsbQueryCategory.All, "Enemy", ""),
        Find("m10_00", MsbQueryCategory.All, "Enemy", "",
            new MsbMassEditCondition("NPCParamID", MsbQueryComparison.Greater, "10000100", "")),
        Find("", MsbQueryCategory.All, "", "", new("EntityID", MsbQueryComparison.Between, "1001", "1003"),
            new("EntityGroupIDs", MsbQueryComparison.Equals, "1042", "")),
        Find("m10", MsbQueryCategory.Regions, "", "", new("Shape", MsbQueryComparison.Contains, "", ""),
            new("", MsbQueryComparison.Equals, "7", "")),
        Find("m10", MsbQueryCategory.All, "", "",
            new MsbMassEditCondition("Radius", MsbQueryComparison.Contains, "", "x")),
        Find("m10_00", MsbQueryCategory.All, "", "", new("EntityID", MsbQueryComparison.Between, "", "10"),
            new("nothing", MsbQueryComparison.Contains, "", "")),
        Find("", MsbQueryCategory.All, "Treasure", "")
    ];

    private static MsbMassEditStep Step(string field, MsbMassEditOperator op, string value, string value2 = "")
        => new(field, op, value, value2);

    private static readonly (int Find, MsbMassEditStep[] Steps)[] Plans =
    [
        (0, []), (0, [Step(" ", MsbMassEditOperator.Set, "1")]),
        (0, [Step("NPCParamID", MsbMassEditOperator.Add, "5")]),
        (0, [Step("NPCParamID", MsbMassEditOperator.Set, "10000100")]),
        (0, [Step("NPCParamID", MsbMassEditOperator.Add, "5"), Step("Position", MsbMassEditOperator.MultiplyBy, "2"),
            Step("NPCParamID", MsbMassEditOperator.MultiplyBy, "2")]),
        (0, [Step("NPCParamID", MsbMassEditOperator.Add, "5"), Step("NPCParamID", MsbMassEditOperator.Subtract, "5")]),
        (0, [Step("ThinkParamID", MsbMassEditOperator.DivideBy, "0"), Step("nothing", MsbMassEditOperator.Set, "0")]),
        (0, [Step("nothing", MsbMassEditOperator.Set, "0")]),
        (0, [Step("EntityID", MsbMassEditOperator.Subtract, "1002")]),
        (0, [Step("ModelName", MsbMassEditOperator.Replace, "c1001", "c1000"),
            Step("EntityGroupIDs[7]", MsbMassEditOperator.Set, "9")]),
        (3, [Step("Shape.Radius", MsbMassEditOperator.Set, "3")]),
        (4, [Step("Shape.Radius", MsbMassEditOperator.AtMost, "0.05"),
            Step("Position", MsbMassEditOperator.Set, "1,2,3")]),
        (6, [Step("TreasurePartName", MsbMassEditOperator.Set, "")]),
        (6, [Step("InChest", MsbMassEditOperator.Set, "1"), Step("StartDisabled", MsbMassEditOperator.Set, "true")])
    ];

    /// <summary>The members of a query that differ from those of one for everything.</summary>
    private static Dictionary<string, object> Asked(MsbQuery query) => typeof(MsbQuery).GetProperties()
        .Where(p => p.CanWrite && !Equals(p.GetValue(query), p.GetValue(Everything)))
        .ToDictionary(p => p.Name, p => p.GetValue(query));

    private void Searches(string temp)
    {
        var small = SmallMap().Write(DCX.Type.None);
        _fixtures.Bytes("query_core/small.msb", small);
        var project = SearchedProject(Path.Join(temp, "searches"), small);
        AddMeta(project.Handler.MapData.Meta);
        object Found(MsbQueryRun run, object query, int max)
        {
            var labels = run.Found.Select(m => $"{m.MapID} {m.Entry.Category} {m.Entry.Index}: {m.Label}").ToArray();
            return new
            {
                Query = query, Max = max, run.Truncated, run.Progress,
                Count = labels.Length, Hash = Hash(labels), Labels = labels.Take(6)
            };
        }
        object Conditions(MsbMassEditFilter find) => new
        {
            find.Map, find.Category, find.Type, find.Name,
            Conditions = find.Conditions.Select(c => new { c.Field, c.Comparison, c.Value, c.Value2 })
        };

        var planner = new MsbMassEditPlanner(project);
        var finds = Finds.Select(f => Run(project, f, 0)).ToArray();
        Write("searches", new
        {
            Queries = Queries.Select(q => Found(Run(project, q.Query, q.Max), Asked(q.Query), q.Max)),
            Finds = Finds.Select((f, i) => Found(finds[i], Conditions(f), 0)),
            Fields = finds.Select(f => planner.GetFields([.. f.Found])
                .Select(i => $"{i.Path}|{i.DisplayName}|{i.ValueType.Name}|{i.Kind}|{i.Count}").ToArray())
                .Select(f => new { Count = f.Length, Hash = Hash(f), Start = f.Take(5) }),
            Plans = Plans.Select(p =>
            {
                var plan = planner.Plan([.. finds[p.Find].Found], [.. p.Steps]);
                return new
                {
                    p.Find, p.Steps,
                    Changes = plan.Changes
                        .Select(c => $"{c.Match.MapID} {c.Match.Entry.Name}: {c.Path} {c.OldText} -> {c.NewText}"),
                    Skips = plan.Skips.Select(s => $"{s.Match.MapID} {s.Match.Entry.Name}: {s.Reason}"),
                    Objects = plan.Objects.Count, plan.Unchanged, plan.MapCount
                };
            })
        });
    }

    // ---- Edits of files ----

    /// <summary>The map as the C# writes it, with models that have a rule, as it doesn't keep others.</summary>
    private static byte[] Prepared(ProjectType game, string file)
    {
        var msb = MsbGameAdapter.For(game).Read(MapFile(file));
        var names = new Dictionary<string, string>();
        foreach (var model in msb.Models.GetEntries())
        {
            names.TryAdd(model.Name, $"m{names.Count:000000}");
            model.Name = names[model.Name];
        }
        foreach (var part in msb.Parts.GetEntries().Where(p => !string.IsNullOrEmpty(p.ModelName)))
            part.ModelName = names[part.ModelName];
        // A save forgets the version of the events
        if (msb is MSB_NR nr)
            nr.Events.Version = new MSB_NR().Events.Version;
        return msb.Write(DCX.Type.None);
    }

    private static readonly (string Name, MsbQueryCategory Category, string Find, MsbMassEditStep[] Steps)[] Changes =
    [
        ("Numbers and text", MsbQueryCategory.Parts, "", [Step("Position", MsbMassEditOperator.Add, "1.5,-2,0.1"),
            Step("Rotation", MsbMassEditOperator.MultiplyBy, "0.3")]),
        ("Regions", MsbQueryCategory.Regions, "b", [Step("Position", MsbMassEditOperator.Set, "7")]),
        ("Nothing to change", MsbQueryCategory.Parts, "",
            [Step("Position", MsbMassEditOperator.Add, "0")]),
        ("A name that isn't there", MsbQueryCategory.Parts, " b",
            [Step("SibPath", MsbMassEditOperator.Set, "x"), Step("ModelName", MsbMassEditOperator.Set, "zzz")]),
        ("A new model", MsbQueryCategory.Parts, "MapPieces b", [Step("ModelName", MsbMassEditOperator.Set, "m999999")]),
        ("Delete parts", MsbQueryCategory.Parts, "a", null), ("Delete regions", MsbQueryCategory.Regions, " a", null),
        ("Delete what others refer to", MsbQueryCategory.Parts, " b", null),
        ("Delete events", MsbQueryCategory.Events, " a", null),
        ("Delete everything", MsbQueryCategory.All, "", null)
    ];

    private void Edits(string temp)
    {
        var results = new List<object>();
        foreach (var (game, file) in new[]
                 {
                     (ProjectType.DES, "des/full"), (ProjectType.DS1, "ds1/full"),
                     (ProjectType.DS2S, "ds2/scholar/full"), (ProjectType.BB, "bb/full"), (ProjectType.DS3, "ds3/full"),
                     (ProjectType.SDT, "sdt/full"), (ProjectType.ER, "er/full"),
                     (ProjectType.NR, "nr/full"), (ProjectType.DB_NT, "db_nt/full")
                 })
        {
            var prepared = Prepared(game, file);
            results.Add(new
            {
                Game = game, File = file, Prepared = Hash(prepared),
                Cases = Changes.Select((change, i) => Edit(game, Path.Join(temp, $"edit-{game}-{i}"), prepared, change))
                    .ToArray()
            });
        }
        var changes = Changes.Select(c => new { c.Name, c.Category, c.Find, c.Steps });
        Write("edits", new { Changes = changes, Maps = results });
    }

    private static object Edit(ProjectType game, string folder, byte[] map,
        (string Name, MsbQueryCategory Category, string Find, MsbMassEditStep[] Steps) change)
    {
        var project = Open(game, folder);
        AddMap(project, "m10_00_00_00", map);
        var runner = Runner(project);
        var matches = Run(project, Find("", change.Category, "", change.Find), 0).Found.ToList();
        var result = change.Steps == null
            ? MsbMassEditApplier.ApplyDelete(runner.View, project, runner, matches)
            : MsbMassEditApplier.ApplyEdit(runner.View, project, runner,
                new MsbMassEditPlanner(project).Plan(matches, [.. change.Steps]));
        var written = Path.Join(project.Descriptor.ProjectPath, MapEntry(project, "m10_00_00_00").Path);
        byte[] Uncompressed() => DCX.Is(written) ? DCX.Decompress(written).ToArray() : File.ReadAllBytes(written);
        var hash = File.Exists(written) ? Hash(Uncompressed()) : "";
        if (result.Written.Count != (hash == "" ? 0 : 1))
            throw new InvalidOperationException($"{game} {change.Name}: the result is wrong about the file");
        var errors = string.Join("; ", result.Failed.Select(f => f.Error));
        return $"{matches.Count} {result.Applied} {result.Stale}|{hash}|{errors}";
    }
}
