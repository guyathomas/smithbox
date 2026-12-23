using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MaterialEditor;
using StudioCore.Interface;
using StudioCore.Renderer;
using System.Collections;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.VisualMaterialCoreFixtures;

/// <summary>
/// Materials, and what C# says of them: signatures, JSON, checks, kinds, searches (materials.json); small projects of
/// several games with what C# loads, the edits made with its actions, and the files it saves (project_*.json); and what
/// its scans find in models and textures (names.json). What it knows of each shader in the tables is in shaders.json. File contents are in Base64.
/// </summary>
public sealed class VisualMaterialCore : IFixtureGenerator
{
    public string Crate => "ed-material";

    public void Generate(Fixtures fixtures)
    {
        SetUp();
        var random = new Random(4800);
        var materials = Enumerable.Range(0, 18).Select(i => i % 2 == 0 ? (object)Make.Mtd(random) : Make.Matbin(random)).ToList();
        fixtures.Json("core/materials.json", Describe.All(materials, random, 60));
        fixtures.Json("core/names.json", Names.All(random));
        fixtures.Json("core/shaders.json", Shaders.All());
        fixtures.Bytes("core/Usage.json", Encoding.UTF8.GetBytes(Cache(typeof(MaterialUsage), new
        {
            ScannedAt = "2026-01-02T03:04:05.1234567Z", Containers = 3, Flvers = 2, Uses = new Dictionary<string, object>
            {
                ["a<b>'é"] = new[] { new MaterialUse("/chr/c1000.chrbnd.dcx", "c1000", "Character", "c1000.flver"), new MaterialUse("/parts/日本.partsbnd.dcx", "日本", "Part", "Plain & \"b\".flver") },
                ["B"] = new[] { new MaterialUse("/chr/c1000.chrbnd.dcx", "c1000", "Character", "c1000.flver") }, ["C"] = Array.Empty<MaterialUse>()
            }
        })));
        fixtures.Bytes("core/Textures.json", Encoding.UTF8.GetBytes(Cache(typeof(MaterialTextureIndex), new
        {
            ScannedAt = "2026-01-02T03:04:05Z", Containers = new[] { "/chr/c1000.texbnd.dcx", "/parts/日本.tpf" }, Names = new Dictionary<string, int[]> { ["a+b"] = [0, 1], ["Ｂ"] = [1], ["ｂ2"] = [] }
        })));
        foreach (var project in Project.Cases())
        {
            var temp = Directory.CreateTempSubdirectory("VisualMaterialCore").FullName;
            try
            {
                fixtures.Json($"core/project_{project.Name}.json", project.Run(temp));
            }
            finally
            {
                Directory.Delete(temp, true);
            }
        }
    }

    /// <summary>What a scan writes, through its own type.</summary>
    private static string Cache(Type scan, object content)
    {
        var type = scan.GetNestedType("Cache", BindingFlags.NonPublic);
        return JsonSerializer.Serialize(JsonSerializer.Deserialize(JsonSerializer.Serialize(content), type), type);
    }

    public static void SetUp()
    {
        var root = typeof(VisualMaterialCore).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        CFG.Current.Project.Project_Scan_Directory_For_Additions = true;
        // That is a tool of its own, and the projects here have a damaged file
        CFG.Current.Project.Project_Check_Files_On_Save = false;
        LOC.Setup();
        LOC.Load();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(b => b.AddProvider(new ErrorLog()));
    }

    /// <summary>Shows what C# couldn't load or save.</summary>
    private sealed class ErrorLog : ILoggerProvider, ILogger
    {
        public ILogger CreateLogger(string name) => this;
        public IDisposable BeginScope<T>(T state) => null;
        public bool IsEnabled(LogLevel level) => level >= LogLevel.Warning;
        public void Log<T>(LogLevel level, EventId id, T state, Exception error, Func<T, Exception, string> format)
        {
            if (IsEnabled(level))
                Console.Error.WriteLine($"{format(state, error)} {error?.Message}");
        }
        public void Dispose() { }
    }
}

/// <summary>Materials of random content, of the kind that the games have and with faults that the checks look for.</summary>
public static class Make
{
    public static readonly string[] Shaders =
    [
        @"N:\GR\data\Shader\M[AMSN_V][Mb2]_Emissive.spx", "N:/SPRJ/data/shader/c[a]_glow.spx", @"N:\X\P[ARSN]_e.spx", @"N:\X\S[D]_2m.spx", @"N:\X\FRPG_Water.spx", @"N:\X\Snow_NoLight.spx",
        @"N:\X\Fur[Ov_N]_Edge.spx", @"N:\X\Phn_Alp_em.spx", "Plain", @"N:\X\Hair[DetailBlend].Scroll.spx", ""
    ];

    public static readonly string[] Params =
    [
        "g_BlendMode", "g_LightingType", "g_SpecularPower", "g_DiffuseMapColor", "g_TexScroll_0", "C_Emissive__Color", "M_Scroll_UV", "Layers[0].Sharpness", "名前", "a \"b\" <c>&'+`", "g_Unk", ""
    ];

    public static readonly string[] Textures =
    [
        "g_Diffuse", "g_DiffuseTexture2", "g_Bumpmap", "M_AMSN__snp_Texture2D_2_AlbedoMap_0", "M_AMSN__snp_Texture2D_7_NormalMap_4", "C_MetallicMap", "g_DetailBumpmap", "Emissive_Mask", ""
    ];

    public static readonly string[] Paths =
    [
        "", @"N:\GR\data\Other\SysTex\SYSTEX_DummyBurn_em.tif", "N:/FDP/data/tex/c1000_BODY_a.TIF", @"N:\GR\data\Model\asset\aeg007\tex\AEG007_001_a.tif", "a", "  ", @"N:\日本\ｶﾅ.tga", "c1000_body_A.tpf.dcx"
    ];

    private static readonly float[] Floats = [0, 1, -1, 0.5f, 0.1f, 1.0f / 3, 1e-7f, 123456792, 1e20f, -0.0f, 3.4028235e38f, 1e-45f, 255, 0.99999994f];

    private static T Of<T>(this Random random, T[] values) => values[random.Next(values.Length)];

    public static float Float(Random random) => random.Next(3) == 0 ? (float)(random.NextDouble() * 200 - 100) : random.Of(Floats);

    private static string Changed(Random random, string text) => random.Next(5) == 0 ? text + random.Next(3) : text;

    private static object Value(Random random, string type) => type switch
    {
        "Bool" => random.Next(2) == 0,
        "Int" => random.Next(6) == 0 ? random.Next(int.MinValue, int.MaxValue) : random.Next(-2, 36),
        "Int2" => Enumerable.Range(0, 2).Select(_ => random.Next(-300, 300)).ToArray(),
        "Float" => Float(random),
        _ => Enumerable.Range(0, type[^1] - '0').Select(_ => Float(random)).ToArray()
    };

    public static object Param(Random random, bool isMtd)
    {
        var name = Changed(random, random.Of(Params));
        if (isMtd)
        {
            var type = random.Of(new[] { "Bool", "Int", "Int2", "Float", "Float2", "Float3", "Float4" });
            return new MTD.Param(name, Enum.Parse<MTD.ParamType>(type), Value(random, type));
        }
        else
        {
            var type = random.Of(new[] { "Bool", "Int", "Int2", "Float", "Float2", "Float3", "Float4", "Float5" });
            var param = new MATBIN.Param { Name = name, Type = Enum.Parse<MATBIN.ParamType>(type) };
            param.Value = Value(random, type);
            param.Key = random.Next(8) == 0 ? (uint)random.Next() : MaterialKeys.Compute(name);
            return param;
        }
    }

    public static MTD.Texture Texture(Random random)
    {
        var isExtended = random.Next(2) == 0;
        return new MTD.Texture
        {
            Type = Changed(random, random.Of(Textures)), Extended = isExtended, UVNumber = random.Next(0, 4), ShaderDataIndex = random.Next(-1, 9), Path = isExtended ? random.Of(Paths) : "",
            UnkFloats = isExtended ? Enumerable.Range(0, random.Next(3)).Select(_ => Float(random)).ToList() : []
        };
    }

    public static MATBIN.Sampler Sampler(Random random)
    {
        var type = Changed(random, random.Of(Textures));
        return new MATBIN.Sampler
        {
            Type = type, Path = random.Of(Paths), Key = random.Next(8) == 0 ? 7 : MaterialKeys.Compute(type), Unk14 = random.Next(2) == 0 ? Vector2.Zero : new Vector2(Float(random), Float(random))
        };
    }

    public static MTD Mtd(Random random) => new()
    {
        ShaderPath = random.Of(Shaders), Description = random.Of(new[] { "", "説明", "A material", "x\r\ny" }),
        Params = Enumerable.Range(0, random.Next(7)).Select(_ => (MTD.Param)Param(random, true)).ToList(), Textures = Enumerable.Range(0, random.Next(5)).Select(_ => Texture(random)).ToList()
    };

    public static MATBIN Matbin(Random random)
    {
        var source = random.Of(new[] { @"N:\GR\data\INTERROOT_win64\material\matxml\c4800_Body.matxml", "", @"N:\GR\data\matxml\AEG099_[A]_1.matxml" });
        return new MATBIN
        {
            ShaderPath = random.Of(Shaders), SourcePath = source, Key = random.Next(6) == 0 ? 1 : MaterialKeys.Compute(source),
            Params = Enumerable.Range(0, random.Next(7)).Select(_ => (MATBIN.Param)Param(random, false)).ToList(), Samplers = Enumerable.Range(0, random.Next(5)).Select(_ => Sampler(random)).ToList()
        };
    }

    public static byte[] Write(object material) => material switch { MTD m => m.Write(), MATBIN m => m.Write(), _ => throw new ArgumentException() };

    public static object Read(object material, byte[] bytes) => material is MTD ? MTD.Read(bytes) : MATBIN.Read(bytes);
}

/// <summary>What C# says of materials outside of a project.</summary>
public static class Describe
{
    private static readonly string[] Keys =
    [
        @"N:\GR\data\INTERROOT_win64\material\matbin\M[Mb1]_Rock.matbin", "N:/x/P_Metal[DSB]_e.mtd", @"N:\GR\data\matbin\c4800_Body.matbin", "A[A]_em.mtd", @"x\FurCoat_[Ov_AN].matbin", "S_Ocean_Snow_m.mtd", "plain", @"M\Glow-Transparency Alpha.mtd"
    ];

    public static object All(List<object> made, Random random, int queries)
    {
        var bytes = made.Select(Make.Write).ToList();
        var materials = made.Zip(bytes, Make.Read).ToList();
        var texts = new List<string>();
        return new
        {
            Materials = materials.Select((m, i) =>
            {
                var key = Keys[random.Next(Keys.Length)];
                var json = Text(() => MaterialJson.From(MaterialBank.ShortNameOf(key), m).ToText());
                if (json != null)
                    texts.Add(json);
                return new
                {
                    Key = key, Data = Convert.ToBase64String(bytes[i]), Rewritten = Convert.ToBase64String(Make.Write(m)), Signature = MaterialEntries.Signature(m), Json = json?.ReplaceLineEndings("\n"),
                    Findings = Findings(MaterialChecks.Check(m)), Kinds = (int)MaterialKinds.Classify(key, m), Entries = Entries(m).Select(e => Text(() => MaterialJson.FromEntry(e.entry).ToText())?.ReplaceLineEndings("\n")).ToArray()
                };
            }).ToArray(),
            Set = new MaterialJson.SetJson
            {
                Materials = materials.Take(2).Select((m, i) => new MaterialJson.SetEntryJson { Binder = $"/material/all{i}.matbinbnd.dcx", Key = Keys[i], Material = MaterialJson.From("名", m) }).ToList()
            }.ToText().ReplaceLineEndings("\n"),
            Queries = Enumerable.Range(0, queries).Select(_ => Query(random, materials)).ToArray(),
            Edits = Enumerable.Range(0, queries).Select(_ => ValueEdit(random)).ToArray(),
            Paths = Enumerable.Range(0, queries / 4).Select(_ => PathEdit(random)).ToArray(),
            Json = texts.SelectMany(t => Enumerable.Range(0, queries / 20).Select(_ => Damage(random, t))).Take(queries).Select(Import).ToArray(),
            Templates = Templates(materials)
        };
    }

    private static string Text(Func<string> write)
    {
        try
        {
            return write();
        }
        catch (ArgumentException)
        {
            // Numbers that JSON doesn't have
            return null;
        }
    }

    public static string[] Findings(IEnumerable<MaterialFinding> findings) => findings.Select(f => string.Join("|", new object[] { f.Severity, f.Code, f.Target }.Concat(f.Args))).ToArray();

    public static IEnumerable<(object entry, string list)> Entries(object material) => MaterialQueryMatcher.Entries(material);

    private static object Query(Random random, List<object> materials)
    {
        string Some(params string[] texts) => random.Next(2) == 0 ? "" : texts[random.Next(texts.Length)];
        var query = new MaterialQuery(Some("m", " BODY ", "c4800_Body", "x"), Some("glow", ".SPX", "plain", "n:"), Some("g_", "map", "G_BLENDMODE", "名"),
            Some("1", "0.5", "true", "0", " 1.0 ", "-1", "1e20", "1,", "abc", "2, ", "+5", ".5", "1,000", "NaN", "infinity"), Some("tex", "SYSTEX", ".tif", "日本", "a"),
            (MaterialComparison)random.Next(4), random.Next(3) == 0);
        return new
        {
            query.Material, query.Shader, query.Entry, query.Value, query.Path, Comparison = query.Comparison.ToString(), query.Exact, query.HasAny, query.MatchesEntries,
            Found = materials.SelectMany((m, i) => MaterialQueryMatcher.MatchMaterial(query, "c4800_Body", m)
                ? Entries(m).Select((e, at) => (e, at)).Where(e => MaterialQueryMatcher.MatchEntry(query, e.e.entry)).Select(e => $"{i}:{e.at}").Prepend($"{i}") : []).ToArray()
        };
    }

    private static object ValueEdit(Random random)
    {
        var param = (MATBIN.Param)Make.Param(random, false);
        var operation = (MaterialValueEdit.Operation)random.Next(3);
        var inputs = new[] { "1", "0.5", "true", "FALSE", " 0 ", "1, 2", "1 2 3", "1;2;3;4", "2.5", "3.5", "-0.5", "1e40", "x", "", ",", "1,,2", "1 2 3 4 5", "1e10", "NaN", "+3", "1 x", "infinity", "-1e10" };
        var input = inputs[random.Next(inputs.Length)];
        var isChanged = MaterialValueEdit.TryApply(param.Value, operation, input, out var result);
        return new { Type = param.Type.ToString(), Value = MaterialEntries.ValueText(param.Value), Shown = MaterialQueryMatcher.ValueText(param.Value), Operation = operation.ToString(), Input = input, Result = isChanged ? MaterialEntries.ValueText(result) : null };
    }

    private static string[] PathEdit(Random random)
    {
        var (path, find, replace) = (Make.Paths[random.Next(Make.Paths.Length)], new[] { "a", "TEX", @"\", "日本", "", "c1000", "zz" }[random.Next(7)], new[] { "", "b", "aa", @"\\" }[random.Next(4)]);
        return [path, find, replace, MaterialValueEdit.ReplaceInPath(path, find, replace)];
    }

    /// <summary>JSON as somebody could have edited it.</summary>
    private static string Damage(Random random, string text)
    {
        (string, string)[] changes =
        [
            ("Smithbox Material", "Other"), ("\"Kind\": \"MTD\"", "\"Kind\": \"MATBIN\""), ("\"Kind\": \"MATBIN\"", "\"Kind\": \"MTD\""), ("Float4", "Float9"), ("Float3", "Float2"), ("Int", "Bool"), ("\"Floats\"", "\"Ints\""), ("\"Params\"", "\"Parameters\""),
            ("\"Type\"", "\"type\""), ("true", "1"), ("\"Version\": 1", "\"Version\": 2"), ("[", "[ 1,"), ("\"Path\": \"\"", "\"Path\": null"), ("\"Name\"", "\"Name\": null, \"Other\""), ("Float\"", "FLOAT\""), ("\"Unk14\": [", "\"Unk14\": [ 5,"), ("}", ""),
            ("\"Samplers\"", "\"Textures\""), ("\"ShaderPath\"", "\"Extra\": {}, \"ShaderPath\""), ("\"Bool\": ", "\"Bool\": null, \"Bool\": "), ("0", "0.0"), ("\"Type\": \"Int\"", "\"Type\": \"4\""), ("{", "// a comment\n{")
        ];
        var (from, to) = changes[random.Next(changes.Length)];
        var at = Enumerable.Range(0, text.Length).Where(i => string.CompareOrdinal(text, i, from, 0, from.Length) == 0).ToList();
        if (at.Count == 0)
            return text;
        var place = at[random.Next(at.Count)];
        return text[..place] + to + text[(place + from.Length)..];
    }

    private static object Import(string text)
    {
        var json = MaterialJson.FromText(text);
        string error = null;
        object material = null;
        try
        {
            material = json?.ToMaterial(out error);
        }
        catch (Exception e)
        {
            error = $"!{e.GetType().Name}";
        }
        return new { Text = text.ReplaceLineEndings("\n"), IsMaterial = json != null, json?.Kind, json?.Name, Error = error, Signature = material == null ? null : MaterialEntries.Signature(material) };
    }

    private static object Templates(List<object> materials)
    {
        // Few shaders, so that several materials share one
        var shared = materials.Select((m, i) => (material: Make.Read(m, Make.Write(m)), i)).ToList();
        foreach (var (m, i) in shared)
        {
            var shader = i % 6 < 4 ? "Shared.spx" : "SHARED2.spx";
            if (m is MTD mtd) mtd.ShaderPath = shader; else ((MATBIN)m).ShaderPath = i % 4 == 1 ? shader.ToUpperInvariant() : shader;
        }
        var bank = new MaterialBank("Test", null, null);
        var (mtds, matbins) = (new MTDWrapper(null, new(), null), new MATBINWrapper(null, new(), null));
        foreach (var (m, i) in shared)
        {
            if (m is MTD mtd) mtds.Entries[$"{i}.mtd"] = new MTDFileWrapper($"{i}.mtd", mtd); else matbins.Entries[$"{i}.matbin"] = new MATBINFileWrapper($"{i}.matbin", (MATBIN)m);
        }
        bank.MTDs[new FileDictionaryEntry()] = mtds;
        bank.MATBINs[new FileDictionaryEntry()] = matbins;
        return shared.Select(m => new { Data = Convert.ToBase64String(Make.Write(m.material)), Missing = Missing(bank, m.material) }).ToArray();
    }

    /// <summary>What the other materials of the shader have and this one doesn't.</summary>
    public static string[] Missing(MaterialBank bank, object material)
    {
        var type = material is MTD ? MaterialSourceType.MTD : MaterialSourceType.MATBIN;
        bank.Templates.Get(type, "");
        SpinWait.SpinUntil(() => bank.Templates.IsReady);
        var (parms, samplers) = bank.Templates.Missing(type, material);
        string Text(TemplateSampler s) => s.Texture != null ? MaterialEntries.Signature(s.Texture) : $"S|{s.Type}|{s.Unk14}";
        return [.. parms.Select(p => $"P|{p.Name}|{p.Type}|{MaterialEntries.ValueText(p.Value)}"), .. samplers.Select(Text)];
    }
}

/// <summary>Names of materials and textures, and what the scans find in models and textures.</summary>
public static class Names
{
    public static object All(Random random)
    {
        string[] paths = [.. Make.Paths, .. Make.Shaders, @"N:\a.b\c.d.e", "x/y\\z.tpf", "A.TPF.DCX", ".mtd", "a.", "Straße.İ", "\ud83d\ude00.x"];
        return new
        {
            Keys = paths.Select(p => new { Text = p, Key = MaterialKeys.Compute(p) }).ToArray(),
            Paths = paths.Select(p => new[] { p, MaterialBank.ShortNameOf(p), MaterialBank.WithShortName(p, "new"), MaterialTextureIndex.Stem(p) }).ToArray(),
            Flvers = Flvers(random).Select(f => new { Data = Convert.ToBase64String(f), Names = FlverMaterialNames.Read(f) }).ToArray(),
            Tpfs = Tpfs(random).Select(t => new { Data = Convert.ToBase64String(t), Names = TpfTextureNames.Read(t) }).ToArray(),
            Packed = Packed().Select(p => new { Data = Convert.ToBase64String(p), Names = TpfTextureNames.PackedFileNames(p) }).ToArray()
        };
    }

    public static byte[] Flver(bool isBig, bool isUnicode, int dummies, params string[] materials)
    {
        var bw = new BinaryWriterEx(isBig);
        bw.WriteASCII("FLVER");
        bw.WriteByte(0);
        bw.WriteASCII(isBig ? "B" : "L");
        bw.WriteByte(0);
        bw.WriteInt32(0x2001A);
        bw.WriteInt32(0);
        bw.WriteInt32(0);
        bw.WriteInt32(dummies);
        bw.WriteInt32(materials.Length);
        bw.WriteBytes(new byte[0x49 - 0x1C]);
        bw.WriteBoolean(isUnicode);
        bw.WriteBytes(new byte[0x80 - 0x4A + dummies * 0x40]);
        for (var i = 0; i < materials.Length; i++)
        {
            bw.WriteInt32(0);
            bw.ReserveInt32($"Path{i}");
            bw.WriteBytes(new byte[0x18]);
        }
        for (var i = 0; i < materials.Length; i++)
        {
            bw.FillInt32($"Path{i}", materials[i] == null ? 0 : (int)bw.Position);
            if (materials[i] == null)
                continue;
            if (isUnicode)
                bw.WriteUTF16(materials[i], true);
            else
                bw.WriteShiftJIS(materials[i], true);
        }
        return bw.FinishBytes();
    }

    public static IEnumerable<byte[]> Flvers(Random random)
    {
        var plain = Flver(false, true, 1, @"N:\GR\data\mtd\C[AMSN]_日本.mtd", "", "plain.matbin", null);
        yield return plain;
        yield return Flver(true, false, 0, "a_ｶﾅ.mtd", "B/c.mtd");
        yield return Flver(false, false, 2);
        yield return plain[..0x90];
        yield return plain[..^3];
        foreach (var at in new[] { 0x14, 0x17, 0x18, 0x1B, 0x49, 0xC4, 0xC7, 0 })
        {
            var damaged = plain.ToArray();
            damaged[at] = (byte)random.Next(1, 256);
            yield return damaged;
        }
    }

    public static byte[] Tpf(byte platform, byte flag, byte encoding, bool hasFloats, params string[] names)
    {
        var isBig = platform is 1 or 2;
        var bw = new BinaryWriterEx(isBig);
        bw.WriteASCII("TPF\0");
        bw.WriteInt32(0);
        bw.WriteInt32(names.Length);
        bw.WriteBytes([platform, flag, encoding, 0]);
        for (var i = 0; i < names.Length; i++)
        {
            bw.WriteBytes(new byte[12]);
            if (platform != 0)
                bw.WriteBytes(new byte[4 + platform switch { 1 => 4, 2 => flag != 0 ? 8 : 4, 4 or 5 or 8 => 8, 10 => 12, _ => 0 }]);
            bw.ReserveInt32($"Name{i}");
            bw.WriteInt32(hasFloats ? 1 : 0);
            if (platform is 4 or 5 or 8 or 10)
                bw.WriteInt32(98);
            if (hasFloats)
            {
                bw.WriteInt32(0);
                bw.WriteInt32(8);
                bw.WriteBytes(new byte[8]);
            }
        }
        for (var i = 0; i < names.Length; i++)
        {
            bw.FillInt32($"Name{i}", (int)bw.Position);
            if (encoding == 1)
                bw.WriteUTF16(names[i], true);
            else
                bw.WriteShiftJIS(names[i], true);
        }
        return bw.FinishBytes();
    }

    public static IEnumerable<byte[]> Tpfs(Random random)
    {
        foreach (var platform in new byte[] { 0, 1, 2, 4, 5, 8, 10, 3 })
            foreach (var hasFloats in new[] { false, true })
                yield return Tpf(platform, (byte)random.Next(2), (byte)random.Next(3), hasFloats, "c1000_a", "ｶﾅ_n", "");
        var plain = Tpf(0, 0, 1, true, "one", "two");
        yield return plain[..0x20];
        yield return plain[..^1];
        foreach (var at in new[] { 0, 8, 0xB, 0x1C, 0x1F, 0x20, 0x28, 0x2B })
        {
            var damaged = plain.ToArray();
            damaged[at] = (byte)random.Next(2, 256);
            yield return damaged;
        }
    }

    public static IEnumerable<byte[]> Packed()
    {
        BinderFile[] files = [new(Binder.FileFlags.Flag1, 0, "aeg_a.tpf.dcx", Array.Empty<byte>()), new(Binder.FileFlags.Flag1, 1, @"N:\x\AEG_N.tpf", Array.Empty<byte>())];
        new BXF3 { Version = "07D7R6", Files = [.. files] }.Write(out byte[] old, out _);
        new BXF4 { Version = "07D7R6", Files = [.. files] }.Write(out byte[] current, out _);
        return [old, current, old[..0x30], current[..0x50], Encoding.ASCII.GetBytes("BHFx"), Encoding.ASCII.GetBytes("BND4")];
    }
}

/// <summary>A small project of one game: what C# loads from it, some edits, and what it saves.</summary>
public sealed class Project
{
    public string Name;
    private ProjectType Game;
    private DCXType Compression;
    private (string Path, string Folder, bool IsMtd)[] Binders;

    private bool IsOld => Game is ProjectType.DES or ProjectType.DS1 or ProjectType.DS1R;

    public static IEnumerable<Project> Cases()
    {
        const string mtd = "mtd/allmaterialbnd.mtdbnd.dcx";
        yield return new() { Name = "des", Game = ProjectType.DES, Compression = DCXType.DCX_EDGE, Binders = [("mtd/mtd.mtdbnd.dcx", @"N:\DemonsSoul\data\DVDROOT\mtd\", true)] };
        yield return new() { Name = "ds1", Game = ProjectType.DS1, Compression = DCXType.None, Binders = [("mtd/Mtd.mtdbnd", @"N:\FRPG\data\INTERROOT_win32\mtd\", true)] };
        yield return new() { Name = "ds3", Game = ProjectType.DS3, Compression = DCXType.DCX_DFLT_10000_44_9, Binders = [(mtd, @"N:\FDP\data\INTERROOT_win64\mtd\", true)] };
        yield return new() { Name = "sdt", Game = ProjectType.SDT, Compression = DCXType.DCX_DFLT_10000_44_9, Binders = [(mtd, "", true)] };
        yield return new()
        {
            Name = "er", Game = ProjectType.ER, Compression = DCXType.DCX_DFLT_11000_44_9,
            Binders = [(mtd, @"N:\GR\data\INTERROOT_win64\mtd\", true), ("material/allmaterial.matbinbnd.dcx", @"N:\GR\data\INTERROOT_win64\material\matbin\", false),
                ("material/allmaterial_dlc01.matbinbnd.dcx", @"N:\GR\data\INTERROOT_win64\material\matbin\", false)]
        };
        yield return new() { Name = "ac6", Game = ProjectType.AC6, Compression = DCXType.DCX_DFLT_11000_44_9_15, Binders = [("material/allmaterial.matbinbnd.dcx", @"N:\FNR\data\INTERROOT_win64\material\matbin\", false)] };
    }

    /// <summary>A material without faults, the way the games have them.</summary>
    private static object Plain(Random random, bool isMtd, string name, string source)
    {
        var names = Make.Params.Where(p => p != "").OrderBy(_ => random.Next()).Take(random.Next(4, 7)).ToArray();
        var textures = Make.Textures.Where(t => t != "").OrderBy(_ => random.Next()).Take(random.Next(2, 5)).ToArray();
        var shader = Make.Shaders[random.Next(3)];
        if (isMtd)
        {
            return new MTD
            {
                ShaderPath = shader, Description = "説明",
                Params = names.Select(n => { var p = (MTD.Param)Make.Param(random, true); p.Name = n; return p; }).ToList(),
                Textures = textures.Select(t => { var x = Make.Texture(random); x.Type = t; x.Extended = true; return x; }).ToList()
            };
        }
        var matbin = new MATBIN
        {
            ShaderPath = shader, SourcePath = $"{source.Replace("matbin", "matxml")}{name}.matxml",
            Params = names.Select(n => { var p = (MATBIN.Param)Make.Param(random, false); p.Name = n; MaterialKeys.Apply(p); return p; }).ToList(),
            Samplers = textures.Select(t => { var s = Make.Sampler(random); s.Type = t; MaterialKeys.Apply(s); return s; }).ToList()
        };
        MaterialKeys.Apply(matbin);
        return matbin;
    }

    private static readonly string[] Files = ["c1000_Body", "M[AMSN]_Rock", "P_Metal[DSB]_e", "Snow_Ground", "c1000_eye", "Glow", "Water_m10"];

    private byte[] Build(int seed, string folder, bool isMtd, bool isProject)
    {
        var random = new Random(seed);
        var extension = isMtd ? ".mtd" : ".matbin";
        var files = new List<(string name, byte[] bytes)>();
        foreach (var name in Files)
        {
            var material = Plain(random, isMtd, name, folder);
            if (isProject && files.Count is 1 or 4)
            {
                // Changed in the project, and with something missing
                switch (material)
                {
                    case MTD m: m.Params.RemoveAt(1); m.Params[0] = (MTD.Param)Make.Param(random, true); m.Textures.RemoveAt(0); break;
                    case MATBIN m: m.Params.RemoveAt(1); m.Samplers[^1].Path = "mine.tif"; m.Samplers.RemoveAt(0); break;
                }
            }
            files.Add(($"{folder}{name}{extension}", Make.Write(material)));
        }
        files.Insert(2, ($"{folder}readme.txt", Encoding.ASCII.GetBytes("text")));
        files.Insert(4, ($"{folder}broken{extension}", Encoding.ASCII.GetBytes("no material")));
        if (isProject)
            files.Add(($"{folder}added{extension}", Make.Write(Plain(random, isMtd, "added", folder))));
        var entries = files.Select((f, i) => new BinderFile(Binder.FileFlags.Flag1 | Binder.FileFlags.Flag6, i, f.name, f.bytes)).ToList();
        if (IsOld && isMtd)
        {
            var isBig = Game == ProjectType.DES;
            return new BND3 { Files = entries, Version = "07D7R6", BigEndian = isBig, BitBigEndian = isBig, Format = Binder.Format.IDs | Binder.Format.Names1 | Binder.Format.Names2 | Binder.Format.Compression }.Write(Compression);
        }
        return new BND4 { Files = entries, Version = "07D7R6", Format = Binder.Format.IDs | Binder.Format.Names1 | Binder.Format.Names2 | Binder.Format.Compression }.Write(Compression);
    }

    /// <summary>Models and textures for the scans, in the folder of the project.</summary>
    private void PutModels(string project)
    {
        void Put(string path, byte[] data)
        {
            Directory.CreateDirectory(Path.GetDirectoryName(Path.Join(project, path)));
            File.WriteAllBytes(Path.Join(project, path), data);
        }
        byte[] Bind(params (string name, byte[] bytes)[] files)
        {
            var entries = files.Select((f, i) => new BinderFile(Binder.FileFlags.Flag1, i, f.name, f.bytes)).ToList();
            return IsOld ? new BND3 { Files = entries, Version = "07D7R6", BigEndian = Game == ProjectType.DES, BitBigEndian = Game == ProjectType.DES }.Write(Compression) : new BND4 { Files = entries, Version = "07D7R6" }.Write(Compression);
        }
        var isBig = Game == ProjectType.DES;
        var body = Names.Flver(isBig, !isBig, 1, @"N:\x\c1000_Body.mtd", @"N:\x\C1000_BODY.matxml", @"N:\x\Glow.mtd", "");
        var (textures, platform) = (new[] { "c1000_body_a", "mine" }, isBig ? (byte)2 : (byte)0);
        var dcx = Compression == DCXType.None ? "" : ".dcx";
        var tpf = Names.Tpf(platform, 0, 1, false, textures);
        if (IsOld)
        {
            Put($"chr/c1000/c1000.chrbnd{dcx}", Bind(("N:\\x\\c1000.flver", body), ("N:\\x\\c1000.tpf", tpf), ("N:\\x\\c1000.anibnd", Bind(("inner.flver", Names.Flver(isBig, false, 0, "Glow.mtd"))))));
            Put($"chr/c1000.chrbnd{dcx}", Bind(("N:\\x\\c1000.flver", body), ("N:\\x\\c1000.tpf", tpf)));
            return;
        }
        Put("chr/c1000.chrbnd.dcx", Bind(("N:\\x\\c1000.flver", body), ("N:\\x\\c1000.tpf", tpf), ("N:\\x\\c1000.anibnd", Bind(("inner.flver.dcx", DCX.Compress(Names.Flver(false, false, 0, "Glow.mtd"), Compression))))));
        Put("parts/bd_m_1000.partsbnd.dcx", Bind(("bd_m_1000.flver", Names.Flver(false, true, 0, "new.matxml", "Glow.mtd")), ("broken.flver", [1, 2, 3]), ("bd_m_1000.tpf", Names.Tpf(0, 0, 1, true, "mine", "new_a"))));
        Put("chr/c1000.texbnd.dcx", Bind(("c1000.tpf", tpf)));
        Put("parts/common_body.tpf.dcx", DCX.Compress(Names.Tpf(0, 0, 0, false, "systex_dummyburn_em"), Compression));
        new BXF4 { Version = "07D7R6", Files = [new(Binder.FileFlags.Flag1, 0, "aeg007_001_A.tpf.dcx", DCX.Compress(Names.Tpf(0, 0, 1, false, "aeg007_001_A"), Compression))] }.Write(out byte[] header, out byte[] data);
        Put("map/m10/m10_0000.tpfbhd", header);
        Put("map/m10/m10_0000.tpfbdt", data);
    }

    public object Run(string temp)
    {
        var project = Path.Join(temp, "project");
        for (var i = 0; i < Binders.Length; i++)
        {
            foreach (var isProject in new[] { false, true })
            {
                // One of them is only in the game
                if (isProject && i == 2)
                    continue;
                var path = Path.Join(temp, isProject ? "project" : "game", Binders[i].Path);
                Directory.CreateDirectory(Path.GetDirectoryName(path));
                File.WriteAllBytes(path, Build(Name[0] + i * 100, Binders[i].Folder, Binders[i].IsMtd, isProject));
            }
        }
        PutModels(project);
        var inputs = Read(temp);

        var entry = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = Game, ProjectPath = project, DataPath = Path.Join(temp, "game") } };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Locator = new ProjectFileLocator(entry);
        entry.Locator.Initialize(null, true).Wait();
        entry.Handler = new ProjectEditorHandler(entry);
        entry.Handler.MaterialData = new MaterialData(entry);
        var bank = entry.Handler.MaterialData.PrimaryBank = new MaterialBank("Primary", entry, entry.VFS.FS);
        bank.Setup().Wait();

        var editor = (MaterialEditorScreen)RuntimeHelpers.GetUninitializedObject(typeof(MaterialEditorScreen));
        editor.ViewHandler = (MaterialViewHandler)RuntimeHelpers.GetUninitializedObject(typeof(MaterialViewHandler));
        editor.ViewHandler.MaterialViews = [];
        void Set(string name, object value)
        {
            var member = typeof(MaterialEditorScreen).GetMember(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic)[0];
            if (member is FieldInfo field) field.SetValue(editor, value); else typeof(MaterialEditorScreen).GetField($"<{name}>k__BackingField", BindingFlags.Instance | BindingFlags.NonPublic).SetValue(editor, value);
        }
        var (vanilla, usage, textures) = (new MaterialVanilla(entry), new MaterialUsage(entry), new MaterialTextureIndex(entry));
        Set("Vanilla", vanilla);
        Set("Textures", textures);
        vanilla.WaitUntilReady().Wait();
        var before = Dump(bank, vanilla, editor);
        // Without the values: when as many materials have one as another, it is by chance which of them C# takes
        string[] Names(string[] missing) => missing.Select(m => string.Join("|", m.Split('|')[..2])).Order(StringComparer.Ordinal).ToArray();
        var missing = bank.BindersInLoadOrder().SelectMany(b => b.GetFiles()).Select(f => (f.Key, Missing: Describe.Missing(bank, MaterialVanilla.MaterialOf(f)))).Where(m => m.Missing.Length > 0).Select(m => new { m.Key, Missing = Names(m.Missing) }).ToArray();

        usage.StartScan();
        textures.StartScan();
        while (usage.IsScanning || textures.IsScanning)
        {
            usage.Update();
            textures.Update();
            Thread.Sleep(5);
        }
        var folder = Path.Join(project, ".smithbox", "Project", "Material");
        // The list of containers has every file of the game, also those that aren't there
        var found = JsonNode.Parse(File.ReadAllText(Path.Join(folder, "Textures.json")));
        var scans = new
        {
            Usage = JsonNode.Parse(File.ReadAllText(Path.Join(folder, "Usage.json")))["Uses"], Models = new[] { "c1000", "inner", "BD_M_1000" }.ToDictionary(m => m, usage.MaterialsOfModel), usage.FlverCount,
            Textures = found["Names"].AsObject().ToDictionary(n => n.Key, n => n.Value.AsArray().Select(i => (string)found["Containers"][(int)i]).ToArray())
        };
        Directory.Delete(Path.Join(project, ".smithbox"), true);

        var steps = new Steps(editor, bank, vanilla).Run();
        var edited = Dump(bank, vanilla, editor);
        var unsaved = bank.GetDirtyFiles();
        bank.SaveAllDirty(true);
        return new
        {
            Game, Files = inputs, Loaded = before, Missing = missing, Scans = scans, Steps = steps, Edited = edited, Unsaved = unsaved, UnsavedAfter = bank.GetDirtyFiles(),
            Saved = Read(temp).Where(f => !f.Key.EndsWith(".prev") && inputs.GetValueOrDefault(f.Key) != f.Value).ToDictionary()
        };
    }

    private static SortedDictionary<string, string> Read(string folder) => new(Directory.GetFiles(folder, "*", SearchOption.AllDirectories)
        .ToDictionary(f => Path.GetRelativePath(folder, f).Replace('\\', '/'), f => Convert.ToBase64String(File.ReadAllBytes(f))), StringComparer.Ordinal);

    private static string Hash(string text) => Encoding.UTF8.GetBytes(text).Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    private static object Dump(MaterialBank bank, MaterialVanilla vanilla, MaterialEditorScreen editor) => bank.BindersInLoadOrder().Select(b => new
    {
        b.Name, Path = b.FilePath, Source = b.SourceType.ToString(),
        Files = b.FileOrder.Select(key =>
        {
            var file = b.GetFile(key);
            if (file == null)
                return $"{key} -";
            var findings = Describe.Findings(MaterialEditorChecks.CheckFile(bank, b, file, editor));
            return $"{key} {Hash(MaterialEntries.Signature(MaterialVanilla.MaterialOf(file)))} {vanilla.StateOf(b, file)} {(file.IsDirty ? "unsaved" : "saved")} {(int)MaterialKinds.Of(file)} {string.Join(" ; ", findings)}";
        }).ToArray()
    }).ToArray();
}

/// <summary>Edits with the actions of the editor, in the way its windows make them.</summary>
public sealed class Steps(MaterialEditorScreen editor, MaterialBank bank, MaterialVanilla vanilla)
{
    private readonly List<object> Done = [];
    private readonly Stack<EditorAction> Undone = new();
    private readonly Stack<EditorAction> History = new();

    private void Add(EditorAction action, object step)
    {
        action.Execute();
        History.Push(action);
        Undone.Clear();
        Done.Add(step);
    }

    private void Undo()
    {
        var action = History.Pop();
        action.Undo();
        Undone.Push(action);
        Done.Add(new { Do = "undo" });
    }

    private void Redo()
    {
        var action = Undone.Pop();
        action.Execute();
        History.Push(action);
        Done.Add(new { Do = "redo" });
    }

    private static (object owner, PropertyInfo property, int index) Find(object material, string path)
    {
        var parts = path.Split('.');
        object owner = material;
        PropertyInfo property = null;
        var index = -1;
        for (var i = 0; i < parts.Length; i++)
        {
            var name = parts[i].Split('[')[0];
            property = owner.GetType().GetProperty(name);
            index = parts[i].Contains('[') ? int.Parse(parts[i].Split('[')[1].TrimEnd(']')) : -1;
            if (i < parts.Length - 1)
                owner = ((IList)property.GetValue(owner))[index];
        }
        return (owner, property, index);
    }

    private void Set(MaterialFileWrapper file, string path, object value)
    {
        var (owner, property, index) = Find(MaterialVanilla.MaterialOf(file), path);
        // The editor makes no step of an edit that changes nothing
        if (MaterialEntries.ValueText(property.GetValue(owner)) == MaterialEntries.ValueText(value))
            return;
        EditorAction action = MatParamTypeChange.Handles(owner, property.Name) ? new MatParamTypeChange(file, owner, Enum.Parse(property.PropertyType, (string)value))
            : MatKeyedTextChange.Handles(owner, property.Name) ? new MatKeyedTextChange(file, owner, property, (string)value)
            : new MatPropertyChange(null, file, property, owner, value, index);
        var text = value switch { Vector2 v => $"{v.X}, {v.Y}", Array a => string.Join(", ", a.Cast<object>()), _ => $"{value}" };
        Add(action, new { Do = "set", File = file.Key, Path = path, Text = text });
    }

    public List<object> Run()
    {
        foreach (var binder in bank.BindersInLoadOrder().Take(2).ToList())
        {
            MaterialFileWrapper File(string name) => binder.GetFiles().First(f => MaterialBank.ShortNameOf(f.Key) == name);
            var isMtd = binder.SourceType is MaterialSourceType.MTD;
            var (list, first) = (isMtd ? "Textures" : "Samplers", File("c1000_Body"));

            // Fields
            Set(first, "ShaderPath", "new\\Shader[A].spx");
            Set(first, isMtd ? "Description" : "SourcePath", isMtd ? "other" : "N:\\other\\c1000_Body.matxml");
            Set(first, "Params[0].Name", "a new name");
            Set(first, "Params[1].Type", "Float4");
            Set(first, "Params[1].Value", new[] { 1.5f, 0, -2.25f, 0.1f });
            Set(first, "Params[2].Type", "Int");
            Set(first, "Params[2].Value", 7);
            Set(first, "Params[3].Type", "Bool");
            Set(first, "Params[3].Value", true);
            Set(first, $"{list}[0].Path", "x\\new_a.tif");
            Set(first, $"{list}[1].Type", "g_Other");
            if (isMtd)
            {
                Set(first, "Textures[0].UVNumber", 3);
                Set(first, "Textures[1].Extended", false);
            }
            else
            {
                Set(first, "Samplers[0].Unk14", new Vector2(0.5f, 2));
                Set(first, "Params[1].Key", 12u);
            }

            // Lists
            var second = File("M[AMSN]_Rock");
            foreach (var name in new[] { "Params", list })
            {
                var (owner, property, _) = Find(MaterialVanilla.MaterialOf(second), name);
                var entries = (IList)property.GetValue(owner);
                object entry = name switch
                {
                    "Params" when isMtd => new MTD.Param("Untitled", MTD.ParamType.Float, 0f), "Params" => new MATBIN.Param(), "Textures" => new MTD.Texture(), _ => new MATBIN.Sampler()
                };
                MaterialKeys.Apply(entry);
                Add(new MatAddListEntry(second, property, owner, entry, entries.Count), new { Do = "insert", File = second.Key, List = name, Index = entries.Count });
                Add(new MatRemoveListEntry(second, property, owner, 0), new { Do = "remove", File = second.Key, List = name, Index = 0 });
                // Copied from another material, over an entry and at the end
                var other = (IList)property.GetValue(MaterialVanilla.MaterialOf(first));
                var json = MaterialJson.FromEntry(other[0]).ToText();
                Add(new MatReplaceListEntry(second, entries, 0, MaterialJson.ToEntry(MaterialJson.EntryJson.FromText(json))), new { Do = "paste-entry", File = second.Key, List = name, Index = 0, Over = true, Text = json });
                Add(new MatAddListEntry(second, property, owner, MaterialJson.ToEntry(MaterialJson.EntryJson.FromText(json)), entries.Count), new { Do = "paste-entry", File = second.Key, List = name, Index = entries.Count, Over = false, Text = json });
            }
            Undo();
            Undo();
            Redo();

            // Against the game's materials
            var eye = File("c1000_eye");
            var original = MaterialVanilla.MaterialOf(vanilla.FindVanilla(binder, eye.Key));
            Add(new MatRevertMaterial(eye, MaterialVanilla.MaterialOf(eye), MaterialVanilla.Copy(original)), new { Do = "revert", File = eye.Key });
            var (parms, samplers) = bank.Templates.Missing(binder.SourceType, MaterialVanilla.MaterialOf(File("Glow")));
            var missing = MaterialShaderPanel.AddEntryActions(File("Glow"), MaterialVanilla.MaterialOf(File("Glow")), parms, samplers);
            if (missing.Count > 0)
                Add(new CompoundAction(missing), new { Do = "add-missing", File = File("Glow").Key });

            // Files
            var glow = File("Glow");
            Add(new MatDuplicateFile(editor, bank, binder, glow, "Glow_copy"), new { Do = "duplicate", File = glow.Key, Name = "Glow_copy" });
            var snow = File("Snow_Ground");
            var key = snow.Key;
            Add(new MatRenameFile(editor, bank, binder, snow, "Snow_Field"), new { Do = "rename", File = key, Name = "Snow_Field" });
            var water = File("Water_m10");
            Add(new MatDeleteFile(editor, bank, binder, water), new { Do = "delete", File = water.Key });
            var over = File("Glow_copy");
            var text = MaterialJson.From("other", MaterialVanilla.MaterialOf(first)).ToText();
            Add(new MatRevertMaterial(over, MaterialVanilla.MaterialOf(over), MaterialJson.FromText(text).ToMaterial(out _)), new { Do = "paste-file", File = over.Key, Text = text });
            Undo();
            Redo();
            var metal = File("P_Metal[DSB]_e");
            Add(new MatRenameFile(editor, bank, binder, metal, "Metal"), new { Do = "rename", File = metal.Key, Name = "Metal" });
            Undo();
            Add(new MatDeleteFile(editor, bank, binder, first), new { Do = "delete", File = first.Key });
            Undo();
        }
        return Done;
    }
}

/// <summary>What C# tells about the shaders that the tables of the program know.</summary>
public static class Shaders
{
    /// <summary>How many shaders one hash is of.</summary>
    private const int Group = 50;

    public static object All()
    {
        var games = new SortedDictionary<string, object>(StringComparer.Ordinal);
        var shown = new List<object>();
        foreach (var game in Enum.GetValues<ProjectType>())
        {
            var table = Table(game);
            var known = Known(table);
            if (known.Count == 0)
                continue;
            var texts = known.Select(k => Dump(MaterialShaderInfo.Build(table, $@"N:\X\{k.shader}.spx", k.permutation))).ToList();
            games[$"{game}"] = new { Shaders = known.Count, Hashes = texts.Chunk(Group).Select(g => Hash(string.Concat(g))).ToArray() };
            // The ones with the most to tell, of every section
            shown.AddRange(known.Zip(texts).GroupBy(k => string.Join(",", Sections(k.Second))).OrderByDescending(g => g.Key.Length).Take(4).Select(g => g.MaxBy(k => k.Second.Length)).Select(k => Shown(game, table, k.First)));
        }
        float[] numbers = [0, -0.0f, 1, 0.1f, 0.0004999f, 0.0005f, -0.0005f, -0.0004f, 0.00051f, 1.0005f, 2.4995f, 2.5005f, 1234.5678f, 12345.678f, 123456.78f, 1234567.8f, 12345678, 123456789, 1e20f, 3.4028235e38f, 1e-45f, 0.9995f, 0.99949f, 999.9996f, -7.25f, 1.0f / 3,
            float.NaN, float.PositiveInfinity, float.NegativeInfinity, 0.0015f, 0.0025f, 16.0625f, 16.0615f, 4.0005f];
        return new { Games = games, Shown = shown, Numbers = numbers.Select(n => new[] { $"{BitConverter.SingleToUInt32Bits(n)}", $"{n:0.###}" }).ToArray() };
    }

    private static MaterialShaderTable Table(ProjectType game)
    {
        var data = new MaterialData(new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } });
        var load = typeof(MaterialData).GetMethod("LoadShaderTable", BindingFlags.NonPublic | BindingFlags.Instance);
        var table = ((Task<MaterialShaderTable>)load.Invoke(data, null)).Result;
        // In Rust these don't have the order of the file, which only decides the order in which a param's uses are listed
        static Dictionary<K, V> Sorted<K, V>(Dictionary<K, V> map, IComparer<K> order) => map.OrderBy(e => e.Key, order).ToDictionary(e => e.Key, e => e.Value);
        foreach (var key in table.TextureInputs.Keys.ToList())
            table.TextureInputs[key] = Sorted(table.TextureInputs[key], Comparer<int>.Default);
        foreach (var key in table.Metallic.Keys.ToList())
            table.Metallic[key] = Sorted(table.Metallic[key], Comparer<int>.Default);
        foreach (var entry in table.Shaders.Values)
            (entry.Params, entry.Textures) = (Sorted(entry.Params, StringComparer.Ordinal), Sorted(entry.Textures, StringComparer.Ordinal));
        return table;
    }

    /// <summary>Every shader of the tables with every permutation, one of which nothing says anything.</summary>
    private static List<(string shader, int permutation)> Known(MaterialShaderTable table)
    {
        object[] sections = [table.Shaders, table.TextureGroups, table.TextureInputs, table.Blends, table.Details, table.Magma, table.Water, table.Fur, table.Metallic, table.UvSets, table.EmissiveMasks];
        return sections.SelectMany(s => ((IDictionary)s).Keys.Cast<string>()).Select(k => k.Split('@')).SelectMany(k => k.Length > 1 ? new[] { (k[0], int.Parse(k[1])), (k[0], 7) } : [(k[0], 0)])
            .Distinct().OrderBy(k => k.Item1, StringComparer.Ordinal).ThenBy(k => k.Item2).ToList();
    }

    private static string Dump(MaterialShaderInfo info)
    {
        string Uses(List<MaterialShaderUse> uses) => string.Join("; ", uses.Select(u => $"{u.Section} {u.Detail} {u.Slot}"));
        var text = new StringBuilder($"{info.ShaderName} {info.Known} {info.Deformer}\n");
        foreach (var (name, uses) in info.ParamUses)
            text.Append($"{name}: {Uses(uses)}\n");
        foreach (var (slot, uses) in info.SlotUses.OrderBy(s => s.Key))
            text.Append($"{slot}: {Uses(uses)}\n");
        foreach (var (slot, group) in info.SlotGroups.OrderBy(s => s.Key))
            text.Append($"{slot} {group}\n");
        foreach (var (slot, set) in info.SlotUvSets.OrderBy(s => s.Key))
            text.Append($"{slot} set {set}\n");
        return text.ToString();
    }

    private static IEnumerable<string> Sections(string dump) =>
        new[] { "Deformer", "TextureInput", "Blend", "Detail", "Magma", "Water", "Fur", "Metallic", "EmissiveMask", " set " }.Where(s => dump.Contains($"{s} ") || s == " set " && dump.Contains(s));

    private static string Hash(string text) => $"{text.Aggregate(0xcbf29ce484222325, (hash, c) => (hash ^ c) * 0x100000001b3):x16}";

    /// <summary>What the editor shows for a material with this shader (MaterialShaderPanel, whose table isn't apart from its drawing).</summary>
    private static object Shown(ProjectType game, MaterialShaderTable table, (string shader, int permutation) of)
    {
        var info = MaterialShaderInfo.Build(table, of.shader, of.permutation);
        var random = new Random(of.shader.Length);
        var names = info.ParamUses.Keys.Take(12).Select((n, i) => i % 3 == 0 ? $"M_{i}__{n}" : i % 3 == 1 ? n : n.ToUpperInvariant())
            .Concat(info.SlotGroups.Values.Distinct().Take(5).Select(g => $"{g}_CommonUV-UVParam")).Concat(["g_BlendMode", "g_TexScroll_0", "g_Other", "group_x_CommonUV-UVParam", ""]).ToList();
        var material = new MATBIN { ShaderPath = $@"N:\X\{of.shader}.spx", SourcePath = "" };
        material.Params = names.Select((n, i) => new MATBIN.Param { Name = n, Type = MATBIN.ParamType.Float2, Value = new[] { Make.Float(random), i + 0.5f } }).ToList();
        material.Params.Add(new MATBIN.Param { Name = "GXFT_SATStaticSwitch", Type = MATBIN.ParamType.Int, Value = of.permutation });
        material.Samplers = info.SlotUses.Keys.Concat([91, 2]).Select((s, i) => new MATBIN.Sampler { Type = $"{of.shader}__snp_Texture2D_{s}_Map_{i}", Path = "" }).Where((_, i) => i % 4 != 1).ToList();

        var value = typeof(MaterialShaderPanel).GetMethod("ParamValue", BindingFlags.NonPublic | BindingFlags.Static);
        var bySlot = material.Samplers.Select(s => s.Type).GroupBy(MaterialShaderInfo.SlotOf).ToDictionary(g => g.Key, g => g.First());
        var slots = info.SlotGroups.Keys.Concat(info.SlotUses.Keys).Concat(bySlot.Keys).Distinct().OrderBy(x => x).ToList();
        string Describe(MaterialShaderUse use) => MaterialShaderPanel.Describe(info, use);
        return new
        {
            Game = $"{game}", Data = Convert.ToBase64String(material.Write()),
            Slots = slots.Select(slot =>
            {
                var group = info.SlotGroups.GetValueOrDefault(slot);
                var uses = info.UsesOfSlot(slot).Select(Describe).Concat(info.ParamUses.SelectMany(kv => kv.Value.Where(u => u.Slot == slot).Select(u => $"{Describe(u)}: {kv.Key}"))).Distinct();
                return new object[] { slot, bySlot.GetValueOrDefault(slot), group, group == null ? null : value.Invoke(null, [material, $"{group}_CommonUV-UVParam"]), info.SlotUvSets.GetValueOrDefault(slot), string.Join("; ", uses) };
            }).ToArray(),
            Uses = material.Params.Select(p => info.UsesOfParam(p.Name)).Concat(material.Samplers.Select(s => info.UsesOfSlot(MaterialShaderInfo.SlotOf(s.Type)))).Select(uses => uses.Select(Describe).ToArray()).ToArray()
        };
    }
}
