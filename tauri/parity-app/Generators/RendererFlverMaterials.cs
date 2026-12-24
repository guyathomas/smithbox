using System.Collections;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using Microsoft.Extensions.Logging;
using Smithbox.Parity.RendererMaterialDefinitionsFixtures;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.MaterialEditor;
using StudioCore.Renderer;
using Veldrid;
using BoundingBox = Veldrid.Utilities.BoundingBox;
using Vortice.Vulkan;
using Material = Smithbox.Parity.RendererMaterialDefinitionsFixtures.Material;

namespace Smithbox.Parity.RendererFlverMaterialsFixtures;

/// <summary>
/// What FlverResource makes of the materials of models that use the made-up MTDs and MATBINs of RendererMaterialDefinitions:
/// the shader, its constants, which texture goes where, and the bytes that go to the graphics card without the textures and
/// with them. The test makes the same materials, so only hashes are kept, and the whole form of a few. With
/// SMITHBOX_FULL_FORMS set to a folder all forms are written there, and the test, run with the same variable, says what
/// differs. Compile it with -p:Only=Renderer*Material*, as it needs the other generator's materials.
/// </summary>
public sealed class RendererFlverMaterials : IFixtureGenerator
{
    public string Crate => "sb-render";

    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Static | BindingFlags.Instance;
    private const string MadeUp = "made_up";

    /// <summary>The games that the made-up tables are for in turn, as those say nothing about it</summary>
    private static readonly ProjectType[] MadeUpGames = [ProjectType.ER, ProjectType.BB, ProjectType.AC6, ProjectType.DS1R, ProjectType.SDT, ProjectType.DB, ProjectType.DES];

    private static readonly string[] Names = ["", "#11#Hair01", "Body_Hairy", "m30_00_low_hall", "#1x", "Cloth"];
    private static readonly float[] Scales = [0, 1, 2, 0.5f, float.NaN, -1.5f];
    private static readonly (string Name, string Container)[] Places = [("c1234.flver", "chr/c1234.chrbnd.dcx"), ("wp_a_0100.flver", "parts/wp_a_0100.partsbnd.dcx"), ("m10_00_00_00_000000.flver", "map/m10_00_00_00/m10_00_00_00_000000.mapbnd.dcx")];

    private readonly SortedDictionary<string, string> _full = new(StringComparer.Ordinal);
    private readonly HashSet<string> _seen = [];
    private object _requests;
    private MethodInfo _takeRequests;
    private Queue<Action<GraphicsDevice, CommandList>> _uploads;

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        var natives = Path.Join(AppContext.BaseDirectory, "runtimes", "linux-x64", "native");
        AssemblyLoadContext.Default.ResolvingUnmanagedDll += (_, name) =>
            NativeLibrary.TryLoad(Path.Join(natives, $"lib{name}.so"), out var library) ? library : 0;
        var project = typeof(RendererFlverMaterials).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(assets))
            Directory.CreateSymbolicLink(assets, Path.GetFullPath(Path.Join(project, "..", "..", "src", "Smithbox.Data", "Assets")));
        CFG.Current = new CFG();
        Startup.Current = new Startup { SetProgramLanguage = true, Program_Language = "Test Language" };
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        StudioCore.Smithbox.Orchestrator = Blank<ProjectOrchestrator>();

        // The bytes are taken from the uploads that wait, which are never run
        var device = GraphicsDevice.CreateVulkan(new GraphicsDeviceOptions(false));
        SetStatic(typeof(SceneRenderer), "Device", device);
        SetStatic(typeof(SceneRenderer), "_acceptsWork", true);
        SetStatic(typeof(SceneRenderer), "MaterialBufferAllocator", new GPUBufferAllocator(1 << 24, VkBufferUsageFlags.StorageBuffer));
        _uploads = (Queue<Action<GraphicsDevice, CommandList>>)typeof(SceneRenderer).GetField("BackgroundUploadQueue", Hidden).GetValue(null);
        _requests = typeof(ResourceManager).GetField("_notificationRequests", Hidden).GetValue(null);
        _takeRequests = _requests.GetType().GetMethod("TryReceiveAll");

        var folder = Path.Join(assets, "Material Definitions");
        foreach (var game in Enum.GetValues<ProjectType>().Where(game => game != ProjectType.Undefined))
            Write(fixtures, $"{game}", game, RendererMaterialDefinitions.LoadTable(game), new Inputs($"{game}", Inputs.Shipped(folder, $"{game}")));
        var entries = new MadeUpTables("made up").Entries().ToList();
        Write(fixtures, MadeUp, null, RendererMaterialDefinitions.LoadTable(entries),
            new Inputs(MadeUp, entries.Select(entry => (Inputs.KindOf(entry.Section), entry.Key, JsonSerializer.SerializeToElement(entry.Entry)))));
        fixtures.Bytes("flver_materials/full.txt", Encoding.UTF8.GetBytes(string.Join("", _full.Select(form => $"{form.Key}\n{form.Value}\n"))));
    }

    private void Write(Fixtures fixtures, string name, ProjectType? game, MaterialShaderTable table, Inputs inputs)
    {
        var folder = Environment.GetEnvironmentVariable("SMITHBOX_FULL_FORMS");
        var lines = new StringBuilder();
        var all = new StringBuilder();
        foreach (var (shader, permutation) in inputs.Keys())
        {
            var hashes = new List<string>();
            for (var variant = 0; variant < Math.Min(inputs.Variants(shader), 40); variant++)
            {
                var key = $"{name} {shader}@{permutation} {variant}";
                var random = new SplitMix($"flver|{key}");
                var form = Form(random, game ?? MadeUpGames[random.Below(MadeUpGames.Length)], table, inputs.Material(shader, permutation, variant), out var parts);
                hashes.Add($"{Tree.Fnv(form) >> 40:x6}");
                all.Append(key).Append('\n').Append(form).Append('\n');
                if (parts.Count(_seen.Add) > 0)
                    _full[key] = form;
            }
            lines.Append($"{shader}@{permutation} {string.Join(' ', hashes)}\n");
        }
        fixtures.Bytes($"flver_materials/{name}.txt", Encoding.UTF8.GetBytes(lines.ToString()));
        if (folder != null)
        {
            Directory.CreateDirectory(folder);
            File.WriteAllText(Path.Join(folder, $"{name}.txt"), all.ToString());
        }
    }

    ///------------------------------------------------------------
    /// One material
    ///------------------------------------------------------------
    private string Form(SplitMix random, ProjectType game, MaterialShaderTable table, Material input, out List<string> parts)
    {
        var descriptor = new ProjectDescriptor { ProjectType = game, ProjectPath = "", DataPath = "" };
        var project = new ProjectEntry { Descriptor = descriptor };
        StudioCore.Smithbox.Orchestrator.SelectedProject = project;
        var bank = new MaterialBank("", project, null) { ShaderTable = table };
        var isDes = game == ProjectType.DES;

        // Games without MATBINs never have one
        if (input.Mtd == null && !RenderProfile.Of(project).Matbin)
            input.Mtd = AsMtd(input.Matbin);
        foreach (var texture in input.Mtd?.Textures ?? [])
            texture.Extended = texture.Path != "";
        MaterialDefinition definition;
        if (input.Mtd != null)
        {
            definition = RendererMaterialDefinitions.FromMtd(bank, input);
        }
        else
        {
            definition = MaterialDefinition.FromMatbin(input.Name, input.Matbin, table);
            ((IDictionary)Field(bank, "MATBINLookup"))[input.Name] = input.Matbin;
        }
        if (random.Below(24) == 0)
        {
            definition = null;
            ((IDictionary)Field(bank, "MATBINLookup")).Clear();
            ((IDictionary)Field(bank, "MTDLookup")).Clear();
        }
        else
        {
            ((IDictionary)Field(bank, "Definitions"))[input.Name] = definition;
        }
        project.Handler = Blank<ProjectEditorHandler>();
        project.Handler.MaterialData = Blank<MaterialData>();
        project.Handler.MaterialData.PrimaryBank = bank;

        var textures = new List<ModelTexture>();
        foreach (var type in input.RoutedTypes)
        {
            if ((type == null && !isDes) || random.Below(8) == 0)
                continue;
            // Here the C# only goes by the name, and takes a texture that is for something else as an opacity. When it reads a
            // file for a map it does not
            if (type?.Contains("OpacityTexture1", StringComparison.OrdinalIgnoreCase) == true && MaterialBinding.Route(definition, type, null, false) is not { Use: MaterialTextureUse.Opacity, LoadedElsewhere: false })
                continue;
            var path = random.Below(4) switch { 0 => "", 1 => "dummy128.tga", _ => $@"N:\FLVER\Tex_{textures.Count}.tga" };
            var scale = random.Below(3) == 0 ? new Vector2(Scales[random.Below(Scales.Length)], Scales[random.Below(Scales.Length)]) : Vector2.One;
            textures.Add(new ModelTexture(type, path, scale));
        }
        var name = Names[random.Below(Names.Length)];
        var mtd = $"N:/SPRJ/{input.Name}.mtd";
        var settings = RenderSettings.Viewport;
        settings.Viewport_Map_Lightmaps = random.Below(2) == 0;
        settings.Viewport_Enable_Texturing = random.Below(16) != 0;
        var place = Places[random.Below(Places.Length)];
        var uvScale = random.Below(2) == 0 ? 1024f : 2048f;
        var fades = random.Below(2) == 0;
        var intensity = random.Below(4);

        using var pool = new ResourcePool("test");
        var resource = new FlverResource();
        GC.SuppressFinalize(resource);
        typeof(FlverResource).GetProperty("Context").SetValue(resource, new ResourceLoadContext(pool, place.Name, place.Container, 0));
        IFlverMaterial material;
        if (isDes)
        {
            material = new ModelMaterial(name, mtd, textures);
        }
        else
        {
            var list = new FLVER2.GXList();
            list.Add(new FLVER2.GXItem("GX00", 100, [1, 2, 3, 4]));
            if (intensity > 0)
                list.Add(new FLVER2.GXItem("GX01", 100, BitConverter.GetBytes(new[] { 0.5f, 2f, float.NaN }[intensity - 1])));
            resource.Flver = new FLVER2 { GXLists = [list] };
            material = new FLVER2.Material
            {
                Name = name, MTD = mtd, GXIndex = 0,
                Textures = textures.Select(t => new FLVER2.Texture { ParamName = t.ParamName, Path = t.Path, TilingScale = t.Scale }).ToList()
            };
        }

        var made = new FlverResource.FlverMaterial { UvPackScale = isDes ? 2048f : uvScale, VertexAlphaFades = fades && !isDes };
        GC.SuppressFinalize(made);
        _uploads.Clear();
        typeof(FlverResource).GetMethod("ProcessMaterial", Hidden, [typeof(IFlverMaterial), typeof(FlverResource.FlverMaterial)]).Invoke(resource, [material, made]);
        return Describe(resource, made, definition, out parts);
    }

    private string Describe(FlverResource resource, FlverResource.FlverMaterial made, MaterialDefinition definition, out List<string> parts)
    {
        // Which texture each place waits for
        var names = new SortedDictionary<int, string>();
        object[] arguments = [null];
        if ((bool)_takeRequests.Invoke(_requests, arguments))
        {
            foreach (var request in (IEnumerable)arguments[0])
                {
                // Without an MTD or MATBIN a place without a path waits for a texture without a name
                if (((IResourceHandle)Member(request, "Handle")).Name is { Length: > 0 } name)
                    names[(int)Member(request, "tag")] = name;
            }
        }

        made.UpdateMaterial();
        var empty = Uploaded();
        foreach (var slot in names.Keys)
        {
            var handle = Blank<TexturePool.TextureHandle>();
            GC.SuppressFinalize(handle);
            Set(handle, "TexHandle", (uint)(100 + slot));
            var texture = Blank<TextureResource>();
            GC.SuppressFinalize(texture);
            Set(texture, "GPUTexture", handle);
            Set(texture, "LegacySrgbBc1", slot % 2 == 1);
            made.TextureResources[slot] = ResourceHandle<TextureResource>.TempHandleFromResource(texture);
        }
        made.UpdateMaterial();
        var loaded = Uploaded();

        var constants = (made.SpecializationConstants ?? []).OrderBy(c => c.ID).Select(c => $"{c.ID}={Number(c)}");
        var mesh = new FlverResource.FlverSubmesh { Material = made, Bounds = new BoundingBox(Vector3.Zero, Vector3.Zero) };
        typeof(FlverResource).GetMethod("PadDeformedBounds", Hidden).Invoke(null, [mesh]);
        var form = new StringBuilder();
        void Line(string name, object value) => form.Append(CultureInfo.InvariantCulture, $"{name}: {value}\n");
        Line("shader", $"{Path.GetFileName(made.ShaderName.Replace('\\', '/'))} {made.LayoutType}");
        Line("constants", string.Join(' ', constants));
        Line("model", $"{made.MaterialMask} {made.IsBodyHair} {resource.HasLowDetailNaming}");
        Line("drawing", $"{made.Blending} {made.DepthWrite} {made.MeshDecal} {made.UsesLightmap}");
        // Nothing is asked for without textures
        Line("glow", made.LayoutType != MeshLayoutType.LayoutSky && made.MayGlow);
        var needs = made.LayoutType == MeshLayoutType.LayoutSky
            ? "none"
            : $"{made.MaxUvSets} {made.ThirdUvIndex} {made.OpacityFadeUvIndex} {made.BlendVertexAttribute} {definition?.ReadsVertexColor == true} {definition?.Deformer == MaterialDeformer.VatFrame} {definition?.Laser != null} {Tree.Bits(mesh.Bounds.Max.X)}";
        Line("needs", needs);
        Line("textures", string.Join(' ', names.Select(n => $"{n.Key}={n.Value}")));
        // The simple shader reads nothing of it
        var isPlain = made.LayoutType == MeshLayoutType.LayoutSky;
        Line("empty", isPlain ? "" : Words(empty));
        Line("loaded", isPlain ? "" : Words(loaded));

        parts = [$"{made.ShaderName}", $"{empty.GetType().Name}", $"{made.Blending}", $"{definition?.Deformer}", $"{definition?.Surface}", $"customize {FlverResource.CustomizeMode(definition)}", .. names.Keys.Select(slot => $"texture {slot}")];
        made.MaterialBuffer.Dispose();
        return form.ToString().TrimEnd('\n');
    }

    /// <summary>The structure that the last upload sends</summary>
    private object Uploaded()
    {
        var target = _uploads.Last().Target;
        _uploads.Clear();
        return new[] { "stacked", "layered", "watery", "glowing", "detailed", "blended", "customized", "painted", "lasered", "deformed", "shaded" }
            .Select(name => target.GetType().GetField(name, Hidden).GetValue(target)).First(value => value != null);
    }

    private static string Words(object structure)
    {
        var size = Marshal.SizeOf(structure.GetType());
        var bytes = (byte[])typeof(RendererFlverMaterials).GetMethod(nameof(Bytes), Hidden).MakeGenericMethod(structure.GetType()).Invoke(null, [structure]);
        // Which NaN it is differs between processors
        return string.Join(' ', MemoryMarshal.Cast<byte, uint>(bytes).ToArray().Select(word => (word & 0x7F800000) == 0x7F800000 && (word & 0x7FFFFF) != 0 ? "NaN" : $"{Half(word) | (Half(word >> 16) << 16):x}"));

        static uint Half(uint word) => (word & 0x7C00) == 0x7C00 && (word & 0x3FF) != 0 ? 0x7E00 : word & 0xFFFF;
    }

    private static byte[] Bytes<T>(T structure) where T : unmanaged => MemoryMarshal.AsBytes(new ReadOnlySpan<T>(ref structure)).ToArray();

    private static string Number(SpecializationConstant constant) => constant.Type switch
    {
        ShaderConstantType.Bool => constant.Data != 0 ? "1" : "0",
        ShaderConstantType.Float => Tree.Bits(BitConverter.UInt32BitsToSingle((uint)constant.Data)),
        _ => $"{constant.Data}"
    };

    private static MTD AsMtd(MATBIN matbin)
    {
        var mtd = new MTD { ShaderPath = matbin.ShaderPath };
        foreach (var param in matbin.Params)
        {
            var value = param.Value is float[] { Length: 5 } color ? color[..4] : param.Value;
            mtd.Params.Add(new MTD.Param(param.Name, Inputs.MtdType(value), value));
        }
        foreach (var sampler in matbin.Samplers)
            mtd.Textures.Add(new MTD.Texture { Type = sampler.Type, Path = sampler.Path, UVNumber = mtd.Textures.Count % 5 });
        return mtd;
    }

    ///------------------------------------------------------------
    /// Reflection
    ///------------------------------------------------------------
    private static T Blank<T>() => (T)RuntimeHelpers.GetUninitializedObject(typeof(T));

    private static object Field(object of, string name) => of.GetType().GetField(name, Hidden).GetValue(of);

    private static object Member(object of, string name) =>
        of.GetType().GetField(name, Hidden) is { } field ? field.GetValue(of) : of.GetType().GetProperty(name, Hidden).GetValue(of);

    private static void SetStatic(Type type, string name, object value)
    {
        if (type.GetField(name, Hidden) is { } field)
            field.SetValue(null, value);
        else
            type.GetProperty(name, Hidden).SetValue(null, value);
    }

    private static void Set(object of, string name, object value)
    {
        if ((of.GetType().GetField(name, Hidden) ?? of.GetType().GetField($"<{name}>k__BackingField", Hidden)) is { } field)
            field.SetValue(of, value);
        else
            of.GetType().GetProperty(name, Hidden).SetValue(of, value);
    }

    /// <summary>As FLVER0 has them, whose textures don't always have a type and have no scale</summary>
    private sealed record ModelMaterial(string Name, string MTD, List<ModelTexture> All) : IFlverMaterial
    {
        public IReadOnlyList<IFlverTexture> Textures => All;
    }

    private sealed record ModelTexture(string ParamName, string Path, Vector2 Scale) : IFlverTexture;
}
