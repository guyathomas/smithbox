using System.Globalization;
using System.Reflection;
using System.Text;
using Andre.Formats;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>Params, paramdefs and TDFs, and the .NET text conversions they rely on.</summary>
public sealed class ParamsFixtures : IFixtureGenerator
{
    public string Crate => "sb-params";

    private static readonly short[] FormatVersions = [101, 102, 103, 104, 106, 201, 202, 203];

    /// <summary>
    /// Real paramdefs to make params from, with the header flags of the game. Covers every game, all three header
    /// layouts, and names in both encodings.
    /// </summary>
    private static readonly (string Game, string Def, byte Format2D, byte Format2E, bool BigEndian)[] ParamSources =
    [
        ("DES", "SpEffect", 0x00, 0x00, true),
        ("DS1", "EquipParamWeapon", 0x01, 0x00, false),
        ("DS1R", "NpcParam", 0x03, 0x00, false),
        ("DS2", "WEAPON_PARAM", 0x04, 0x00, false),
        ("DS2S", "PLAYER_STATUS_PARAM", 0x05, 0x01, false),
        ("BB", "BehaviorParam", 0x84, 0x01, false),
        ("DS3", "AtkParam", 0x85, 0x07, false),
        ("SDT", "BulletParam", 0x85, 0x07, false),
        ("ER", "ShopLineupParam", 0x85, 0x07, false),
        ("AC6", "ThrustersParam_NPC", 0x85, 0x07, false),
        ("NR", "SpEffectParam", 0x85, 0x07, false),
        ("DB", "", 0x00, 0x01, false),
        ("DB_NT", "", 0x05, 0x01, true)
    ];

    /// <summary>One field of every type, alone, as a bit field and as an array</summary>
    private const string SampleDef = """
        <?xml version="1.0" encoding="utf-8"?>
        <PARAMDEF XmlVersion="3">
          <ParamType>SAMPLE_PARAM_ST</ParamType>
          <DataVersion>7</DataVersion>
          <BigEndian>False</BigEndian>
          <Unicode>True</Unicode>
          <FormatVersion>203</FormatVersion>
          <Fields>
            <Field Def="s8 byteSigned = -5" />
            <Field Def="u8 byteUnsigned = 200">
              <Enum>SAMPLE_BOOL</Enum>
              <Description>説明 &lt;b&gt; "quoted" &amp;
        second line	tab</Description>
              <Minimum>1</Minimum>
              <UnkB8>shared</UnkB8>
              <UnkC0>shared</UnkC0>
              <UnkC8>shared</UnkC8>
            </Field>
            <Field Def="s16 shortSigned" />
            <Field Def="u16 shortUnsigned = 65535"><DisplayName></DisplayName></Field>
            <Field Def="s32 intSigned = -2147483648"><EditFlags>Wrap, Lock</EditFlags></Field>
            <Field Def="u32 intUnsigned = 17"><EditFlags>None</EditFlags><SortID>-3</SortID></Field>
            <Field Def="b32 boolean = 1" />
            <Field Def="f32 real = 0.1"><Maximum>1E+10</Maximum><Increment>1e-05</Increment></Field>
            <Field Def="angle32 angle = -90.5"><DisplayFormat>%.2f</DisplayFormat></Field>
            <Field Def="f64 big = 1.5"><Minimum>-1e300</Minimum></Field>
            <Field Def="u8 flagA:1 = 1" />
            <Field Def="u8 flagB:3 = 5"><DisplayName>フラグ</DisplayName></Field>
            <Field Def="dummy8 flagPad:4" />
            <Field Def="u16 wideA:9" />
            <Field Def="u16 wideB:7" />
            <Field Def="u16 wideC:16" />
            <Field Def="u32 longA:31" />
            <Field Def="u32 longB:1" />
            <Field Def="u32 longC:32" />
            <Field Def="dummy8 single[1]" />
            <Field Def="dummy8 pad[5]" />
            <Field Def="fixstr text[9]" />
            <Field Def="fixstrW wideText[6]"><UnkC8>shared</UnkC8></Field>
          </Fields>
        </PARAMDEF>
        """;

    /// <summary>Bit fields whose layout differs between Andre and SoulsFormats, or whose signs matter</summary>
    private const string SignedDef = """
        <PARAMDEF XmlVersion="1">
          <ParamType>SIGNED_PARAM_ST</ParamType>
          <Unk06>2</Unk06>
          <BigEndian>False</BigEndian>
          <Unicode>False</Unicode>
          <Version>104</Version>
          <Fields>
            <Field Def="s8 a:3 = 1" />
            <Field Def="s8 b:5" />
            <Field Def="s16 c:15" />
            <Field Def="s16 d:1" />
            <Field Def="s32 e:31" />
            <Field Def="s32 f:1" />
            <Field Def="s32 g:32" />
            <Field Def="u8 h:4" />
            <Field Def="s8 i:4" />
            <Field Def="u16 j:4" />
            <Field Def="u8 k" />
          </Fields>
        </PARAMDEF>
        """;

    public void Generate(Fixtures fixtures)
    {
        // As in Smithbox
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;

        Texts(fixtures);
        Util(fixtures);
        XmlCases(fixtures);
        Defs(fixtures);
        BinaryDefs(fixtures);
        Tdfs(fixtures);
        Formats(fixtures);
        Params(fixtures);
        Versions(fixtures);
        Special(fixtures);
        Operations(fixtures);
        Edges(fixtures);
        Damaged(fixtures);
    }

    // ---- .NET text conversions ----

    private static void Texts(Fixtures fixtures)
    {
        // "bits text" for each value
        var random = new Random(1);
        var singles = new SortedSet<uint>();
        var doubles = new SortedSet<ulong>();
        for (int i = 0; i < 1500; i++)
        {
            singles.Add((uint)random.NextInt64(1L << 32));
            doubles.Add((ulong)random.NextInt64() << 1 | (uint)random.Next(2));
            singles.Add(BitConverter.SingleToUInt32Bits(MathF.Round(random.NextSingle() * 20000 - 10000, i % 5)));
            doubles.Add(BitConverter.DoubleToUInt64Bits(Math.Round(random.NextDouble() * 20000 - 10000, i % 12)));
        }
        for (int i = -46; i < 39; i++)
            singles.Add(BitConverter.SingleToUInt32Bits(float.Parse($"1E{i}")));
        for (int i = -324; i < 309; i += Math.Abs(i) < 25 ? 1 : 7)
            doubles.Add(BitConverter.DoubleToUInt64Bits(double.Parse($"1E{i}")));
        for (ulong i = 1; i < 2047; i++)
            doubles.Add(i << 52);
        for (uint i = 0; i < 256; i++)
        {
            foreach (var offset in new[] { 0u, 1u, 0x7FFFFFu })
                singles.Add(i << 23 | offset);
            foreach (var offset in new[] { 0ul, 1ul, 0xFFFFFFFFFFFFFul })
                doubles.Add((ulong)(i + 895) << 52 | offset);
        }
        foreach (var value in new[] { 0f, -0f, 16777216f, 1234567.9f, 9999999f, 12345678f, 123456789f, 0.0001f, 0.00012345f, 0.00001f, float.NaN, float.PositiveInfinity, float.NegativeInfinity })
        {
            singles.Add(BitConverter.SingleToUInt32Bits(value));
            doubles.Add(BitConverter.DoubleToUInt64Bits(value));
        }
        fixtures.Bytes("singles.txt", Lines(singles.Select(v => $"{v:X8} {BitConverter.UInt32BitsToSingle(v)}")));
        fixtures.Bytes("doubles.txt", Lines(doubles.Select(v => $"{v:X16} {BitConverter.UInt64BitsToDouble(v)}")));

        string[] texts =
        [
            "0", "-0", "+5", "5", " 5 ", "\t5\r\n", "\u00A05", "5\0\0", "5 \0", "5\0 5", "- 5", "--5", "", " ", "-", "1,000", "1,0,0,0", "1,",
            ",1", "1,000.5", "1.5,0", "1.", ".5", ".", "-.5", "1..5", "1.5", "1e5", "1E5", "1e", "1e+", "1e+5", "1e-5", "1e 5",
            "1e99999999999", "1e-99999999999", "0e99999999999", "1e400", "1e39", "-1e39", "3.4028236e38", "1e-46", "0.1", "0x10", "١", "½", "５",
            "NaN", "nan", "-NaN", "+NaN", "Infinity", "-infinity", "+Infinity", " Infinity ", "∞", "inf", "127", "128",
            "-128", "-129", "255", "256", "32767", "32768", "-32768", "-32769", "65535", "65536", "2147483647", "2147483648",
            "-2147483648", "-2147483649", "4294967295", "4294967296", "99999999999999999999999999999999999999999999",
            "00000000000000000000000000000000000000000001", "1.0", "16777217", "16777217.0000000001", "0.30000001192092896",
            "9007199254740993", "9007199254740992.99999999999999999999999", "2.2250738585072011e-308", "1_000", "5a", "a5", "true"
        ];
        fixtures.Json("parse.json", texts.Select(t => new
        {
            Text = t,
            SByte = Try(() => sbyte.Parse(t)),
            Byte = Try(() => byte.Parse(t)),
            Int16 = Try(() => short.Parse(t)),
            UInt16 = Try(() => ushort.Parse(t)),
            Int32 = Try(() => int.Parse(t)),
            UInt32 = Try(() => uint.Parse(t)),
            UInt64 = Try(() => ulong.Parse(t)),
            Single = Try(() => BitConverter.SingleToUInt32Bits(NoSignedNaN(float.Parse(t, CultureInfo.InvariantCulture))).ToString("X8")),
            Double = Try(() => BitConverter.DoubleToUInt64Bits(NoSignedNaN(double.Parse(t, CultureInfo.InvariantCulture))).ToString("X16"))
        }));

        // A field name is allowed if \w matches all of it: the characters it does match, as ranges
        var ranges = new List<string>();
        var word = new System.Text.RegularExpressions.Regex("^\\w+$");
        for (int c = 0; c < 0x10000; c++)
        {
            if (!word.IsMatch(((char)c).ToString()))
                continue;
            int start = c;
            while (c + 1 < 0x10000 && word.IsMatch(((char)(c + 1)).ToString()))
                c++;
            ranges.Add($"{start:X4} {c:X4}");
        }
        fixtures.Bytes("word_characters.txt", Lines(ranges));
    }

    private static float NoSignedNaN(float value) => float.IsNaN(value) ? BitConverter.UInt32BitsToSingle(0x7FC00000) : value;

    private static double NoSignedNaN(double value) => double.IsNaN(value) ? BitConverter.UInt64BitsToDouble(0x7FF8000000000000) : value;

    // ---- ParamUtil ----

    private static void Util(Fixtures fixtures)
    {
        var types = Enum.GetValues<PARAMDEF.DefType>();
        object[] values =
        [
            null, 0, 1, -1, 127, 128, -128, -129, 255, 256, 65535, 65536, int.MaxValue, int.MinValue, 0.5f, 1.5f, 2.5f, -0.5f, -0.51f,
            -1.5f, 127.4f, 127.5f, 255.5f, 254.5f, -128.5f, 0.1f, 2147483520f, 2147483648f, -2147483648f, 4294967040f, 4294967296f, 1e30f, float.NaN,
            float.PositiveInfinity, 0.5d, 2147483647.5d, 2147483647.4d, -2147483648.5d, 4294967295.4d, 4294967295.5d, 0.1d, 1e300d,
            (sbyte)-3, (byte)200, (short)-300, (ushort)60000, 4000000000u, "12", " -12 ", "1.5", "text"
        ];

        fixtures.Json("param_util.json", new
        {
            Types = types.Select(type => new
            {
                Type = type,
                Format = ParamUtil.GetDefaultFormat(type),
                EditFlags = ParamUtil.GetDefaultEditFlags(type).ToString(),
                Array = ParamUtil.IsArrayType(type),
                Bit = ParamUtil.IsBitType(type),
                SignedBit = ParamUtil.IsSignedBitType(type),
                Size = ParamUtil.GetValueSize(type),
                BitLimit = ParamUtil.IsBitType(type) ? ParamUtil.GetBitLimit(type) : 0,
                Fixed = DefaultsOf(new PARAMDEF { FormatVersion = 202 }, type),
                Variable = DefaultsOf(new PARAMDEF { FormatVersion = 203 }, type)
            }),
            // What a cell holds when each value is set, and what a field's default gives new rows
            Conversions = values.Select(value => new
            {
                Value = Describe(value),
                Cell = types.Select(type => Try(() => CellValue(type, value))),
                Default = types.Select(type => Try(() => Describe(
                    ParamUtil.ConvertDefaultValue(new PARAMDEF.Field(null, type, "x") { Default = value, ArrayLength = 2 }))))
            }),
            EditFlags = new[] { "None", "Wrap", "Lock", "Wrap, Lock", "Lock,Wrap", " Wrap ", "wrap", "3", "2", "5", "", "Wrap Lock", "-1", "4,1", "Wrap," }
                .Select(text => new { Text = text, Value = Try(() => ((PARAMDEF.EditFlags)Enum.Parse(typeof(PARAMDEF.EditFlags), text)).ToString()) }),
            DefTypes = new[] { "s8", " u8 ", "S8", "5", "12", "fixstrW", "fixstrw", "u8,s16", "", "f32 x" }
                .Select(text => new { Text = text, Value = Try(() => ((PARAMDEF.DefType)Enum.Parse(typeof(PARAMDEF.DefType), text)).ToString()) })
        });
    }

    private static string[] DefaultsOf(PARAMDEF def, PARAMDEF.DefType type) =>
    [
        Describe(ParamUtil.GetDefaultDefault(def, type)), Describe(ParamUtil.GetDefaultMinimum(def, type)),
        Describe(ParamUtil.GetDefaultMaximum(def, type)), Describe(ParamUtil.GetDefaultIncrement(def, type))
    ];

    private static string CellValue(PARAMDEF.DefType type, object value)
    {
        var field = new PARAMDEF.Field(null, type, "x") { BitSize = type == PARAMDEF.DefType.dummy8 ? 8 : -1 };
        var cell = (PARAM.Cell)Activator.CreateInstance(typeof(PARAM.Cell),
            BindingFlags.Instance | BindingFlags.NonPublic, null, [field, type is PARAMDEF.DefType.fixstr or PARAMDEF.DefType.fixstrW ? "" : 0], null);
        cell.Value = value;
        return Describe(cell.Value);
    }

    // ---- Paramdefs ----

    /// <summary>Small XML documents for the parts of the format the real paramdefs don't use, or use wrongly</summary>
    private static void XmlCases(Fixtures fixtures)
    {
        const string header = "<ParamType>T</ParamType><DataVersion>1</DataVersion><BigEndian>False</BigEndian><Unicode>True</Unicode><FormatVersion>203</FormatVersion>";
        const string floats = "<ParamType>T</ParamType><DataVersion>1</DataVersion><BigEndian>true</BigEndian><Unicode> FALSE </Unicode><FormatVersion> 104 </FormatVersion>";
        string Def(string fields, string head = header) => $"<PARAMDEF>{head}<Fields>{fields}</Fields></PARAMDEF>";
        string One(string field, string inner = "", string head = header) => Def($"<Field Def=\"{field}\">{inner}</Field>", head);

        string[] documents =
        [
            Def(""), $"<PARAMDEF>{header}</PARAMDEF>", "<PARAMDEF />", "<OTHER />", "", "<PARAMDEF>", $"<paramdef>{header}</paramdef>",
            Def("", header.Replace("DataVersion", "Unk06").Replace("FormatVersion", "Version")),
            Def("", header.Replace("True", "1")), Def("", header.Replace(">1<", ">1.0<")), Def("", header.Replace(">1<", ">40000<")),
            Def("", header.Replace("<ParamType>T</ParamType>", "")), Def("", header.Replace("<ParamType>T</ParamType>", "<ParamType> </ParamType>")),
            One("f32 x"), One("  f32 x"), One("f32   x  "), One("f32 x = 1"), One("f32 x=1"), One("f32 x =1"), One("f32 x = "), One("f32 x = 1 2"),
            One("f32 x&#10;"), One("f32 x = 1&#10;"), One("f32"), One(""), One("x32 y"), One("7 numeric"), One("f32 x y"), One("f32 x:3"), One("f32 x[3]"),
            One("u8 x:3"), One("u8 x : 3"), One("u8 x: 3 = 2"), One("u8 x:0"), One("u8 x:9"), One("u8 x:99999999999"), One("u8 x[3]"), One("dummy8 x"), One("dummy8 x:3"),
            One("dummy8 x[3]"), One("dummy8 x [ 3]"), One("dummy8 x[3 ]"), One("dummy8 x[3] = 4"), One("dummy8 x[3] = junk"), One("dummy8 x[0]"), One("fixstr x[4]"), One("fixstr x:4"),
            One("fixstrW x[4] = 1"), One("s32 x = 1.5"), One("s32 x = 1,000"), One("s32 x = 3000000000"), One("u32 x = -1"), One("f32 x = 1,000"), One("f64 x = 1e-7"), One("f32 x = NaN"),
            One("s32 x = 1.5", "", floats), One("s32 x = 1,000", "", floats), One("dummy8 x[3] = 4", "", floats), One("dummy8 x[3] = junk", "", floats), One("f64 x = 0.1", "", floats),
            One("s32 x = 3000000000", "", floats), One("fixstr x[4]", "<Minimum>2</Minimum>", floats), One("fixstr x[4]", "<Minimum>junk</Minimum>"), One("f32 x", "<Minimum>NaN</Minimum><Maximum>-0</Maximum>", floats),
            One("f32 x = -0", "", floats), One("f32 x", "<Minimum>1</Minimum><Minimum>2</Minimum>"), One("s32 x", "<Minimum></Minimum>"), One("s32 x", "<Minimum> 4 </Minimum>"),
            One("s32 x", "<SortID>1.5</SortID>"), One("s32 x", "<SortID>-1</SortID>"), One("s32 x", "<EditFlags>Bad</EditFlags>"), One("s32 x", "<EditFlags>7</EditFlags>"),
            One("s32 x", "<Description></Description>"), One("s32 x", "<Description/>"), One("s32 x", "<Description>   </Description>"), One("s32 x", "<Description xml:space=\"preserve\">   </Description>"),
            One("s32 x", "<Description> a </Description>"), One("s32 x", "<Description>a<!-- c -->b<i>c<i>d</i></i></Description>"), One("s32 x", "<Description>a <!-- c --> </Description>"),
            One("s32 x", "<Description><![CDATA[<a> & b]]></Description>"), One("s32 x", "<Description>&#x41;&#66;&amp;&lt;&gt;&quot;&apos;</Description>"),
            One("s32 x", "<Description>line\r\nbreak\rs\n</Description>"), One("s32 x", "<Description>tab\t&#13;&#10;</Description>"), One("s32 x", "<Description>&unknown;</Description>"),
            One("s32 x", "<DisplayName/><Enum/><DisplayFormat/>"), One("s32 x", "<Other/><DisplayName>n</DisplayName>"), One("s32 x", "<A><DisplayName>nested</DisplayName></A>"),
            One("s32 x", "<Description>&#32;</Description>"), One("s32 x", "<Description> &#10; </Description>"), One("s32 x", "<Description><![CDATA[ ]]></Description>"),
            One("s32 x", "<Description> <b> <i>x</i> </b>&#9;</Description>"), One("s32 x", "<Description> &amp; </Description>"), One("s32 x", "<Description xml:space=\"preserve\"> <b xml:space=\"default\"> </b> </Description>"),
            One("s32 x-y"), One("s32 名前"), One("s32 x\U00020000"), One("s32 _1"), One("s32 1"), One("s32 é"),
            Def("<Field Def=\"s32 x\"/><Field Def=\"u8 x\"/>"), Def("<Field Def=\"s32 x\"/><Field Def=\"u8 X\"/>"), Def("<Field/>"), Def("<Other/>"),
            Def("<Field Def=\"s32 x\" RemovedVersion=\"5\"/><Field Def=\"u8 x\" FirstVersion=\"5\"/>"), Def("<Field Def=\"s32 x\" RemovedVersion=\"6\"/><Field Def=\"u8 x\" FirstVersion=\"5\"/>"),
            Def("<Field Def=\"s32 x\" FirstVersion=\"5\"/><Field Def=\"u8 x\" RemovedVersion=\"5\"/>"), Def("<Field Def=\"s32 x\" FirstVersion=\"5\"/><Field Def=\"u8 x\" RemovedVersion=\"6\"/>"),
            Def("<Field Def=\"s32 x\" RemovedVersion=\"a\"/>"), Def("<Field Def=\"s32 x\" FirstVersion=\"-1\"/>"), Def("<Field Def=\"s32 x\" RemovedVersion=\"0\"/>"), Def("<Field Def=\"s32 x\" FirstVersion=\" 7 \" RemovedVersion=\"18446744073709551615\"/>"),
            $"<PARAMDEF>{header}<Fields><Field Def=\"s32 a\"/></Fields><Fields><Field Def=\"s32 b\"/></Fields></PARAMDEF>",
            $"<PARAMDEF xmlns=\"urn:x\">{header}</PARAMDEF>", $"<!DOCTYPE PARAMDEF [<!ENTITY e \"text\">]><PARAMDEF>{header}<Fields><Field Def=\"s32 x\"><Description>&e;</Description></Field></Fields></PARAMDEF>",
            $"<!-- c --><?p i?><PARAMDEF>{header}</PARAMDEF><!-- c -->"
        ];

        fixtures.Bytes("sample.xml", Encoding.UTF8.GetBytes(SampleDef.ReplaceLineEndings("\n")));
        fixtures.Bytes("signed.xml", Encoding.UTF8.GetBytes(SignedDef.ReplaceLineEndings("\n")));
        fixtures.Json("xml_cases.json", documents.Append(SampleDef.ReplaceLineEndings("\n")).Append(SignedDef.ReplaceLineEndings("\n")).Select(xml => new
        {
            Xml = xml,
            Latest = Try(() => Describe(ReadXml(xml, false))),
            Aware = Try(() => Describe(ReadXml(xml, true))),
            Written = Try(() => WriteXml(ReadXml(xml, true), 3, true)),
            WrittenOld = Try(() => WriteXml(ReadXml(xml, false), 0, false))
        }));

        // Values no XML can hold, which still have to be written
        var def = new PARAMDEF { ParamType = "", FormatVersion = 202 };
        var fields = new[]
        {
            new PARAMDEF.Field(def, PARAMDEF.DefType.u8, "a") { DisplayName = "", InternalType = "", DisplayFormat = "", Description = "", EditFlags = (PARAMDEF.EditFlags)10 },
            new PARAMDEF.Field(def, PARAMDEF.DefType.s32, "b<&>\"'\t\r\n") { DisplayName = "b<&>\"'\t\r\n\r \n", Default = 1.25d, Minimum = null, Maximum = 3, Increment = float.NaN },
            new PARAMDEF.Field(def, PARAMDEF.DefType.f32, "c") { DisplayName = "bad\u0001" }
        };
        fixtures.Json("xml_write.json", new[] { 202, 203 }.SelectMany(version => fields.Select(field =>
        {
            def.FormatVersion = (short)version;
            def.Fields = [field];
            return Try(() => WriteXml(def, 3, true));
        })));
    }

    /// <summary>A line for each paramdef Smithbox ships, with hashes of all that C# reads from it</summary>
    private static void Defs(Fixtures fixtures)
    {
        var lines = new List<string>
        {
            "file\tfields\trow size\tlatest\tversion aware\tlayouts\tfiltered\tdefault row\txml\tbinary version\tbinary\tread binary"
        };
        int index = 0;
        foreach (var file in DefFiles())
        {
            var latest = TryRead(() => PARAMDEF.XmlDeserialize(file, false));
            var aware = TryRead(() => PARAMDEF.XmlDeserialize(file, true));
            var line = new List<string> { Path.GetRelativePath(AssetsFolder, file).Replace('\\', '/') };

            line.Add(aware?.Fields.Count.ToString() ?? "error");
            line.Add(aware == null ? "error" : (Try(() => new Param(aware).RowSize) ?? "error").ToString());
            line.Add(Hash(latest == null ? null : Describe(latest)));
            line.Add(Hash(aware == null ? null : Describe(aware)));
            line.Add(Hash(aware == null ? null : string.Concat(VersionsOf(aware).Select(v => $"{v}\n{DescribeLayout(aware, v)}"))));
            line.Add(Hash(aware == null ? null : string.Concat(VersionsOf(aware).Select(v =>
            {
                var filtered = aware.GetFilteredParamdefForRegulationVersion(v);
                return $"{v}\n{Describe(filtered)}{Hash((byte[])Try(() => filtered.Write()))}\n";
            }))));
            line.Add(Hash(latest == null ? null : (string)Try(() => string.Concat(new PARAM.Row(1, null, latest).Cells.Select(c => Describe(c.Value) + "\n")))));
            line.Add(Hash(aware == null ? null : (string)Try(() => WriteXml(aware, 3, true) + WriteXml(aware, 0, false))));

            // As binary in every version in turn, whatever version the def is really for
            var version = FormatVersions[index % FormatVersions.Length];
            byte[] binary = null;
            if (latest != null)
            {
                latest.FormatVersion = version;
                latest.BigEndian = index % 3 == 0;
                latest.Unicode = index % 5 != 0;
                binary = (byte[])Try(() => latest.Write());
            }
            line.Add(version.ToString());
            line.Add(Hash(binary));
            line.Add(Hash(binary == null ? null : (string)Try(() => Describe(PARAMDEF.Read(binary)))));

            lines.Add(string.Join('\t', line));
            index++;
        }
        fixtures.Bytes("defs.tsv", Lines(lines));
    }

    private static void BinaryDefs(Fixtures fixtures)
    {
        foreach (var version in FormatVersions)
        {
            foreach (var bigEndian in new[] { false, true })
            {
                // Read again for each version, as the values take the type of the version
                var def = ReadXml(SampleDef.Replace(">203<", $">{version}<"), false);
                def.BigEndian = bigEndian;
                def.Unicode = !bigEndian;
                var name = $"paramdefs/{version}_{(bigEndian ? "be" : "le")}";
                var data = def.Write();
                fixtures.Bytes(name + ".paramdef", data);
                var read = PARAMDEF.Read(data);
                // Written again it isn't always the same: "shared" is written once, as ASCII, but read as UTF-16 too
                fixtures.Bytes(name + ".txt", Encoding.UTF8.GetBytes($"{Describe(read)}{Hash(read.Write())}\n"));
            }
        }
        fixtures.Bytes("paramdefs/empty.paramdef", new PARAMDEF { ParamType = "EMPTY", FormatVersion = 203 }.Write());
    }

    /// <summary>All that is in a paramdef, as text</summary>
    private static string Describe(PARAMDEF def)
    {
        var text = new StringBuilder();
        text.Append($"{def.ParamType}\t{def.DataVersion}\t{def.BigEndian}\t{def.Unicode}\t{def.FormatVersion}\t{def.VersionAware}\t{def.GetRowSize()}\n");
        foreach (var f in def.Fields)
        {
            text.AppendJoin('\t', f.InternalName, f.DisplayType, f.BitSize, f.ArrayLength, f.DisplayName, f.InternalType, f.Description ?? "null",
                f.DisplayFormat, f.EditFlags, Describe(f.Default), Describe(f.Minimum), Describe(f.Maximum), Describe(f.Increment), f.SortID,
                f.UnkB8 ?? "null", f.UnkC0 ?? "null", f.UnkC8 ?? "null", f.FirstRegulationVersion, f.RemovedRegulationVersion);
            text.Append('\n');
        }
        return text.ToString();
    }

    private static string DescribeLayout(PARAMDEF def, ulong version)
    {
        return (string)Try(() =>
        {
            var param = new Param(def, false, version);
            var text = new StringBuilder($"{param.RowSize}\n");
            foreach (var c in param.Columns)
                text.Append($"{c.Def.InternalName}\t{c.ByteOffset}\t{c.GetBitOffset()}\t{c.IsBitField}\t{c.ValueType.Name}\n");
            return text.ToString();
        }) ?? "error\n";
    }

    /// <summary>Every regulation version a paramdef's fields change in, and the latest</summary>
    private static IEnumerable<ulong> VersionsOf(PARAMDEF def)
    {
        return def.Fields.SelectMany(f => new[] { f.FirstRegulationVersion, f.RemovedRegulationVersion })
            .Append(ulong.MaxValue).Distinct().Order();
    }

    // ---- TDFs ----

    private static void Tdfs(Fixtures fixtures)
    {
        Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
        var sjis = Encoding.GetEncoding("shift-jis");
        var lines = new List<string> { "file\tentries\tread\twritten" };
        foreach (var file in Directory.EnumerateFiles(AssetsFolder, "*.tdf", SearchOption.AllDirectories).Order(StringComparer.Ordinal))
        {
            var text = sjis.GetString(File.ReadAllBytes(file));
            var tdf = (PARAMTDF)Try(() => new PARAMTDF(text));
            lines.Add(string.Join('\t', Path.GetRelativePath(AssetsFolder, file).Replace('\\', '/'), tdf?.Entries.Count.ToString() ?? "error",
                Hash(tdf == null ? null : Describe(tdf)), Hash(tdf?.Write().ReplaceLineEndings("\n"))));
        }
        fixtures.Bytes("tdfs.tsv", Lines(lines));

        string[] texts =
        [
            "", "\"NAME\"", "\"NAME\"\n\"s8\"", "\"NAME\"\r\n\"u8\"\r\n\"a\",\"1\"\r\n,\"2\"\r\n\"\",\"3\"\r\n", "NAME\ns16\na,-5,extra\n\n\n\"b\",\" 7 \"\n",
            "\"NAME\"\n\"f32\"\n\"a\",\"1\"", "\"NAME\"\n\"u8\"\n\"a\",\"256\"", "\"NAME\"\n\"u32\"\n\"a\",\"4294967295\"", "\"NAME\"\n\"s32\"\n\"a\"", "\"NAME\"\n\"s32\"\n\"a,b\",\"1\"",
            "\"\"\"N\"\"\n\"4\"\n\"\"a\"\",\"-2147483648\""
        ];
        fixtures.Json("tdf_cases.json", texts.Select(text => new
        {
            Text = text,
            Read = Try(() => Describe(new PARAMTDF(text))),
            Written = Try(() => new PARAMTDF(text).Write().ReplaceLineEndings("\n"))
        }));
    }

    private static string Describe(PARAMTDF tdf)
    {
        return $"{tdf}\n" + string.Concat(tdf.Entries.Select(e => $"{e}\t{e.Value.GetType().Name}\n"));
    }

    // ---- Params ----

    /// <summary>Small params in every combination of header flags, byte order and row count</summary>
    private static void Formats(Fixtures fixtures)
    {
        var def = ReadXml(SampleDef, true);
        var random = new Random(3);
        var files = new List<object>();
        foreach (var bigEndian in new[] { false, true })
        foreach (byte format2D in new byte[] { 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x07, 0x80, 0x81, 0x83, 0x84, 0x85 })
        foreach (byte format2E in new byte[] { 0x00, 0x07 })
        foreach (var rowCount in new[] { 0, 1, 3 })
        {
            var param = new Param(def, bigEndian)
            {
                Format2D = (Param.FormatFlags1)format2D,
                Format2E = (Param.FormatFlags2)format2E,
                ParamdefFormatVersion = bigEndian ? (byte)0xFF : (byte)0,
                Unk06 = (short)random.Next(-100, 100)
            };
            string[] names = ["行", null, "行"];
            for (int i = 0; i < rowCount; i++)
            {
                var row = new Param.Row(random.Next(int.MinValue, int.MaxValue), names[i], param);
                Randomize(random, param, row);
                param.AddRow(row);
            }

            var data = param.Write();
            var read = ReadParam(data);
            // Params read without rows never accept a paramdef
            var again = (byte[])Try(() =>
            {
                read.ApplyParamdef(def);
                return read.Write();
            });
            var cells = PARAM.Read(data);
            cells.ApplyParamdef(ReadXml(SampleDef, false));
            files.Add(new
            {
                Data = Convert.ToHexString(data),
                Read = DescribeParam(read),
                Written = again == null ? null : again.SequenceEqual(data) ? "same" : Convert.ToHexString(again),
                CellsRead = DescribeParam(cells),
                CellsWritten = Try(() => Hash(cells.Write()))
            });
        }
        fixtures.Json("formats.json", files);
    }

    /// <summary>Params of real paramdefs, with values, edits to them and changes to the rows</summary>
    private static void Params(Fixtures fixtures)
    {
        foreach (var (game, defName, format2D, format2E, bigEndian) in ParamSources)
        {
            var random = new Random(game.Length + format2D);
            var folder = Path.Join(AssetsFolder, game, "Defs");
            var file = defName != "" ? Path.Join(folder, defName + ".xml")
                : Directory.EnumerateFiles(folder, "*.xml").Order(StringComparer.Ordinal)
                    .First(f => TryRead(() => PARAMDEF.XmlDeserialize(f, true)) is { Fields.Count: > 20 and < 60 });
            var def = PARAMDEF.XmlDeserialize(file, true);

            var param = new Param(def, bigEndian)
            {
                Format2D = (Param.FormatFlags1)format2D,
                Format2E = (Param.FormatFlags2)format2E,
                Unk06 = (short)random.Next(-1000, 1000)
            };
            for (int i = 0; i < 5; i++)
            {
                var row = new Param.Row(i * 100, i == 3 ? null : $"名前 {i % 2}", param);
                if (i == 1)
                {
                    // Data no editor writes: NaNs, broken text and bits outside of the fields must survive
                    var raw = new byte[param.RowSize];
                    random.NextBytes(raw);
                    row.SetRawData(raw);
                }
                else
                {
                    Randomize(random, param, row);
                }
                param.AddRow(row);
            }
            var name = $"params/{game}_{Path.GetFileNameWithoutExtension(file)}";
            fixtures.Bytes(name + ".param", param.Write());
            var values = param.Rows.Select(r => param.Columns.Select(c => EditorText(c.GetValue(r))).ToList()).ToList();

            var edits = new List<object[]>();
            for (int r = 0; r < param.Rows.Count; r++)
            {
                for (int c = 0; c < param.Columns.Count; c++)
                {
                    if (random.Next(8) != 0)
                        continue;
                    var value = RandomValue(random, param.Columns[c], c);
                    param.Columns[c].SetValue(param.Rows[r], value);
                    edits.Add([r, c, EditorText(value)]);
                }
            }
            var edited = param.Write();

            // The same changes as in the Rust test
            param.RemoveRowAt(1);
            param.InsertRow(0, new Param.Row(-1, "new", param));
            var copy = new Param.Row(param.Rows[2]) { ID = 777 };
            param.AddRow(copy);
            param.Rows[3].Name = null;
            param.Rows = param.Rows.Reverse().ToList();
            var rearranged = param.Write();

            fixtures.Json(name + ".json", new
            {
                Def = $"{game}/Defs/{Path.GetFileName(file)}",
                param.RowSize,
                Values = values.Select(v => string.Join('\t', v)),
                Edits = edits.Select(e => string.Join('\t', e)),
                Edited = Hash(edited),
                Rearranged = Hash(rearranged),
                Cells = Try(() =>
                {
                    var cells = PARAM.Read(rearranged);
                    cells.ApplyParamdef(PARAMDEF.XmlDeserialize(file, false));
                    return new { Read = Hash(DescribeParam(cells)), Written = Hash(cells.Write()) };
                })
            });
        }
    }

    /// <summary>Rows copied between params of different regulation versions, whose rows have different sizes</summary>
    private static void Versions(Fixtures fixtures)
    {
        var results = new List<object>();
        foreach (var file in DefFiles())
        {
            var def = TryRead(() => PARAMDEF.XmlDeserialize(file, true));
            if (def == null)
                continue;
            var sizes = VersionsOf(def).Select(v => (Version: v, Param: (Param)Try(() => new Param(def, false, v))))
                .Where(v => v.Param != null && v.Version != 0).DistinctBy(v => v.Param.RowSize).ToList();
            if (sizes.Count < 2)
                continue;

            var random = new Random(results.Count);
            var (small, large) = (sizes.MinBy(v => v.Param.RowSize), sizes.MaxBy(v => v.Param.RowSize));
            foreach (var (from, to) in new[] { (small, large), (large, small) })
            {
                var row = new Param.Row(1, "row", from.Param);
                var raw = new byte[from.Param.RowSize];
                random.NextBytes(raw);
                row.SetRawData(raw);
                to.Param.AddRow(new Param.Row(row, to.Param));
                results.Add(new
                {
                    Def = Path.GetRelativePath(AssetsFolder, file).Replace('\\', '/'),
                    From = from.Version.ToString(),
                    To = to.Version.ToString(),
                    Data = Convert.ToHexString(to.Param.Write()),
                    Row = Convert.ToHexString(raw)
                });
            }
            if (results.Count >= 8)
                break;
        }
        fixtures.Json("versions.json", results);
    }

    /// <summary>The Demon's Souls name layout, the ER repair, signed bit fields and params that can't be read as they are</summary>
    private static void Special(Fixtures fixtures)
    {
        var random = new Random(5);
        var def = ReadXml(SampleDef, true);
        var legacy = new List<object>();
        foreach (var padding in new[] { 0, 5, 15 })
        foreach (var names in new string[][] { [], [null], ["a"], ["同じ", "同じ", null, "", "b"] })
        {
            var param = new Param(def, true);
            foreach (var name in names)
            {
                var row = new Param.Row(random.Next(1000), name, param);
                Randomize(random, param, row);
                param.AddRow(row);
            }
            typeof(Param).GetField("_legacyNameLayout", BindingFlags.Instance | BindingFlags.NonPublic).SetValue(param, true);
            typeof(Param).GetField("_legacyStringsPadding", BindingFlags.Instance | BindingFlags.NonPublic).SetValue(param, padding);
            var data = param.Write();

            // One byte more or less isn't the layout any more
            legacy.AddRange(new[] { data, [.. data, 0], data[..^1], [.. data[..^1], 1] }.Select(d => new
            {
                Data = Convert.ToHexString(d),
                Written = Try(() =>
                {
                    var read = ReadParam(d);
                    read.ApplyParamdef(def);
                    // An added row, whose name goes where the layout wants it
                    read.AddRow(new Param.Row(5, "new", read));
                    return Convert.ToHexString(read.Write());
                })
            }));
        }
        fixtures.Json("legacy_names.json", legacy);

        // Rows as other editors broke them, which reading repairs
        var sound = new PARAMDEF { ParamType = "SOUND_CUTSCENE_PARAM_ST", DataVersion = 6, FormatVersion = 203 };
        sound.Fields.Add(new PARAMDEF.Field(sound, PARAMDEF.DefType.dummy8, "data") { ArrayLength = 32 });
        var broken = new Param(sound) { Format2D = (Param.FormatFlags1)0x85, Format2E = (Param.FormatFlags2)7 };
        for (int i = 0; i < 3; i++)
        {
            var row = new Param.Row(i, $"{i}", broken);
            var raw = new byte[32];
            random.NextBytes(raw);
            row.SetRawData(raw);
            broken.AddRow(row);
        }
        sound.Fields[0].ArrayLength = 36;
        var brokenData = broken.Write();
        var repaired = ReadParam(brokenData);
        repaired.ApplyParamdef(sound);
        sound.Fields[0].ArrayLength = 40;
        var expanded = ReadParam(brokenData);
        expanded.ExpandParamSize(36, 40);
        expanded.ApplyParamdef(sound);
        fixtures.Bytes("sound_cutscene.param", brokenData);
        fixtures.Bytes("sound_cutscene_repaired.param", repaired.Write());
        fixtures.Bytes("sound_cutscene_expanded.param", expanded.Write());

        // Signed bit fields: Andre reads and overwrites the whole value they are in
        var signedAware = ReadXml(SignedDef, true);
        var signed = new Param(signedAware);
        for (int i = 0; i < 4; i++)
        {
            var row = new Param.Row(i, null, signed);
            var raw = new byte[signed.RowSize];
            random.NextBytes(raw);
            row.SetRawData(raw);
            signed.AddRow(row);
        }
        var signedData = signed.Write();
        var signedValues = DescribeParam(signed);
        var signedEdits = new List<string>();
        for (int i = 0; i < signed.Columns.Count; i += 2)
        {
            var value = RandomValue(random, signed.Columns[i], 0, 2);
            signed.Columns[i].SetValue(signed.Rows[0], value);
            signedEdits.Add($"{i}\t{EditorText(value)}");
        }
        var signedEdited = signed.Write();

        var cells = new PARAM { ParamType = "SIGNED_PARAM_ST", Rows = [] };
        for (int i = 0; i < 6; i++)
            cells.Rows.Add(new PARAM.Row(i, i % 2 == 0 ? null : "x", signedAware));
        cells.ApplyParamdef(signedAware);
        foreach (var row in cells.Rows.Skip(1))
        {
            foreach (var cell in row.Cells)
            {
                var bits = cell.Def.BitSize == -1 ? 8 : cell.Def.BitSize;
                var signedType = ParamUtil.IsSignedBitType(cell.Def.DisplayType);
                cell.Value = random.NextInt64(signedType ? -(1L << (bits - 1)) : 0, signedType ? 1L << (bits - 1) : 1L << bits);
            }
        }
        // Too large for the field, which drops the upper bits
        cells.Rows[1]["h"].Value = 255;
        var cellsData = cells.Write();
        var cellsRead = PARAM.Read(cellsData);
        cellsRead.ApplyParamdef(signedAware);
        fixtures.Json("signed.json", new
        {
            Data = Convert.ToHexString(signedData),
            Values = signedValues,
            Edits = signedEdits,
            Edited = Convert.ToHexString(signedEdited),
            EditedValues = DescribeParam(signed),
            CellsBefore = DescribeParam(cells),
            CellsData = Convert.ToHexString(cellsData),
            CellsRead = DescribeParam(cellsRead)
        });

        // Params whose type is only known by their name (AC6, DS3) get null back before they are saved
        fixtures.Json("untyped.json", new byte[] { 0x00, 0x01, 0x85 }.Select(format =>
        {
            var untyped = new Param(def) { ParamType = null, Format2D = (Param.FormatFlags1)format };
            untyped.AddRow(new Param.Row(1, "a", untyped));
            var untypedCells = new PARAM { Format2D = (PARAM.FormatFlags1)format, Rows = [new PARAM.Row(1, "a", def)] };
            untypedCells.ApplyParamdef(def);
            return new { Format2D = (int)format, Data = Convert.ToHexString(untyped.Write()), Cells = Convert.ToHexString(untypedCells.Write()) };
        }));

        // No newline translation is needed to compare it: the test does that
        var folder = Directory.CreateTempSubdirectory("smithbox-parity").FullName;
        try
        {
            fixtures.Json("placeholders.json", Enumerable.Range(0, 8).Append(70).Select(size =>
            {
                Param.GenerateBaseParamDefFile(new PARAMDEF { ParamType = $"SIZE_{size}" }, size, "def", folder);
                return new { Size = size, Text = File.ReadAllText(Path.Join(folder, "def.xml")).ReplaceLineEndings("\n") };
            }).ToList());
        }
        finally
        {
            Directory.Delete(folder, true);
        }
    }

    // ---- Rows ----

    /// <summary>
    /// Rows added, inserted, copied, removed, reordered and changed at random, with what is written after each step
    /// </summary>
    private static void Operations(Fixtures fixtures)
    {
        var def = ReadXml(SampleDef, true);
        fixtures.Json("operations.json", new[] { false, true }.Select(bigEndian =>
        {
            var random = new Random(bigEndian ? 1 : 2);
            var param = new Param(def, bigEndian);
            var steps = new List<string>();

            byte[] RawData()
            {
                var raw = new byte[param.RowSize];
                random.NextBytes(raw);
                return raw;
            }

            for (int step = 0; step < 250; step++)
            {
                var before = param.Rows.ToList();
                var index = random.Next(Math.Max(before.Count, 1));
                var id = random.Next(-5, 20);
                var name = random.Next(3) == 0 ? null : $"n{random.Next(4)}";
                var kind = before.Count == 0 ? 0 : random.Next(20);
                string text;
                if (kind < 7)
                {
                    var row = new Param.Row(id, name, param);
                    var raw = kind == 0 ? new byte[param.RowSize] : RawData();
                    row.SetRawData(raw);
                    param.InsertRow(kind < 3 ? before.Count : index, row);
                    text = $"insert\t{(kind < 3 ? before.Count : index)}\t{id}\t{name ?? "null"}\t{Convert.ToHexString(raw)}";
                }
                else if (kind < 9)
                {
                    param.AddRow(new Param.Row(before[index]) { ID = id });
                    text = $"copy\t{index}\t{id}";
                }
                else if (kind < 12)
                {
                    param.RemoveRowAt(index);
                    text = $"remove\t{index}";
                }
                else if (kind < 14)
                {
                    var order = Enumerable.Range(0, before.Count).ToArray();
                    random.Shuffle(order);
                    order = order[..^random.Next(Math.Min(3, before.Count))];
                    param.Rows = order.Select(i => before[i]).ToList();
                    text = $"order\t{string.Join(',', order)}";
                }
                else if (kind < 18 || step % 40 != 0)
                {
                    var c = random.Next(param.Columns.Count);
                    var value = RandomValue(random, param.Columns[c], c);
                    param.Columns[c].SetValue(before[index], value);
                    text = $"set\t{index}\t{c}\t{EditorText(value)}";
                }
                else
                {
                    param.ClearRows();
                    text = "clear";
                }

                // The finalizer would free the data at any later time, even while a row is being added
                foreach (var row in before.Except(param.Rows))
                    GC.SuppressFinalize(row);
                steps.Add($"{Hash(param.Write())}\t{(param[id] is { } found ? param.IndexOfRow(found) : -1)}\t{id}\t{text}");
            }
            return steps;
        }));
    }

    /// <summary>Files right at the limits of what a condition allows, as in damaged.txt</summary>
    private static void Edges(Fixtures fixtures)
    {
        var cases = new List<object>();
        void Add(string name, string xml, byte[] data) => cases.Add(new
        {
            Name = name,
            Def = xml,
            Data = Convert.ToHexString(data),
            Param = DamagedParam(data, ReadXml(xml, true)),
            Cells = DamagedCells(data, ReadXml(xml, false))
        });
        static string Def(string type, int version, string fields) =>
            $"<PARAMDEF><ParamType>{type}</ParamType><DataVersion>{version}</DataVersion><BigEndian>False</BigEndian><Unicode>True</Unicode><FormatVersion>203</FormatVersion><Fields>"
            + string.Concat(fields.Split(';').Select(f => $"<Field Def=\"{f}\" />")) + "</Fields></PARAMDEF>";
        static byte[] Rows(string xml, byte format2D, byte[] row, int count, bool bigEndian = false, int padding = -1)
        {
            var param = new Param(ReadXml(xml, true), bigEndian) { Format2D = (Param.FormatFlags1)format2D };
            for (int i = 0; i < count; i++)
            {
                var added = new Param.Row(i, $"{i}", param);
                var raw = new byte[param.RowSize];
                row.AsSpan(0, Math.Min(row.Length, raw.Length)).CopyTo(raw);
                added.SetRawData(raw);
                param.AddRow(added);
            }
            typeof(Param).GetField("_legacyNameLayout", BindingFlags.Instance | BindingFlags.NonPublic).SetValue(param, padding >= 0);
            typeof(Param).GetField("_legacyStringsPadding", BindingFlags.Instance | BindingFlags.NonPublic).SetValue(param, Math.Max(padding, 0));
            return param.Write();
        }

        // Bits that belong to no field: SoulsFormats refuses to read them if they are set
        foreach (var fields in new[] { "u8 a:3;u8 b", "u8 a:3;u16 b:4;u16 c:12", "u8 a:3;dummy8 b:5;u8 c:2", "u8 a:5;u8 b:5", "u32 a:20;dummy8 b[1]", "u16 a:9" })
        foreach (var set in new byte[] { 0x00, 0x04, 0x08, 0xFF })
            Add($"{fields} {set}", Def("BITS", 1, fields), Rows(Def("BITS", 1, fields), 0, Enumerable.Repeat(set, 8).ToArray(), 2));

        // Paramdefs that aren't quite the param's
        var words = Def("WORDS", 3, "s32 a;s32 b");
        foreach (var (name, xml) in new[] { ("same", words), ("version", Def("WORDS", 4, "s32 a;s32 b")), ("type", Def("WORD", 3, "s32 a;s32 b")), ("size", Def("WORDS", 3, "s32 a")) })
            Add(name, xml, Rows(words, 0, [1, 2, 3, 4, 5, 6, 7, 8], 2));

        // Only version 6 with 32 bytes is repaired
        foreach (var version in new[] { 5, 6, 7 })
        foreach (var size in new[] { 28, 32, 36 })
        {
            var sound = Def("SOUND_CUTSCENE_PARAM_ST", version, $"dummy8 data[{size}]");
            Add($"sound {version} {size}", sound, Rows(sound, 0x85, [1, 2, 3], 2));
            Add($"sound {version} {size} as 36", Def("SOUND_CUTSCENE_PARAM_ST", version, "dummy8 data[36]"), Rows(sound, 0x85, [1, 2, 3], 2));
        }

        // The param type at the very end, or right after it
        for (int distance = -2; distance <= 2; distance++)
        {
            foreach (var count in new[] { 0, 1, 2 })
            {
                var data = Rows(words, 0x85, [1, 2, 3], count);
                BitConverter.TryWriteBytes(data.AsSpan(0x10), (long)data.Length + distance);
                Add($"type offset {distance} {count}", words, data);
            }
        }

        // Demon's Souls strings offsets
        foreach (var padding in new[] { 0, 1, 15, 16, 17 })
        foreach (var count in new[] { 0, 1, 2 })
            Add($"legacy {padding} {count}", words, Rows(words, 0, [1, 2, 3], count, true, padding));

        fixtures.Json("edges.json", cases);
    }

    // ---- Damaged files ----

    /// <summary>
    /// What C# makes of damaged files, as a hash per file. The Rust test makes the same changes to the same files, so
    /// that it accepts and rejects the same ones and gets the same values out of them.
    /// </summary>
    private static void Damaged(Fixtures fixtures)
    {
        var paramDef = ReadXml(SampleDef, true);
        var cellDef = ReadXml(SampleDef, false);
        var lines = new List<string>();
        foreach (var bigEndian in new[] { false, true })
        foreach (byte format2D in new byte[] { 0x00, 0x01, 0x03, 0x05, 0x85 })
        foreach (var rowCount in new[] { 1, 3 })
        {
            var random = new Random(format2D);
            var param = new Param(paramDef, bigEndian)
            {
                Format2D = (Param.FormatFlags1)format2D,
                Format2E = (Param.FormatFlags2)(format2D >= 5 ? 1 : 0)
            };
            for (int i = 0; i < rowCount; i++)
            {
                var row = new Param.Row(i + 1, i == 1 ? null : $"row {i}", param);
                Randomize(random, param, row);
                param.AddRow(row);
            }
            if (bigEndian && format2D == 0)
            {
                typeof(Param).GetField("_legacyNameLayout", BindingFlags.Instance | BindingFlags.NonPublic).SetValue(param, true);
                typeof(Param).GetField("_legacyStringsPadding", BindingFlags.Instance | BindingFlags.NonPublic).SetValue(param, 6);
            }
            var data = param.Write();
            lines.Add($"param {Convert.ToHexString(data)}");
            lines.Add(string.Join(' ', Damage(data, DamagedCount).Select(d => $"{DamagedParam(d, paramDef)}{DamagedCells(d, cellDef)}")));
        }

        foreach (var version in FormatVersions)
        {
            var def = ReadXml(SampleDef.Replace(">203<", $">{version}<"), false);
            def.BigEndian = version % 2 == 0;
            def.Unicode = version % 3 != 0;
            var data = def.Write();
            lines.Add($"paramdef {Convert.ToHexString(data)}");
            lines.Add(string.Join(' ', Damage(data, DamagedCount).Select(d => ShortHash(() =>
            {
                var read = PARAMDEF.Read(d);
                return Describe(read) + Hash((byte[])Try(() => read.Write())) + Hash((string)Try(() => WriteXml(read, 3, true)));
            }))));
        }

        // .NET is stricter about the XML declaration than needed, so it stays out
        foreach (var xml in new[] { SampleDef, SignedDef }.Select(x => x[x.IndexOf("<PARAMDEF")..].ReplaceLineEndings("\n")))
        {
            lines.Add($"xml {Convert.ToHexString(Encoding.UTF8.GetBytes(xml))}");
            lines.Add(string.Join(' ', DamageText(xml, DamagedCount * 4).Select(d => ShortHash(() => Describe(ReadXml(d, true))))));
        }

        const string tdfText = "\"TYPE_ENUM\"\n\"s16\"\n\"first, second\",\"1\"\n,\"-2\"\n\"\",\"300\"\n\"é名\",\"4\"\n";
        lines.Add($"tdf {Convert.ToHexString(Encoding.UTF8.GetBytes(tdfText))}");
        lines.Add(string.Join(' ', DamageText(tdfText, DamagedCount * 4).Select(d => ShortHash(() =>
        {
            var tdf = new PARAMTDF(d);
            return Describe(tdf) + tdf.Write().ReplaceLineEndings("\n");
        }))));
        fixtures.Bytes("damaged.txt", Lines(lines));
    }

    private const int DamagedCount = 150;

    /// <summary>A generator that is a line in Rust too</summary>
    private sealed class Lcg(ulong state)
    {
        public int Next(int limit)
        {
            state = unchecked(state * 6364136223846793005 + 1442695040888963407);
            return (int)((state >> 33) % (ulong)limit);
        }
    }

    private static IEnumerable<byte[]> Damage(byte[] data, int count)
    {
        var random = new Lcg(1);
        for (int n = 0; n < count; n++)
        {
            var damaged = (byte[])data.Clone();
            switch (random.Next(8))
            {
                case 0:
                    damaged = damaged[..random.Next(data.Length)];
                    break;
                case 1:
                    damaged = [.. damaged, (byte)random.Next(3)];
                    break;
                default:
                    // Mostly in the header
                    var i = random.Next(3) != 0 ? random.Next(Math.Min(data.Length, 0xA0)) : random.Next(data.Length);
                    damaged[i] = random.Next(3) switch
                    {
                        0 => (byte)random.Next(256),
                        1 => (byte)(damaged[i] ^ 1 << random.Next(8)),
                        _ => (byte)(damaged[i] + 1)
                    };
                    break;
            }
            yield return damaged;
        }
    }

    private static IEnumerable<string> DamageText(string text, int count)
    {
        const string characters = " \t<>/\"'=&;[]()0123456789.,-+!?axAX_#%\u00A0é名";
        var random = new Lcg(2);
        for (int n = 0; n < count; n++)
        {
            int i = random.Next(text.Length);
            var c = characters[random.Next(characters.Length)];
            yield return random.Next(3) switch
            {
                0 => text.Remove(i, 1),
                1 => text.Insert(i, c.ToString()),
                _ => text.Remove(i, 1).Insert(i, c.ToString())
            };
        }
    }

    private static string DamagedParam(byte[] data, PARAMDEF def)
    {
        // Rows that aren't evenly spaced are read from the wrong places in C#, or share their data. Rust does neither.
        if (Try(() => PARAM.Read(data)) is PARAM { Rows.Count: > 1 } cells)
        {
            var offsets = cells.Rows.Select(r => (long)typeof(PARAM.Row).GetField("DataOffset", BindingFlags.Instance | BindingFlags.NonPublic).GetValue(r)).ToList();
            if (offsets.Where((offset, i) => offset != offsets[0] + i * (offsets[1] - offsets[0])).Any())
                return "uneven";
        }

        return ShortHash(() =>
        {
            var param = ReadParam(data);
            var text = DescribeParam(param);
            return text + Try(() =>
            {
                param.ApplyParamdef(def);
                return DescribeParam(param) + Hash(param.Write());
            });
        });
    }

    /// <summary>
    /// Param.Read without the finalizers of the rows. They end the process some time later if the param wasn't read to
    /// the end, or if rows share data.
    /// </summary>
    private static Param ReadParam(byte[] data)
    {
        var param = new Param();
        try
        {
            typeof(Param).GetMethod("Read", BindingFlags.Instance | BindingFlags.NonPublic, [typeof(BinaryReaderEx)])
                .Invoke(param, [new BinaryReaderEx(false, data)]);
        }
        finally
        {
            foreach (var row in param.Rows)
                GC.SuppressFinalize(row);
        }
        return param;
    }

    private static string DamagedCells(byte[] data, PARAMDEF def)
    {
        return ShortHash(() =>
        {
            var param = PARAM.Read(data);
            return $"{param.ParamType ?? "null"}\t{param.DetectedSize}\n" + Try(() =>
            {
                var fits = param.ApplyParamdefCarefully(def);
                param.ApplyParamdef(def);
                return fits + DescribeParam(param) + Hash(param.Write());
            });
        });
    }

    /// <summary>24 bits, or "error"</summary>
    private static string ShortHash(Func<string> action) => Try(action) is string text ? Hash(text)[..6] : "error.";

    private static string DescribeParam(Param param)
    {
        var text = new StringBuilder($"{param.ParamType ?? "null"}\t{param.BigEndian}\t{(int)param.Format2D}\t{(int)param.Format2E}\t{param.ParamdefFormatVersion}\t{param.Unk06}\t{param.ParamdefDataVersion}\t{param.RowSize}\n");
        foreach (var row in param.Rows)
        {
            text.Append($"{row.ID}\t{row.Name ?? "null"}");
            foreach (var column in param.Columns)
                text.Append($"\t{Describe(column.GetValue(row))}");
            text.Append('\n');
        }
        return text.ToString();
    }

    private static string DescribeParam(PARAM param)
    {
        var text = new StringBuilder($"{param.ParamType ?? "null"}\t{param.BigEndian}\t{(int)param.Format2D}\t{(int)param.Format2E}\t{param.ParamdefFormatVersion}\t{param.Unk06}\t{param.ParamdefDataVersion}\t{param.DetectedSize}\n");
        foreach (var row in param.Rows)
        {
            text.Append($"{row.ID}\t{row.Name ?? "null"}");
            foreach (var cell in row.Cells)
                text.Append($"\t{Describe(cell.Value)}");
            text.Append('\n');
        }
        return text.ToString();
    }

    private static void Randomize(Random random, Param param, Param.Row row)
    {
        for (int i = 0; i < param.Columns.Count; i++)
            param.Columns[i].SetValue(row, RandomValue(random, param.Columns[i], i));
    }

    /// <summary>A value of the column's type. Bit fields sometimes get one that is too large for them.</summary>
    private static object RandomValue(Random random, Param.Column column, int index, int bits = 32)
    {
        var number = bits == 2 ? (int)random.NextInt64(-2, 2) : (int)random.NextInt64(int.MinValue, 1L << 31);
        string[] texts = ["", "abc", "とても長いテキスト", "é♥😀"];
        var type = column.ValueType;
        if (type == typeof(sbyte)) return (sbyte)number;
        if (type == typeof(byte)) return (byte)number;
        if (type == typeof(short)) return (short)number;
        if (type == typeof(ushort)) return (ushort)number;
        if (type == typeof(int)) return number;
        if (type == typeof(uint)) return (uint)number;
        if (type == typeof(float)) return index % 3 == 0 ? number / 65536f : MathF.Round(number / 1e7f, index % 4);
        if (type == typeof(double)) return number / 4096d;
        if (type == typeof(string)) return texts[(number & 0xFF) % texts.Length];
        var bytes = new byte[column.Def.ArrayLength];
        random.NextBytes(bytes);
        return bytes;
    }

    // ---- Shared ----

    /// <summary>A value with its type, as the Rust tests write it</summary>
    private static string Describe(object value) => value == null ? "null" : $"{value.GetType().Name}:{EditorText(value)}";

    /// <summary>The Param Editor's text for a value (ParamUtils.ToParamEditorString)</summary>
    private static string EditorText(object value) => value is byte[] bytes ? $"[{string.Join('|', bytes)}]" : value.ToString();

    /// <summary>Null if C# throws; Rust must fail then too</summary>
    private static object Try(Func<object> action)
    {
        try
        {
            return action();
        }
        catch (Exception)
        {
            return null;
        }
    }

    private static PARAMDEF TryRead(Func<PARAMDEF> action) => (PARAMDEF)Try(action);

    private static PARAMDEF ReadXml(string xml, bool versionAware)
    {
        var path = Path.GetTempFileName();
        try
        {
            File.WriteAllText(path, xml);
            return PARAMDEF.XmlDeserialize(path, versionAware);
        }
        finally
        {
            File.Delete(path);
        }
    }

    private static string WriteXml(PARAMDEF def, int version, bool includeOffsets)
    {
        var path = Path.GetTempFileName();
        try
        {
            def.XmlSerialize(path, version, includeOffsets);
            // Keeps the byte order mark, which ReadAllText would remove
            return Encoding.UTF8.GetString(File.ReadAllBytes(path)).ReplaceLineEndings("\n");
        }
        finally
        {
            File.Delete(path);
        }
    }

    private static string AssetsFolder { get; } = Path.GetFullPath(Path.Join(SourceFolder(), "..", "..", "..", "src", "Smithbox.Data", "Assets", "PARAM"));

    private static string SourceFolder()
    {
        var project = typeof(Fixtures).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        return Path.Join(project, "Generators");
    }

    private static IEnumerable<string> DefFiles()
    {
        return Directory.EnumerateDirectories(AssetsFolder).Order(StringComparer.Ordinal)
            .SelectMany(game => Directory.EnumerateFiles(Path.Join(game, "Defs"), "*.xml").Order(StringComparer.Ordinal));
    }

    private static byte[] Lines(IEnumerable<string> lines) => Encoding.UTF8.GetBytes(string.Join('\n', lines) + "\n");

    private static string Hash(string text) => text == null ? "error" : Hash(Encoding.UTF8.GetBytes(text));

    /// <summary>64-bit FNV-1a, which is a few lines in Rust too</summary>
    private static string Hash(byte[] data)
    {
        if (data == null)
            return "error";
        var hash = 0xCBF29CE484222325;
        foreach (var b in data)
            hash = unchecked((hash ^ b) * 0x100000001B3);
        return hash.ToString("x16");
    }
}
