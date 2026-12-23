using System.Collections;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.MaterialEditor;
using StudioCore.Renderer;

namespace Smithbox.Parity.RendererMaterialDefinitionsFixtures;

/// <summary>
/// What the C# makes of made-up materials for every shader the shipped tables name, and where it puts their textures.
/// The test makes the same materials from the same tables (tests/inputs/mod.rs), so only hashes of the
/// results are kept, and the whole result for a few. Tables that aren't shipped are made up too, for what no shipped one has.
/// With SMITHBOX_FULL_FORMS set to a folder, the whole results of all of them are written there, and the test, run with
/// the same variable, says which field differs.
/// </summary>
public sealed class RendererMaterialDefinitions : IFixtureGenerator
{
    public string Crate => "sb-resources";

    private const string MadeUp = "made_up";

    private static readonly JsonSerializerOptions Compact = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    private Fixtures _fixtures;
    private string _tables;

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        _fixtures = fixtures;

        // The application reads its assets beside the program
        var project = typeof(RendererMaterialDefinitions).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
            .First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(assets))
            Directory.CreateSymbolicLink(assets, Path.GetFullPath(Path.Join(project, "..", "..", "src", "Smithbox.Data", "Assets")));
        _tables = Path.Join(assets, "Material Definitions");
        Startup.Current ??= new Startup();
        CFG.Current = new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });

        Write("inputs", Pools.All);
        Merging();
        Materials();
        Values();
        Metaparam();
        Clock();
        Numbers();
    }

    private void Write(string name, object value) => _fixtures.Json($"material_definitions/{name}.json", value);

    private void Lines(string name, IEnumerable<string> lines) =>
        _fixtures.Bytes($"material_definitions/{name}", Encoding.UTF8.GetBytes(string.Join("", lines.Select(line => line + "\n"))));

    /// <summary>How the files of a game are put together, with entries that several of them have</summary>
    private void Merging()
    {
        const string baseDirectory = "APP_CONTEXT_BASE_DIRECTORY";
        var folder = Directory.CreateTempSubdirectory("material-definitions").FullName;
        var files = new MadeUpTables("merging").Files();
        Directory.CreateDirectory(Path.Join(folder, "Assets", "Material Definitions"));
        foreach (var (kind, entries) in files)
            File.WriteAllText(Path.Join(folder, "Assets", "Material Definitions", $"{ProjectType.ER}{kind}.json"), entries.ToJsonString());

        // Where the application looks for its assets
        AppContext.SetData(baseDirectory, folder);
        try
        {
            var table = LoadTable(ProjectType.ER);
            var options = new JsonSerializerOptions(Compact) { DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull };
            Lines("merging.json", [JsonSerializer.Serialize(new { Files = files, Merged = new { table.Blends, table.Details, table.Fur } }, options)]);
        }
        finally
        {
            AppContext.SetData(baseDirectory, null);
            Directory.Delete(folder, true);
        }
    }

    ///------------------------------------------------------------
    /// Materials
    ///------------------------------------------------------------
    private void Materials()
    {
        var fullFolder = Environment.GetEnvironmentVariable("SMITHBOX_FULL_FORMS");
        if (fullFolder != null)
            Directory.CreateDirectory(fullFolder);
        var tables = new SortedDictionary<string, object>(StringComparer.Ordinal);
        var full = new List<string>();
        var seen = new HashSet<string>();

        void Resolve(string game, MaterialShaderTable table, Inputs inputs)
        {
            var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = Enum.TryParse<ProjectType>(game, out var type) ? type : ProjectType.Undefined } };
            var bank = new MaterialBank("", project, null) { ShaderTable = table };
            var lines = new List<string>();
            var all = new List<string>();
            foreach (var (shader, permutation) in inputs.Keys())
            {
                var hashes = new List<string>();
                var routes = new List<string>();
                for (var variant = 0; variant < inputs.Variants(shader); variant++)
                {
                    var input = inputs.Material(shader, permutation, variant);
                    var definition = input.Mtd != null ? FromMtd(bank, input) : MaterialDefinition.FromMatbin(input.Name, input.Matbin, table);
                    var tree = Tree.Of(definition);
                    var routed = Routes(definition, input);
                    hashes.Add(Tree.Hash(tree));
                    routes.AddRange(routed);

                    var form = new Lazy<string>(() => JsonSerializer.Serialize(new { Key = $"{game} {shader}@{permutation} {variant}", Definition = tree, Routes = routed }, Compact));
                    if (fullFolder != null)
                        all.Add(form.Value);
                    // As few as show each part of a definition and each use of a texture once
                    if (Parts(definition, routed).Count(seen.Add) > 0)
                        full.Add(form.Value);
                }
                lines.Add($"{shader}@{permutation} {string.Join(' ', hashes)} {Tree.Hash(string.Join('\n', routes))}");
            }
            Lines($"{game}.txt", lines);
            if (fullFolder != null)
                File.WriteAllLines(Path.Join(fullFolder, $"{game}.jsonl"), all);
        }

        foreach (var game in Enum.GetValues<ProjectType>().Where(game => game != ProjectType.Undefined))
        {
            var table = LoadTable(game);
            tables[$"{game}"] = typeof(MaterialShaderTable).GetProperties()
                .Where(p => ((ICollection)p.GetValue(table)).Count > 0)
                .ToDictionary(p => p.Name, p => $"{((ICollection)p.GetValue(table)).Count} {Tree.Hash(Tree.Of(p.GetValue(table)))}");

            Resolve($"{game}", table, new Inputs($"{game}", Inputs.Shipped(_tables, $"{game}")));
        }
        Write("tables", tables);

        var entries = new MadeUpTables("made up").Entries().ToList();
        Lines($"{MadeUp}.jsonl", entries.Select(entry => JsonSerializer.Serialize(new { entry.Section, entry.Key, entry.Entry }, Compact)));
        Resolve(MadeUp, LoadTable(entries), new Inputs(MadeUp, entries.Select(entry => (Inputs.KindOf(entry.Section), entry.Key, JsonSerializer.SerializeToElement(entry.Entry)))));
        Lines("full.jsonl", full);
    }

    /// <summary>As the bank does it, which knows two games' unlit materials</summary>
    private static MaterialDefinition FromMtd(MaterialBank bank, Material input)
    {
        const BindingFlags flags = BindingFlags.NonPublic | BindingFlags.Instance;
        var lookup = (IDictionary)typeof(MaterialBank).GetField("MTDLookup", flags).GetValue(bank);
        lookup[input.Name] = input.Mtd;
        return (MaterialDefinition)typeof(MaterialBank).GetMethod("ResolveDefinition", flags).Invoke(bank, [input.Name]);
    }

    private static MaterialShaderTable LoadTable(ProjectType game)
    {
        var data = new MaterialData(new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } });
        var load = typeof(MaterialData).GetMethod("LoadShaderTable", BindingFlags.NonPublic | BindingFlags.Instance);
        return ((Task<MaterialShaderTable>)load.Invoke(data, null)).Result;
    }

    private static MaterialShaderTable LoadTable(List<(string Section, string Key, JsonNode Entry)> entries)
    {
        var table = new MaterialShaderTable();
        foreach (var (section, key, entry) in entries)
        {
            var values = (IDictionary)typeof(MaterialShaderTable).GetProperty(section).GetValue(table);
            values[key] = entry.Deserialize(values.GetType().GetGenericArguments()[1]);
        }
        return table;
    }

    private static IEnumerable<string> Parts(MaterialDefinition d, List<string> routes)
    {
        foreach (var part in typeof(MaterialDefinition).GetProperties().Where(p => p.Name != "EmissiveMaskType" && p.GetValue(d) != null))
            yield return part.Name;
        yield return $"{d.Surface}";
        yield return $"{d.Deformer}";
        yield return $"{d.BlendWeight}";
        if (d.Blend is { } blend)
            yield return $"blend {blend.Extended} {blend.Adjusted}";
        if (d.Detail is { } detail)
            yield return $"detail {detail.Stack.Count > 0} {detail.BackAlbedoType != null}";
        if (d.Slots is { } slots)
            yield return $"slots {slots.Makeup != null} {slots.Decal != null} {slots.Burn != null}";
        foreach (var route in routes.Skip(1))
            yield return route.Split(' ')[1];
    }

    private static List<string> Routes(MaterialDefinition definition, Material input)
    {
        var metallic = MaterialBinding.ChooseMetallic(definition, input.FlverPaths);
        var routes = new List<string> { $"{MaterialBinding.HasKnownBlend(definition)} {metallic}" };
        foreach (var type in input.RoutedTypes)
            routes.Add(Route(definition, type, metallic, input.GlossInSpecular));
        return routes;
    }

    private static string Route(MaterialDefinition definition, string type, string metallic, bool glossInSpecular)
    {
        var route = MaterialBinding.Route(definition, type, metallic, glossInSpecular);
        var flags = $"{(route.LoadedElsewhere ? "elsewhere" : "here")} {(route.FromKnownLayers ? "known" : "unknown")}";
        return $"{type ?? "null"} {route.Use} {route.Layer} {flags} {route.Reason}";
    }

    ///------------------------------------------------------------
    /// The rest
    ///------------------------------------------------------------
    private void Values()
    {
        string[] numbers =
        [
            "", " ", "0", "-0", "1", "+1", "1.5", " 1.5 ", "1.", ".5", ".", "-", "+-1", "1e3", "1E-3", "1e", "1e+", "e5", "1,000", "1,0,0.5", ",1", "1,", "1.0,0", "(1)", "-(1)", "1-",
            "NaN", "nan", "-NaN", "+nan", "Infinity", "-infinity", "+Infinity", "inf", "∞", "-∞", "1e39", "-1e39", "1e-50", "3.4028236e38", "16777217", "0.1", "0.30000001192092896",
            "123456789012345678901234567890", "0x10", "1_000", "1 0", "\t1\n", "\u00a01", "1\u0000", "1\u0000 ", "１", "1f", "1d", "$1", "snp_0", "00012", "1e0005", "1e99999999999", "0e99999999999", "1 e5"
        ];
        var definition = new MaterialDefinition();
        (string Name, float[] Value)[] given =
        [
            ("snp_0_float_3", [2.5f]), ("snp_0_float2_1", [3, 4]), ("snp_0_color_2", [0.25f, 0.5f, 0.75f, 1, 8]), ("empty", []), ("nan", [float.NaN]), ("a_1", [7]), ("a", [5, 6]), ("Infinite", [1e30f])
        ];
        foreach (var (name, value) in given)
            definition.Params[name] = value;
        string[] expressions =
        [
            "", " ", "1", "snp_0_float_3", "snp_0_float_3_0", "snp_0_float_3_1", "snp_0_float2_1", "snp_0_float2_1_1", "snp_0_float2_1_2", "snp_0_color_2_4", "snp_0_color_2_-1", "2*snp_0_float_3_0",
            "2*snp_0_float_3_0 + -1", "snp_0_float2_1_0*snp_0_float2_1_1*0.1", "a_1", "a_0", "a_01", "a_2", "empty", "empty_0", "missing", "missing + 1", "nan", "nan*0", "nan*missing", "Infinite*Infinite",
            "Infinite*Infinite*0", "Infinite*Infinite + -1*Infinite*Infinite", "0.1 + 0.2 + 0.3", "16777216 + 1 + 1", "1 + 2 +3", "1+2", "2* 3", "2 *3", "2 *a_1", "1 +  2", "1 + ", "*", "2*", "-a_1", "0*-1", "0*-1 + 0*-1", "1,000*2", "_1", "a_", "a__1"
        ];
        var evaluate = (string name, string text) =>
            (float)typeof(MaterialDefinition).GetMethod(name, BindingFlags.NonPublic | BindingFlags.Instance).Invoke(definition, [text]);

        Write("values", new
        {
            Params = given.Where(g => g.Name != "nan").ToDictionary(g => g.Name, g => g.Value),
            // The bits, or null for no number
            Floats = numbers.ToDictionary(text => text, text => new[]
            {
                float.TryParse(text, CultureInfo.InvariantCulture, out var any) ? Tree.Bits(any) : null,
                float.TryParse(text, NumberStyles.Float, CultureInfo.InvariantCulture, out var plain) ? Tree.Bits(plain) : null
            }),
            Products = expressions.ToDictionary(text => text, text => Tree.Bits(evaluate("EvaluateProduct", text))),
            Sums = expressions.ToDictionary(text => text, text => Tree.Bits(evaluate("EvaluateSum", text))),
            // Where the textures of a material nothing is known about go
            Routes = Pools.All.Textures.Append(null).SelectMany(type => new[] { Route(null, type, null, false), Route(null, type, type, true) }).Distinct()
        });
    }

    private void Metaparam()
    {
        // Entries of 0x30 bytes from 0x98 on, then the texts: a texture, one without a group, another kind of name, one whose
        // group is outside of the file, an empty group, the slot of the first again, and one whose name is outside
        (string Name, string Group)[] entries =
        [
            ("M_Test__snp_Texture2D_7_AlbedoMap_0", "group_3"), ("M_Test__snp_Texture2D_2_NormalMap", null), ("M_Test__snp_float_1", "group_4"),
            ("snp_Texture2D_12_", "outside"), ("snp_Texture2D_x_Texture2D_5_Mask", ""), ("snp_Texture2D_8_A", "group_日本"), ("snp_Texture2D_7_Again", "group_9"), ("outside", null), ("snp_Texture2D_1_Late", "group_1")
        ];
        var texts = new MemoryStream();
        var start = 0x98 + entries.Length * 0x30;
        long Text(string text)
        {
            if (text is null or "outside")
                return text == null ? 0 : 1 << 20;
            var at = start + texts.Position;
            texts.Write(Encoding.Unicode.GetBytes(text + "\0"));
            return at;
        }
        var data = new byte[start];
        for (var i = 0; i < entries.Length; i++)
        {
            BitConverter.TryWriteBytes(data.AsSpan(0x98 + i * 0x30), Text(entries[i].Name));
            BitConverter.TryWriteBytes(data.AsSpan(0x98 + i * 0x30 + 0x18), Text(entries[i].Group));
        }
        data = [.. data, .. texts.ToArray()];
        _fixtures.Bytes("material_definitions/test.metaparam", data);

        // Cut off anywhere it is read as far as it goes
        var results = new SortedDictionary<int, Dictionary<int, string>>();
        foreach (var length in new[] { 0, 8, 0x98, 0x9f, 0xc7, 0xc8, 0xd0, 0x150, start - 1, start, start + 1, start + 70, start + 71, start + 90, data.Length - 3, data.Length - 1, data.Length })
            results[length] = MaterialMetaparam.ReadTextureGroups(data[..length]);
        Write("metaparam", results);
    }

    private void Clock()
    {
        var settings = RenderSettings.Viewport;
        var switches = typeof(ViewportSettings).GetFields()
            .Where(p => p.FieldType == typeof(bool) && p.Name.StartsWith("Viewport_Material_", StringComparison.Ordinal))
            .OrderBy(p => p.Name, StringComparer.Ordinal).ToList();
        var features = new SortedDictionary<string, uint[]>(StringComparer.Ordinal);
        foreach (var on in switches.Prepend(null))
        {
            foreach (var other in switches)
                other.SetValue(settings, other == on);
            features[on?.Name ?? ""] = new[] { ViewportRenderMode.Editor, ViewportRenderMode.Game }.Select(mode =>
            {
                settings.Viewport_Render_Mode = (int)mode;
                return (uint)MaterialClock.Features;
            }).ToArray();
        }

        var winds = new List<float[]>();
        foreach (var (direction, strength) in new[] { (0f, 1f), (45f, 1f), (90f, 0.5f), (180f, 0f), (-30f, 2f), (359.5f, 0.1f), (1234.5f, -1f), (float.NaN, 1f), (30f, float.PositiveInfinity) })
        {
            settings.Viewport_Wind_Direction = direction;
            settings.Viewport_Wind_Strength = strength;
            var wind = MaterialClock.Wind;
            winds.Add([direction, strength, wind.X, wind.Y, wind.Z, wind.W]);
        }
        Write("clock", new { MaterialClock.WindPeriod, Features = features, Winds = winds.Select(wind => string.Join(' ', wind)) });
    }

    /// <summary>What the shaders and the renderer take a value by</summary>
    private void Numbers()
    {
        Dictionary<string, long> Constants(Type type, string prefix) => type.GetFields(BindingFlags.Public | BindingFlags.Static)
            .Where(f => f.IsLiteral && f.FieldType != typeof(string) && f.Name.StartsWith(prefix, StringComparison.Ordinal))
            .ToDictionary(f => f.Name[prefix.Length..], f => Convert.ToInt64(f.GetRawConstantValue()));

        Write("numbers", new
        {
            Surface = Constants(typeof(MaterialSurface), ""), Deformer = Constants(typeof(MaterialDeformer), ""), Blending = Constants(typeof(MaterialBlending), ""),
            Customize = Constants(typeof(MaterialCustomize), "Mode"), BlendMode = Constants(typeof(MaterialDefinition), "BlendMode"), Source = Constants(typeof(MaterialResolvedBlend), "Source")
        });
    }
}

/// <summary>The names the made-up materials are made from. The test reads them from the fixture</summary>
public sealed class Pools
{
    public static readonly Pools All = new();

    public string[] Kinds { get; } =
    [
        "", "_TextureGroups", "_TextureInputs", "_Blends", "_Details", "_Magma", "_Water", "_Fur", "_ChrCustomize", "_Paint", "_Laser", "_FurMasks", "_Metallic", "_GeneratedBlends", "_Overlays",
        "_ColorAdjust", "_EmissiveMasks", "_DetailStacks", "_UvSets"
    ];

    /// <summary>Shaders that are in no table, for the rules about names. Those they must not match are here too</summary>
    public string[] Shaders { get; } =
    [
        "", "M[Sky]", "M[SkyWater]", "M[Clouds]_01", "M[DistantClouds]", "M[Atmosphere]_x", "M[BurningSky]", "M[Sea_of_Clouds]", "C[Sky]", "m[Sky]", "M[Flame]", "M[m11_05_WorldTree][Flame]", "M[m11_05_WorldTree][Sky]",
        "M[Lake]", "M[Cutscene][Lake]", "M[CutScene][Water]", "M[Water][Mb2]", "M[WaterFall_Foam]", "M[WaterFall]", "M[Sea]", "M[Sea2]", "M[Swamp]_a", "M[Swamp2]", "M[PlacidLake]", "M[Oil_Liquid]", "M[CrystalLiquid]",
        "GXFlver_Water_Normal", "M[Interaction]_Water", "M[Interaction]_Tessellation_PoisonWater", "M[Flow]_PoisonWater", "M[Flow]_Water_Foam", "M[Flow]_WaterFall", "M[LandScape]_CloudFog", "M[LandScape]_GroundFog",
        "M[LandScape]_Fog", "DS_Phn_ColDifSpcBmp", "DS_Phn_Col", "DS_Phn_Colored", "DS_Phn_Colé", "DS_1Phn_ColDif", "FRPG_Foliage_ColDif", "FRPG__ColDif", "FRPG_Ghost_Dif", "XFRPG_Foliage_ColDif",
        "GXFlver_Col", "GXFlver_ColDifSpcMulMask", "GXFlver_ColDif_DirtMask", "XGXFlver_MulMask", "GXFlver_ColDifSpcBumpIbl_Bloody_Df", "GXFlver_ColDif_Df_Cloth", "GXFlver_ColDif_Dfx", "GXFlver_ColDif_Dfx_Df", "GXFlver_FgFaceIbl",
        "M[AMSN][Mb2]", "M[AMSN][Mb3][Ov_N]", "M[Mb9]", "M[Mb1]", "M[mb2]", "M[Mb2x][Mb4]", "M[][A]", "M[[Mb2]]", "M[Mb5", "C[AMSN][VA_Frame]", "C[va_frame]", "C[xVA_Frame]", "SAT_Equip", "SAT_MultiBlend2_A_Equip",
        "Fujir_Test_OpacityBlend", "name.with.dots", "name with spaces"
    ];

    /// <summary>What a slot of a shader without a table holds, in turn</summary>
    public string[] Roles { get; } =
    [
        "AlbedoMap", "NormalMap", "MetallicMap", "AlbedoMap", "NormalMap", "EmissiveMap", "BlendMask", "ReflectanceMap", "GSBlendMap_AlbedoMap", "GSBlendMapNormalMap", "OpacityTexture1", "OpacityTexture2",
        "DamageNormal", "SpecularMap", "Shininess", "Mask1Map", "g_Bumpmap"
    ];

    /// <summary>The params that aren't of the form snp_0_float_3, and those the code looks for by name</summary>
    public Dictionary<string, string> Params { get; } = new()
    {
        ["g_BlendMode"] = "Int", ["g_AlphaRef"] = "Int2", ["g_GX_PrimCullNone"] = "Bool", ["g_GX_bDisableDepthWrite"] = "Bool", ["g_GX_bMeshDecal"] = "Bool", ["g_MaterialWorkflow"] = "Int",
        ["g_SpecularMapColor"] = "Float3", ["g_SpecularMapColorPower"] = "Float", ["g_DiffuseMapColor"] = "Float3", ["g_TexScroll_0"] = "Float2", ["g_TexScroll_1"] = "Float2", ["g_TexScroll_2"] = "Float2",
        ["g_SnowColor"] = "Float3", ["g_SnowDiffuseBlendTopHeight"] = "Float", ["g_SnowDiffuseBlendBottomHeight"] = "Float", ["g_SnowRoughness"] = "Float", ["g_SnowMetalMask"] = "Float",
        ["g_SnowDiffuseF0"] = "Float", ["g_SnowDetailBumpPower"] = "Float", ["g_SnowDetailBumpTileScale"] = "Float", ["g_SnowDiffuseTileScale"] = "Float", ["g_SnowTileScale_0"] = "Float2",
        ["g_SnowTileScale_1"] = "Float", ["g_SnowTileScale_2"] = "Float", ["g_SnowTileBlend_0"] = "Float", ["g_SnowTileBlend_1"] = "Float", ["g_SnowTileBlend_2"] = "Float", ["g_WaterColor"] = "Float4",
        ["g_FresnelColor"] = "Float3", ["g_WaterWaveHeight"] = "Float", ["g_FresnelPow"] = "Float", ["g_FresnelBias"] = "Float", ["g_FresnelScale"] = "Float", ["g_SpecularPower"] = "Float",
        ["g_WaterFadeBegin"] = "Float", ["g_TileScale_0"] = "Float2", ["g_TileScale_1"] = "Float2", ["g_TileScale_2"] = "Float", ["g_TileBlend_0"] = "Float", ["g_TileBlend_1"] = "Float",
        ["g_TileBlend_2"] = "Float", ["g_LightingType"] = "Float", ["g_DiffuseColor"] = "Float3", ["g_DiffuseColorPower"] = "Float", ["snp_0_color_0"] = "Float5", ["group_1_CommonUV-UVParam"] = "Float2"
    };

    /// <summary>The names of the older games' textures, and what a FLVER could have that its material hasn't</summary>
    public string[] Textures { get; } =
    [
        "g_Diffuse", "g_Diffuse_2", "g_Diffuse_3", "g_DiffuseTexture", "g_DiffuseTexture2", "g_DiffuseTexture3", "g_DiffuseTexture5", "g_diffusetexture2", "g_Bumpmap", "g_Bumpmap_2", "g_Bumpmap_3", "g_BumpmapTexture",
        "g_BumpmapTexture2", "g_DetailBumpmapTexture", "g_Specular", "g_Specular_2", "g_SpecularTexture", "g_SpecularTexture2", "g_Shininess", "g_ShininessTexture", "g_ShininessTexture2", "g_BlendMaskTexture", "g_BlendMask",
        "g_Lightmap", "g_DOLTexture", "g_DOLTexture2", "g_EmissiveTexture", "g_DisplacementTexture", "g_Envmap", "Albedo_2", "Normal_4", "Specular_3", "Shininess2", "ALBEDO_2_3", "AlbedoMap", "",
        "g_doltexture", "g_bumpmap", "G_Bumpmap_2", "snp_Texture2D_8_myBLENDMASK", "SAT_Equip_snp_Texture2D_3_ReflectanceMap_0", "SAT_Equip_snp_Texture2D_4_ReflectanceMap_1", "SAT_Equip_snp_Texture2D_5_ReflectanceMap_4", "SAT_Equip_snp_Texture2D_6_SYSTEX_DummyDamagedNormal",
        "SAT_snp_Texture2D_7_DamageNormal", "M_Ov_N_AlbedoMask_Emissive__snp_Texture2D_9_BlendMask_1", "Fujir_snp_Texture2D_0_OpacityTexture1", "Fujir_snp_Texture2D_1_OpacityTexture2", "C_Fur_Albedo_FallOff__snp_Texture2D_2_Noise",
        "snp_Texture2D_1_EmissiveMap_0", "snp_Texture2DArray_0_AlbedoMap_1"
    ];

    /// <summary>The values that numbers are least likely to survive. NaN and the infinities are written as text</summary>
    public float[] Specials { get; } = [float.NaN, float.PositiveInfinity, float.NegativeInfinity, 1e30f, -0f, 2147483648f, -3e9f, 1e-40f];
}

/// <summary>
/// The made-up materials. The tables say which params and slots a shader has. The first variant sets all of them, the second
/// leaves some out (one in six has no files at all), the third gives them other types and hard values, and the fourth is an MTD.
/// </summary>
public sealed class Inputs
{
    private sealed class Hints
    {
        public readonly List<string> Params = [];
        public readonly List<(string Slot, string Role)> Slots = [];
        public bool ByName;

        public void AddParam(string name)
        {
            if (!Params.Contains(name))
                Params.Add(name);
        }

        public void AddSlot(string slot, string role)
        {
            if (Slots.All(s => s.Slot != slot))
                Slots.Add((slot, role));
        }
    }

    private readonly string _game;
    private readonly Dictionary<string, Hints> _hints = [];

    public Inputs(string game, IEnumerable<(string Kind, string Key, JsonElement Entry)> entries)
    {
        _game = game;
        foreach (var (kind, key, entry) in entries)
        {
            if (!_hints.TryGetValue(key, out var hints))
                _hints[key] = hints = new Hints();
            hints.ByName |= kind == "_ChrCustomize";
            Walk(hints, kind, "", entry);
        }
    }

    public static IEnumerable<(string Kind, string Key, JsonElement Entry)> Shipped(string folder, string game)
    {
        foreach (var kind in Pools.All.Kinds)
        {
            var path = Path.Join(folder, $"{game}{kind}.json");
            if (!File.Exists(path))
                continue;
            using var json = JsonDocument.Parse(File.ReadAllText(path));
            foreach (var entry in (kind == "" ? json.RootElement.GetProperty("Shaders") : json.RootElement).EnumerateObject())
                yield return (kind, entry.Name, entry.Value);
        }
    }

    /// <summary>The kind of file that the entries of a table's property come from</summary>
    public static string KindOf(string section) => section switch { "Shaders" => "", "Slots" => "_ChrCustomize", _ => $"_{section}" };

    /// <summary>Every shader of the tables with every permutation they have of it, and the shaders that are in none</summary>
    public List<(string Shader, int Permutation)> Keys()
    {
        var keys = new SortedDictionary<string, (string, int)>(StringComparer.Ordinal);
        foreach (var key in _hints.Keys.Concat(Pools.All.Shaders))
        {
            var at = key.LastIndexOf('@');
            var (shader, permutation) = at < 0 ? (key, 0) : (key[..at], int.Parse(key[(at + 1)..]));
            keys[$"{shader}@{permutation}"] = (shader, permutation);
        }
        return keys.Values.ToList();
    }

    /// <summary>
    /// Four ways to fill each in. The few recipes of characters have parts that seldom come together, so those get more. So
    /// do two of Bloodborne's shaders, whose rules need several textures or params of an MTD
    /// </summary>
    public int Variants(string shader) =>
        _game == "BB" && shader is "GXFlver_Col" or "GXFlver_ColDifSpcMulMask" ? 400 : _hints.TryGetValue(shader, out var hints) && hints.ByName ? 40 : 4;

    private static void Walk(Hints hints, string kind, string property, JsonElement value)
    {
        switch (value.ValueKind)
        {
            case JsonValueKind.Object:
                foreach (var child in value.EnumerateObject())
                {
                    if (child.Name.All(char.IsAsciiDigit))
                        hints.AddSlot(child.Name, RoleOfKey(kind, int.Parse(child.Name)));
                    Walk(hints, kind, property == "Textures" ? property : child.Name, child.Value);
                }
                break;
            case JsonValueKind.Array:
                foreach (var child in value.EnumerateArray())
                    Walk(hints, kind, property, child);
                break;
            case JsonValueKind.Number when value.TryGetInt32(out var slot):
                if (RoleOf(kind, property, slot) is { } role)
                    hints.AddSlot($"{slot}", role);
                break;
            case JsonValueKind.String:
                var text = value.GetString();
                if (kind is "_Paint" or "_Laser" && text.TrimStart('A') is { Length: > 0 } digits && digits.All(char.IsAsciiDigit) && RoleOf(kind, property, 0) is { } named)
                    hints.AddSlot(text, named);
                foreach (var name in text.Split([' ', '+', '*', ':']).Where(name => name.Contains('_') && char.IsAsciiLetter(name[0])))
                {
                    var parts = name.Split('_');
                    if (name.StartsWith("group_", StringComparison.Ordinal))
                        hints.AddParam($"{name}_CommonUV-UVParam");
                    else
                        hints.AddParam(parts is ["snp", _, _, _, _] ? string.Join('_', parts[..4]) : name);
                }
                break;
        }
    }

    private static string RoleOfKey(string kind, int slot) =>
        kind == "_Metallic" ? "MetallicMap" : new[] { "AlbedoMap", "NormalMap", "Mask1Map", "MetallicMap" }[slot % 4];

    private static string RoleOf(string kind, string property, int slot) => property switch
    {
        "Albedo" or "BackAlbedo" or "Cut" or "Masked" or "Strands" or "Base" or "Stubble" => "AlbedoMap",
        "Normal" or "BackNormal" or "BaseNormal" or "StackWeightMap" => "NormalMap",
        "Mask" or "Masks" or "DetailMask" => "BlendMask",
        "Slot" => kind == "_Water" ? "NormalMap" : "Mask1Map",
        "Texture" or "Textures" or "Detail" or "Height" => "Mask1Map",
        "FirstUvSlots" or "SecondUvSlots" or "ThirdUvSlots" => slot % 2 == 0 ? "AlbedoMap" : "NormalMap",
        _ => null
    };

    public Material Material(string shader, int permutation, int number)
    {
        var random = new SplitMix($"{_game}|{shader}@{permutation}|{number}");
        var variant = number % 4;
        var pools = Pools.All;
        var known = new[] { $"{shader}@{permutation}", $"{shader}@0", shader }.Distinct().Where(_hints.ContainsKey).Select(key => _hints[key]).ToList();
        var hints = new Hints { ByName = known.Any(h => h.ByName) };
        foreach (var other in known)
        {
            other.Params.ForEach(hints.AddParam);
            other.Slots.ForEach(slot => hints.AddSlot(slot.Slot, slot.Role));
        }
        // A shader without a table has a texture of each role, as has one whose tables name no albedo
        if (hints.Slots.All(slot => slot.Role != "AlbedoMap"))
        {
            for (var i = 0; i < pools.Roles.Length; i++)
                hints.AddSlot($"{i}", pools.Roles[i]);
        }

        // A recipe can be for a material by its name, whatever its shader
        var name = variant == 1 ? $"{shader}.matxml" : "test";
        var path = variant switch
        {
            0 => $@"N:\SPRJ\data\Shader\{shader}.spx",
            1 => hints.ByName ? @"N:\SPRJ\data\Shader\C[Other].spx" : $"{shader}.spx",
            2 => $"shader/{shader}.spx",
            _ => $"{shader}.spx"
        };
        var parameters = Parameters(random, hints, known.Count == 0, permutation, variant);
        var samplers = Samplers(random, hints, known.Count == 0, variant);

        var material = new Material { Name = name, GlossInSpecular = random.Below(2) == 0 };
        if (variant == 3)
        {
            material.Mtd = new MTD { ShaderPath = path };
            foreach (var (param, value) in parameters)
            {
                // It has no colors with an intensity
                var given = value is float[] { Length: 5 } color ? color[..4] : value;
                material.Mtd.Params.Add(new MTD.Param(param, MtdType(given), given));
            }
            foreach (var (type, file, _, uv) in samplers)
                material.Mtd.Textures.Add(new MTD.Texture { Type = type, Path = file, UVNumber = uv });
        }
        else
        {
            material.Matbin = new MATBIN { ShaderPath = path };
            foreach (var (param, value) in parameters)
                material.Matbin.Params.Add(new MATBIN.Param { Name = param, Value = value });
            foreach (var (type, file, scale, _) in samplers)
                material.Matbin.Samplers.Add(new MATBIN.Sampler { Type = type, Path = file, Unk14 = scale });
        }

        foreach (var (type, _, _, _) in samplers)
        {
            material.RoutedTypes.Add(type);
            if (random.Below(3) is > 0 and var given)
                material.FlverPaths.TryAdd(type, given == 1 ? "" : "file");
        }
        material.RoutedTypes.Add(null);
        var first = random.Below(4);
        material.RoutedTypes.AddRange(pools.Textures.Where((_, i) => i % 4 == first));
        return material;
    }

    private static List<(string, object)> Parameters(SplitMix random, Hints hints, bool unknown, int permutation, int variant)
    {
        var result = new List<(string, object)>();
        void Add(string name, string type)
        {
            if (variant > 0 && random.Below(5) == 0)
                return;
            if (variant switch { 2 => random.Below(3) > 0, 3 => random.Below(12) == 0, _ => false })
                type = new[] { "Bool", "Int", "Int2", "Float", "Float2", "Float3", "Float4", "Float5" }[random.Below(8)];
            result.Add((name.StartsWith("snp_", StringComparison.Ordinal) && variant != 2 ? $"M_Test__{name}" : name, Value(random, type, variant == 2)));
        }

        foreach (var name in hints.Params)
            Add(name, TypeOf(name));
        foreach (var (name, type) in Pools.All.Params)
        {
            if (random.Below(4) < (unknown ? 3 : 1))
                Add(name, type);
        }
        if (permutation != 0 && variant != 2)
            result.Add(("GXFT_SATStaticSwitch", variant == 1 ? permutation + 0.75f : permutation));
        else if (variant == 2)
            Add("GXFT_SATStaticSwitch", "Int");
        return result;
    }

    private static string TypeOf(string name)
    {
        if (name.Contains("-UVParam"))
            return "Float2";
        return name.Split('_') is ["snp", _, var type, ..]
            ? type switch { "float2" => "Float2", "float3" => "Float3", "float4" => "Float4", "color" => "Float5", "bool" => "Bool", "int" => "Int", _ => "Float" }
            : Pools.All.Params.GetValueOrDefault(name, "Float3");
    }

    private static object Value(SplitMix random, string type, bool hard) => type switch
    {
        "Bool" => random.Below(3) > 0,
        "Int" => random.Below(7) - 1,
        "Int2" => new[] { random.Below(300), random.Below(300) },
        "Float" => Number(random, hard),
        _ => Enumerable.Range(0, type[^1] - '0').Select(_ => Number(random, hard)).ToArray()
    };

    private static float Number(SplitMix random, bool hard)
    {
        if (hard && random.Below(16) == 0)
            return Pools.All.Specials[random.Below(Pools.All.Specials.Length)];
        return random.Below(8) switch
        {
            0 => 0,
            1 => 1,
            2 => 0.5f,
            3 => random.Below(10),
            _ => (random.Below(20001) - 10000) / 3000f
        };
    }

    private static List<(string, string, Vector2, int)> Samplers(SplitMix random, Hints hints, bool unknown, int variant)
    {
        var result = new List<(string, string, Vector2, int)>();
        var noFiles = variant == 1 && random.Below(6) == 0;
        void Add(string type, string slot)
        {
            var file = random.Below(10) >= variant switch { 0 => 0, 1 => 3, 2 => 2, _ => 9 } && !noFiles ? $@"N:\Test\{slot}.tif" : "";
            var scale = variant is 1 or 2 && random.Below(4) == 0 ? new Vector2(Number(random, variant == 2), Number(random, variant == 2)) : Vector2.Zero;
            result.Add((type, file, scale, random.Below(5)));
        }

        var counts = new Dictionary<string, int>();
        foreach (var (slot, given) in hints.Slots)
        {
            var role = variant == 2 && random.Below(6) == 0 ? Pools.All.Roles[random.Below(Pools.All.Roles.Length)] : given;
            var number = counts.GetValueOrDefault(role);
            counts[role] = number + 1;
            if (variant > 0 && random.Below(8) == 0)
                continue;
            if (variant > 0)
                number = random.Below(5);
            var suffix = random.Below(6) == 0 ? "" : $"_{number}";
            var kind = slot[0] == 'A' ? $"Array_{slot[1..]}" : $"_{slot}";
            Add($"M_Test__snp_Texture2D{kind}_{role}{suffix}", slot);
            if (variant == 2 && random.Below(8) == 0)
                Add($"M_Test__snp_Texture2D{kind}_{role}{suffix}", $"{slot}b");
        }
        foreach (var type in Pools.All.Textures)
        {
            if (random.Below(9) < (unknown ? 3 : 1))
                Add(type, "g");
        }
        return result;
    }

    private static MTD.ParamType MtdType(object value) => value switch
    {
        bool => MTD.ParamType.Bool,
        int => MTD.ParamType.Int,
        int[] => MTD.ParamType.Int2,
        float => MTD.ParamType.Float,
        float[] { Length: 2 } => MTD.ParamType.Float2,
        float[] { Length: 3 } => MTD.ParamType.Float3,
        _ => MTD.ParamType.Float4
    };
}

/// <summary>
/// Entries that no shipped table has: every member of every recipe, set at random. They reach the rules that the shipped
/// tables don't, such as a blend that asks for both of its forms.
/// </summary>
public sealed class MadeUpTables(string seed)
{
    private static readonly string[] Shaders =
    [
        "M[AMSN][Mb2]", "M[AMSN][Mb3][Ov_N]", "M[AMSN][Mb3]", "M[AMSN][Mb4]", "C[AMSN][VA_Frame]", "M[AMSN][VA_Frame]", "C[va_frame]", "M[Sky]", "M[Flame]", "M[LandScape]_CloudFog", "M[Water][Mb2]", "GXFlver_Water_Normal", "GXFlver_ColDifSpcMulMask",
        "GXFlver_ColDifSpcBumpIbl_Bloody_Df", "GXFlver_ColDif_Df", "GXFlver_ColDif_Df_Cloth", "GXFlver_ColDif_Df_Cm", "FRPG_Foliage_ColDif", "SAT_Equip"
    ];

    private readonly SplitMix _random = new(seed);

    /// <summary>By the name of the table's property</summary>
    public IEnumerable<(string Section, string Key, JsonNode Entry)> Entries()
    {
        foreach (var shader in Shaders.Concat(Enumerable.Range(0, 60).Select(i => $"C[Test_{i}]")))
        foreach (var section in typeof(MaterialShaderTable).GetProperties())
        {
            var named = Shaders.Contains(shader);
            var byPermutation = section.Name is "TextureInputs" or "Blends" or "Details" or "Magma" or "EmissiveMasks" or "Paint";
            // A blend replaces what the shader's entry says, so the shaders with a name to test don't all have one
            var rarity = section.Name switch { "Blends" => named ? 2 : 1, "Shaders" or "Details" or "Paint" or "Laser" => named ? 2 : 3, _ => 5 };
            if (One(rarity))
                yield return (section.Name, shader + (byPermutation ? Pick("", "", "@0", "@1", "@2") : ""), Of(section.PropertyType.GetGenericArguments()[1], section.Name, "", null));
        }

        // To adjust a color by 0 is still to adjust it
        yield return ("Blends", "C[Adjusted]", JsonNode.Parse("""{ "Albedo": 0, "AlbedoColorAdjust": "-1", "AlbedoColorAdjustIf": "1", "Layers": [{ "Albedo": 1, "Source": "Mask.r" }] }"""));
        // The paint takes the blend away, which leaves a double face
        yield return ("Blends", "GXFlver_Painted_Df", JsonNode.Parse("""{ "Albedo": 0, "Layers": [{ "Albedo": 1, "Source": "Mask.r" }] }"""));
        yield return ("Paint", "GXFlver_Painted_Df", new JsonObject());
        // A channel that isn't one is the first
        yield return ("Details", "C[Stacked]", JsonNode.Parse("""{ "StackWeightMap": 2, "Stack": [{ "Albedo": 0, "Channel": "x" }, { "Albedo": 1, "Channel": "g" }] }"""));
        // The table's deformer comes before that of the name
        yield return ("Shaders", "C[Swaying][VA_Frame]", JsonNode.Parse("""{ "Deformer": "Sway" }"""));
    }

    /// <summary>By the kind of file, those that are merged with another</summary>
    public Dictionary<string, JsonObject> Files()
    {
        (string, string, Type)[] kinds =
        [
            ("_Blends", "Blends", typeof(MaterialBlendRecipe)), ("_GeneratedBlends", "Blends", typeof(MaterialBlendRecipe)), ("_ColorAdjust", "Blends", typeof(MaterialColorAdjustRecipe)),
            ("_Details", "Details", typeof(MaterialDetailRecipe)), ("_Overlays", "Details", typeof(MaterialDetailRecipe)), ("_DetailStacks", "Details", typeof(MaterialDetailRecipe)),
            ("_Fur", "Fur", typeof(MaterialFurRecipe)), ("_FurMasks", "Fur", typeof(MaterialFurMask))
        ];
        var files = new Dictionary<string, JsonObject>();
        foreach (var (kind, section, type) in kinds)
        {
            files[kind] = [];
            foreach (var key in new[] { "A", "B", "C", "D", "E", "F" }.Where(_ => !One(3)))
                files[kind][key] = Of(type, section, "", null);
        }
        return files;
    }

    private bool One(int count) => _random.Below(count) == 0;

    private T Pick<T>(params T[] values) => values[_random.Below(values.Length)];

    private JsonNode Of(Type type, string section, string name, Type owner)
    {
        if (type == typeof(string))
            return Text(section, name, owner);
        if (type == typeof(int))
        {
            if (name.EndsWith("Permutations", StringComparison.Ordinal))
                return _random.Below(3);
            if (name == "RedSample")
                return _random.Below(2);
            return owner == typeof(MaterialMakeupLayerRecipe) ? _random.Below(8) - 2 : _random.Below(11) - 1;
        }
        if (type == typeof(float))
            return (_random.Below(41) - 10) / 8f;
        if (type == typeof(bool))
            return One(2);
        if (type.IsEnum)
            return Pick(Enum.GetNames(type));
        if (Nullable.GetUnderlyingType(type) is { } value)
            return Of(value, section, name, owner);

        if (type.IsAssignableTo(typeof(IDictionary)))
        {
            string[] keys = name switch
            {
                "Colors" => ["Core", "Edge", "Rim"],
                "Values" => ["Speed", "Displace", "DisplaceScroll"],
                "Defaults" => ["snp_0_float_0:0", "snp_0_float_1", "snp_1_color_0", "snp_1_float2_1", "snp_0_color_1:2"],
                "Params" => ["Amplitude", "Speed", "Direction"],
                "Textures" => section == "Laser" ? ["Edge", "Core", "Distort"] : ["VatPosition", "VatNormal"],
                _ => ["-1", "0", "1", "2", "3", "4", "5", "6", "7"]
            };
            return new JsonObject(keys.Where(_ => One(section == "TextureInputs" ? 3 : 2)).ToList().Select(key => KeyValuePair.Create(key, Of(type.GetGenericArguments()[1], section, name, owner))));
        }
        if (type.IsAssignableTo(typeof(IEnumerable)))
        {
            var element = type.GetElementType() ?? type.GetGenericArguments()[0];
            return new JsonArray(Enumerable.Range(0, name == "Layers" ? 1 + _random.Below(3) : _random.Below(5)).Select(_ => Of(element, section, name, owner)).ToArray());
        }

        var entry = new JsonObject();
        var few = One(2);
        foreach (var member in type.GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(member => member.CanWrite))
        {
            if (member.Name is "Source" or "Albedo" || (few || member.Name == "DetailChannels" ? One(4) : !One(4)))
                entry[member.Name] = Of(member.PropertyType, section, member.Name, type);
        }
        return entry;
    }

    private string Param(params string[] types) => $"snp_{_random.Below(2)}_{Pick(types)}_{_random.Below(3)}";

    private string Product() => string.Join('*', Enumerable.Range(0, 1 + _random.Below(2)).Select(_ => One(4) ? Pick("2", "-0.5", "1,000", "x") : Param("float", "float2", "color", "bool") + Pick("", "_0", "_1")));

    private string Text(string section, string name, Type owner) => (section, name) switch
    {
        ("TextureGroups", _) => $"group_{_random.Below(3)}",
        ("UvSets", _) => Pick("0", "1", "2", " 1", "-1", "x"),
        ("Metallic", _) => One(5) ? Pick("", ":", "a:b") : $"{Param("float2", "color")}:{_random.Below(4)}",
        ("Blends", "Source") => One(15) ? "Mask.a" : Pick("Mask.r", "Mask.g", "Mask.b", "COLOR1.x", "FACING", "TEXCOORD0.x", "TEXCOORD1.x", "TEXCOORD1.y", "TEXCOORD1.z", "TEXCOORD5.x", "TEXCOORD5.y"),
        ("Blends", "AddSource" or "FacingVertex") => Pick("TEXCOORD1.x", "TEXCOORD1.z", "TEXCOORD5.x", "Mask.r"),
        ("Blends", "ScaleSource") => Pick("COLOR1.w", "COLOR0.w"),
        ("Paint" or "Laser", "Albedo" or "Normal" or "Mask" or "Base" or "BaseNormal" or "Textures") => One(5) ? Pick("A0", "A1", "", "x", "-1") : $"{_random.Below(10)}",
        ("Paint", "Kind") => Pick(MaterialPaintWeight.Kinds.Append("dirt").ToArray()),
        ("Paint", "Shape") => Pick(MaterialPaintWeight.Shapes.Append("x").ToArray()),
        ("Paint", "Post") => Pick(MaterialPaintWeight.Posts.Append("x").ToArray()),
        ("Slots", "Kind") => Pick("Multiply", "Mix", "Line", "mix", "x"),
        ("Slots", "Customize") => Pick("Hair", "Skin", "Eye", "Shade", "BodyHair", "EyePatch", "FaceGen", "HairTint", "EyeTint", "SKIN", "x"),
        ("Slots", "Blend") => Pick("Multiply", "multiply", "Add"),
        ("Slots", "CharacterColor") => Pick("part", "skin"),
        ("Slots", "Body") => Pick("g_DiffuseTexture2", "g_DetailBumpmapTexture"),
        ("Slots", "Field") => Pick("face_cheek", "face_lip"),
        ("Details", "AlbedoBlend") => Pick("Overlay", "overlay", "x"),
        ("Details", "Channel") => Pick("r", "g", "b", "a", "x", "R"),
        (_, "Scale" or "Bias" or "DetailBias" or "SoftScale" or "DetailChannels") => string.Join(" + ", Enumerable.Range(0, 1 + _random.Below(2)).Select(_ => Product())),
        (_, "Color" or "AlbedoColor" or "BackColor" or "BaseColor" or "FacingDirection" or "Colors" or "Paint" or "Glow" or "Unpainted" or "Iris" or "CataractColor" or "Tint" or "Scatter" or "Absorption") => Param("color", "color", "float3"),
        ("Paint", _) => Pick("1", "0.5", "1,5", $"{Param("float")}", $"{Param("float2", "color")}:{_random.Below(4)}"),
        _ => Product()
    };
}

public sealed class Material
{
    public string Name;
    public MATBIN Matbin;
    public MTD Mtd;
    public bool GlossInSpecular;

    /// <summary>What the FLVER's material gives, by type</summary>
    public readonly Dictionary<string, string> FlverPaths = [];

    public readonly List<string> RoutedTypes = [];
}

/// <summary>SplitMix64, which is short enough to have twice</summary>
public sealed class SplitMix(string seed)
{
    private ulong _state = Tree.Fnv(seed);

    public int Below(int count)
    {
        _state += 0x9E3779B97F4A7C15;
        var z = _state;
        z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9;
        z = (z ^ (z >> 27)) * 0x94D049BB133111EB;
        return (int)((z ^ (z >> 31)) % (ulong)count);
    }
}

/// <summary>A value as sorted dictionaries, lists, texts and numbers, as the Rust structures serialize</summary>
public static class Tree
{
    private static readonly string[] Customize = ["None", "Hair", "Skin", "Eye", "Shade", "BodyHair", "EyePatch", "FaceGen", "HairTint", "EyeTint"];

    // Worked out from the others, but for these three, which are checked too
    private static readonly string[] Computed = ["FrpgShader", "ReadsVertexColor", "HasStackEntries"];

    private static readonly Dictionary<Type, List<(string Name, Func<object, object> Get)>> Members = [];

    public static object Of(object value)
    {
        switch (value)
        {
            case null or string or bool or int or uint:
                return value;
            // JSON has neither NaN nor an infinity
            case float number:
                return float.IsFinite(number) ? number : null;
            case Enum:
                return $"{value}";
            case MaterialMakeup makeup:
                return new SortedDictionary<string, object>(StringComparer.Ordinal)
                {
                    ["Layers"] = Of(new[] { makeup.Layer0, makeup.Layer1, makeup.Layer2, makeup.Layer3, makeup.Layer4, makeup.Layer5 }), ["Layout"] = makeup.Layout, ["Count"] = makeup.Count
                };
            case IDictionary map:
                var entries = new SortedDictionary<string, object>(StringComparer.Ordinal);
                foreach (DictionaryEntry entry in map)
                    entries[$"{entry.Key}"] = Of(entry.Value);
                return entries;
            case IEnumerable list:
                return list.Cast<object>().Select(Of).ToList();
        }

        var result = new SortedDictionary<string, object>(StringComparer.Ordinal);
        foreach (var (name, get) in MembersOf(value.GetType()))
            result[name] = Of(get(value));
        switch (value)
        {
            // What differs on purpose, see the package's document
            case MaterialSampler { Scale.Length: 0 }:
                result["Scale"] = new List<object> { 0f, 0f };
                break;
            case MaterialResolvedSlots slots:
                result["Color"] = Of(slots.Color?[..3]);
                result["Customize"] = Customize[slots.Customize];
                break;
            case MaterialResolvedMakeup:
                foreach (var (name, data) in (SortedDictionary<string, object>)result["Data"])
                    result[name] = data;
                result.Remove("Data");
                break;
        }
        return result;
    }

    private static List<(string Name, Func<object, object> Get)> MembersOf(Type type)
    {
        if (!Members.TryGetValue(type, out var members))
        {
            var vector = type.Namespace == "System.Numerics";
            var properties = type.GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(p => p.CanWrite || Computed.Contains(p.Name));
            var fields = type.GetFields(BindingFlags.Public | BindingFlags.Instance);
            Members[type] = members =
            [
                .. properties.Where(_ => !vector).Select(p => (p.Name, (Func<object, object>)p.GetValue)),
                .. fields.Select(f => (vector ? f.Name.ToLowerInvariant() : f.Name, (Func<object, object>)f.GetValue))
            ];
        }
        return members;
    }

    public static string Bits(float value) => float.IsNaN(value) ? "NaN" : $"{BitConverter.SingleToUInt32Bits(value):x8}";

    public static string Hash(object tree)
    {
        var text = new StringBuilder();
        Append(text, tree);
        return $"{Fnv(text.ToString()) >> 40:x6}";
    }

    private static void Append(StringBuilder text, object tree)
    {
        switch (tree)
        {
            case null:
                text.Append("null");
                break;
            case string words:
                text.Append('"').Append(words).Append('"');
                break;
            case bool flag:
                text.Append(flag ? "true" : "false");
                break;
            case float number:
                text.Append(Bits(number));
                break;
            case SortedDictionary<string, object> map:
                foreach (var (name, value) in map)
                {
                    text.Append(name).Append(':');
                    Append(text, value);
                    text.Append(';');
                }
                break;
            case List<object> list:
                text.Append('[');
                foreach (var value in list)
                {
                    Append(text, value);
                    text.Append(',');
                }
                text.Append(']');
                break;
            default:
                text.Append(CultureInfo.InvariantCulture, $"{tree}");
                break;
        }
    }

    public static ulong Fnv(string text)
    {
        var hash = 0xcbf29ce484222325;
        foreach (var b in Encoding.UTF8.GetBytes(text))
            hash = (hash ^ b) * 0x100000001b3;
        return hash;
    }
}
