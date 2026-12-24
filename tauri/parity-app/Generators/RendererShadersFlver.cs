using System.Numerics;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Text;
using System.Text.Json;
using StudioCore.Renderer;
using Veldrid;
using Vortice.Vulkan;

namespace Smithbox.Parity.RendererShadersFlverFixtures;

/// <summary>
/// What the shader of models draws of two random triangles with random materials, in light of all kinds, what it finds under
/// the cursor, and what it leaves for passes that only take the depth. It needs a Vulkan device (a software one will do, and
/// is best, as the test has the same).
///
/// shared.bin has the textures and the tables of lights, which all cases share. cases.jsonl has one case on each line, and
/// cases.bin what is in buffers, and the pictures. The test reads them in the order they are written here. The params are as
/// the port has them: without the cursor, and with switches in place of the numbers of textures that it binds by themselves.
/// </summary>
public sealed class RendererShadersFlver : IFixtureGenerator
{
    public string Crate => "sb-render";

    private const uint Size = 12;
    private const int TargetCount = 5;
    private const int BoneCount = 4;
    private const int VertexCount = 6;

    // The first four are those that the application always has
    private const int TextureCount = 20;
    private const int CubeCount = 4;
    private const int VolumeCount = 10;
    private const int TextureSize = 8;
    private const int CubeSize = 4;
    private const int CubeLevels = 3;
    private const int VolumeSize = 4;
    private const int ShadowSize = 32;
    // After the 2D textures
    private const uint ShadowMap = TextureCount, RainMap = TextureCount + 1, SceneDepth = TextureCount + 2;

    private const int RecordEntries = 20;
    private const int EntrySize = 48;
    private const int LightCount = 6;
    private const int VolumesInTable = 3;
    // In entries of the tables themselves, from the start of the buffer. The material is before them.
    private const uint VolumeStart = 4, LightStart = 20, LightmapStart = 52;
    private const int TableSize = 56 * EntrySize;

    private static readonly string Natives = Path.Join(AppContext.BaseDirectory, "runtimes", "linux-x64", "native");
    private const BindingFlags Fields = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    private static readonly uint[] Games = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 15];

    /// <summary>What a material is about, and how many cases it has</summary>
    private static readonly (string Kind, int Count)[] Kinds =
    [
        ("Plain", 44), ("Layers", 40), ("Recipe", 16), ("Extended", 10), ("Adjusted", 16), ("Detail", 8), ("Stack", 14), ("Magma", 6),
        ("Unlit", 4), ("Water", 12), ("Fur", 8), ("Snow", 6), ("ReflectWater", 6), ("Laser", 12), ("Customize", 36), ("Paint", 12), ("Deform", 30),
        ("Outline", 6)
    ];

    private readonly Random _random = new(1);
    private GraphicsDevice _device;
    private ResourceFactory _factory;
    private Texture[] _colors;
    private Texture _staging;
    private Framebuffer _target, _outlineTarget;
    private ResourceLayout[] _layouts;
    private ResourceSet _textures, _cubesAndVolumes;
    private byte[] _tables;

    public void Generate(Fixtures fixtures)
    {
        AssemblyLoadContext.Default.ResolvingUnmanagedDll += (_, name) =>
            NativeLibrary.TryLoad(Path.Join(Natives, $"lib{name}.so"), out var library) ? library : 0;
        _device = GraphicsDevice.CreateVulkan(new GraphicsDeviceOptions(false) { PreferStandardClipSpaceYDirection = true });
        _factory = _device.ResourceFactory;
        SamplerSet.Initialize(_device);

        const VkFormat format = VkFormat.R16G16B16A16Sfloat;
        _colors = Enumerable.Range(0, TargetCount).Select(_ => Target(format, VkImageUsageFlags.ColorAttachment | VkImageUsageFlags.Sampled)).ToArray();
        var depth = Target(VkFormat.D32Sfloat, VkImageUsageFlags.DepthStencilAttachment);
        _target = _factory.CreateFramebuffer(new FramebufferDescription(depth, _colors));
        _outlineTarget = _factory.CreateFramebuffer(new FramebufferDescription(depth, _colors[0]));
        _staging = _factory.CreateTexture(new TextureDescription
        {
            Width = Size, Height = Size, Depth = 1, MipLevels = 1, ArrayLayers = 1, Format = format, Type = VkImageType.Image2D,
            Tiling = VkImageTiling.Linear, SampleCount = VkSampleCountFlags.Count1
        });

        var shared = new MemoryStream();
        MakeTextures(shared);
        _tables = MakeTables();
        shared.Write(_tables);
        fixtures.Bytes("flver_shaders/shared.bin", shared.ToArray());

        var (cases, data) = (new StringBuilder(), new MemoryStream());
        foreach (var (kind, count) in Kinds)
        {
            for (var number = 0; number < count; number++)
                cases.Append(JsonSerializer.Serialize(Draw(kind, number, data))).Append('\n');
        }
        fixtures.Bytes("flver_shaders/cases.jsonl", Encoding.ASCII.GetBytes(cases.ToString()));
        fixtures.Bytes("flver_shaders/cases.bin", data.ToArray());
    }

    private float Range(float from, float to) => from + (float)_random.NextDouble() * (to - from);

    private bool Chance(double chance) => _random.NextDouble() < chance;

    private T OneOf<T>(params T[] values) => values[_random.Next(values.Length)];

    private Vector3 Vector(float from, float to) => new(Range(from, to), Range(from, to), Range(from, to));

    private Vector4 Vector4Of(float from, float to) => new(Vector(from, to), Range(from, to));

    private Vector3 Direction() => Vector3.Normalize(Vector(-1, 1) + new Vector3(0.01f, 0, 0));

    private byte[] Bytes(int count)
    {
        var bytes = new byte[count];
        _random.NextBytes(bytes);
        return bytes;
    }

    private static byte[] Raw<T>(params T[] values) where T : unmanaged => MemoryMarshal.AsBytes<T>(values).ToArray();

    private byte[] Halves(int count, float from, float to) => Raw(Enumerable.Range(0, count).Select(_ => (Half)Range(from, to)).ToArray());

    private byte[] Floats(int count, float from, float to) => Raw(Enumerable.Range(0, count).Select(_ => Range(from, to)).ToArray());

    private Texture Target(VkFormat format, VkImageUsageFlags usage) => _factory.CreateTexture(TextureDescription.Texture2D(
        Size, Size, 1, 1, format, usage, VkImageCreateFlags.None, VkImageTiling.Optimal, VkSampleCountFlags.Count1));

    private Texture Filled(uint size, uint depth, uint levels, VkFormat format, bool isCube, Func<int, byte[]> pixels, Stream shared)
    {
        var layers = isCube ? 6u : 1;
        var texture = _factory.CreateTexture(new TextureDescription
        {
            Width = size, Height = size, Depth = depth, MipLevels = levels, ArrayLayers = 1, Format = format,
            Type = depth > 1 ? VkImageType.Image3D : VkImageType.Image2D, Tiling = VkImageTiling.Optimal, SampleCount = VkSampleCountFlags.Count1,
            Usage = VkImageUsageFlags.Sampled, CreateFlags = isCube ? VkImageCreateFlags.CubeCompatible : VkImageCreateFlags.None
        });
        // One level after another, as a copy of several layers takes them for lying next to each other
        for (var level = 0; level < levels; level++)
        {
            var side = (int)size >> level;
            var staging = _factory.CreateTexture(new TextureDescription
            {
                Width = (uint)side, Height = (uint)side, Depth = depth, MipLevels = 1, ArrayLayers = layers, Format = format,
                Type = depth > 1 ? VkImageType.Image3D : VkImageType.Image2D, Tiling = VkImageTiling.Linear, SampleCount = VkSampleCountFlags.Count1
            });
            for (var layer = 0u; layer < layers; layer++)
            {
                var bytes = pixels(side * side * (int)depth);
                shared.Write(bytes);
                var mapped = _device.Map(staging, MapMode.Write, layer);
                Marshal.Copy(bytes, 0, mapped.Data, bytes.Length);
                _device.Unmap(staging, layer);
            }
            var commands = _factory.CreateCommandList(QueueType.Graphics);
            commands.CopyTexture(staging, 0, 0, 0, 0, 0, texture, 0, 0, 0, (uint)level, 0, (uint)side, (uint)side, depth, layers);
            _device.SubmitCommands(commands);
            _device.WaitForIdle();
        }
        return texture;
    }

    private void MakeTextures(Stream shared)
    {
        byte[][] defaults = [[128, 128, 128, 255], [128, 128, 0, 255], [0, 0, 0, 255], [255, 255, 255, 255]];
        var textures = new List<BindableResource>();
        // Not in the file, but for the grey one the test checks against what the port has
        textures.AddRange(defaults.Select(color => Filled(1, 1, 1, VkFormat.R8G8B8A8Unorm, false, _ => color, Stream.Null)));
        while (textures.Count < TextureCount)
            textures.Add(Filled(TextureSize, 1, 1, VkFormat.R8G8B8A8Unorm, false, count => Bytes(count * 4), shared));
        // The application has depth textures there, but a colour reads the same
        textures.Add(Filled(ShadowSize, 1, 1, VkFormat.R32Sfloat, false, count => Floats(count, 0.3f, 0.7f), shared));
        textures.Add(Filled(ShadowSize, 1, 1, VkFormat.R32Sfloat, false, count => Floats(count, 0.3f, 0.7f), shared));
        textures.Add(Filled(Size, 1, 1, VkFormat.R32Sfloat, false, count => Floats(count, 0, 0.04f), shared));

        const VkFormat wide = VkFormat.R16G16B16A16Sfloat;
        var none = Raw((Half)0.5f, (Half)0.5f, (Half)0.5f, (Half)0.5f);
        var cubes = new List<BindableResource> { Filled(1, 1, 1, wide, true, _ => none, Stream.Null) };
        while (cubes.Count < CubeCount)
            cubes.Add(Filled(CubeSize, 1, CubeLevels, wide, true, count => Halves(count * 4, 0, 2), shared));
        var volumes = new List<BindableResource> { Filled(1, 1, 1, wide, false, _ => none, Stream.Null) };
        while (volumes.Count < VolumeCount)
            volumes.Add(Filled(VolumeSize, VolumeSize, 1, wide, false, count => Halves(count * 4, volumes.Count == VolumeCount - 1 ? 0 : -0.5f, 1), shared));

        const VkShaderStageFlags stages = VkShaderStageFlags.Vertex | VkShaderStageFlags.Fragment;
        ResourceLayout Of(params (VkDescriptorType Type, int Count)[] bindings) => _factory.CreateResourceLayout(new ResourceLayoutDescription(
            bindings.Select((binding, i) => new ResourceLayoutElementDescription($"binding{i}", binding.Type, stages, VkDescriptorBindingFlags.None, (uint)binding.Count)).ToArray()));
        var storage = Of((VkDescriptorType.StorageBuffer, 1));
        _layouts =
        [
            Of((VkDescriptorType.UniformBuffer, 1), (VkDescriptorType.StorageBuffer, 1)), storage, Of((VkDescriptorType.SampledImage, textures.Count)),
            Of((VkDescriptorType.SampledImage, cubes.Count), (VkDescriptorType.SampledImage, volumes.Count)), storage, SamplerSet.SamplersLayout, storage, storage
        ];
        _textures = _factory.CreateResourceSet(new ResourceSetDescription(_layouts[2], textures.ToArray()));
        _cubesAndVolumes = _factory.CreateResourceSet(new ResourceSetDescription(_layouts[3], [.. cubes, .. volumes]));
    }

    private MapLightData Light()
    {
        var outer = Range(20, 80);
        var light = new SceneLight
        {
            Type = (SceneLightType)_random.Next(0, 3), Position = Vector(-3, 3), Direction = Direction(), Color = Vector(0, 1), Intensity = Range(0, 3),
            Range = Chance(0.2) ? 0 : Range(2, 8), FadeAcrossRange = Chance(0.7), FullStrengthRange = Range(0, 3), LinearFade = Chance(0.3),
            InnerConeAngleDegrees = Range(0, outer), OuterConeAngleDegrees = outer, HorizontalAxis = Direction(),
            HorizontalOuterConeAngleDegrees = Chance(0.4) ? 0 : Range(20, 80), SpecularColor = Chance(0.5) ? Vector(0, 1) : null,
            SpecularIntensity = Chance(0.5) ? Range(0, 3) : null
        };
        return (MapLightData)typeof(SceneLight).GetMethod("ToMapGpu", Fields).Invoke(light, null);
    }

    /// <summary>The volumes, lights and lightmaps after the material</summary>
    private byte[] MakeTables()
    {
        var bytes = new byte[TableSize];
        for (var i = 0; i < VolumesInTable; i++)
        {
            // The last holds everything
            var half = i == VolumesInTable - 1 ? new Vector3(20) : Vector(0.5f, 3);
            var toWorld = Matrix4x4.CreateScale(half) * Matrix4x4.CreateFromYawPitchRoll(Range(-1, 1), Range(-1, 1), 0) * Matrix4x4.CreateTranslation(Vector(-1, 1));
            Matrix4x4.Invert(toWorld, out var toLocal);
            uint Volume(int texture) => (uint)texture + 1;
            var middle = toWorld.Translation;
            var bounds = new Vector4(new Vector3(half.Length()), 0);
            var volume = new IrradianceVolumeData
            {
                BoundsMin = new Vector4(middle, 0) - bounds, BoundsMax = new Vector4(middle, 0) + bounds, WorldToLocal = toLocal,
                ExtentsFade = new Vector4(half, 1 / Range(0.1f, 1)), VoxelCountsScale = new Vector4(VolumeSize, VolumeSize, VolumeSize, Range(0.5f, 2)),
                Bake0X = Volume(0), Bake0Y = Volume(1), Bake0Z = Volume(2), Bake0W = Volume(3), Bake1X = Volume(4), Bake1Y = Volume(5), Bake1Z = Volume(6),
                Bake1W = Volume(7), ShLuminance0 = Vector4Of(0.1f, 1), ShLuminance1 = Vector4Of(0.1f, 1),
                Info = new Vector4(i, 0, 1, i == 0 ? 0 : Range(0, 1)), Params = Vector4Of(0, 2)
            };
            Raw(volume).CopyTo(bytes, (int)(VolumeStart + i) * IrradianceVolumeData.Size);
        }
        for (var i = 0; i < LightCount; i++)
            Raw(Light()).CopyTo(bytes, (int)(LightStart + i) * MapLightData.Size);
        for (var i = 0; i < 3; i++)
        {
            var lightmap = new LightmapData
            {
                ColorTexture = (uint)_random.Next(4, TextureCount), DirectionTexture = (uint)_random.Next(4, TextureCount), UvScaleOffset = Vector4Of(0, 1),
                HdrScale = Vector4Of(0, 3)
            };
            Raw(lightmap).CopyTo(bytes, (int)(LightmapStart + i) * LightmapData.Size);
        }
        return bytes;
    }

    /// <summary>A texture, or at times one of those that stand for none</summary>
    private uint Tex() => (uint)(Chance(0.15) ? _random.Next(4) : _random.Next(4, TextureCount));

    private uint TwoTextures() => Tex() | Tex() << 16;

    private T Filled<T>(params (string Name, object Value)[] own) where T : unmanaged
    {
        object value = default(T);
        foreach (var field in typeof(T).GetFields(BindingFlags.Instance | BindingFlags.Public))
        {
            var name = field.Name;
            field.SetValue(value, field.FieldType.Name switch
            {
                nameof(UInt16) => (ushort)Tex(),
                nameof(UInt32) => Tex(),
                nameof(Single) => Range(0, 1),
                nameof(Vector2) => new Vector2(Range(-1, 3), Range(-1, 3)),
                nameof(Vector3) => Vector(-0.2f, 1.2f),
                nameof(Vector4) when name.Contains("Tiling") => Vector4Of(-1, 3),
                nameof(Vector4) when name.Contains("Scroll") || name.Contains("Flow") => Vector4Of(-1, 1),
                nameof(Vector4) => Vector4Of(-0.1f, 1.2f),
                _ => throw new InvalidDataException(name)
            });
        }
        foreach (var (name, given) in own)
            typeof(T).GetField(name).SetValue(value, given);
        return (T)value;
    }

    private uint Halves2(float from, float to) => MaterialLayeredHeight.PackScroll(Range(from, to), Range(from, to));

    private uint Source(string kind, int layer, bool hasTexCoords)
    {
        uint[] channels = hasTexCoords ? [0, 1, 2, 3, 4, 5, 6, 7] : [0, 1, 2, 6];
        var source = OneOf(channels);
        uint If(uint flag, double chance = 0.4) => Chance(chance) ? flag : 0;
        source |= If(8) | If(16);
        if (kind == "Extended")
            return source | 32 | If(64) | Tex() << 16;
        if (kind != "Adjusted")
            return source;
        source |= If(2048) | If(4096) | If(8192) | If(32768);
        if (hasTexCoords)
            source |= If(128 | (uint)_random.Next(3, 6) << 8) | If(65536 | (uint)OneOf(0, 3, 4, 5) << 17, 0.3);
        return layer == 0 ? source | 16384 : source;
    }

    /// <summary>All that a record can have. The constants say what is read.</summary>
    private byte[] Record(string kind, uint game, Dictionary<uint, object> constants, bool hasTexCoords)
    {
        var bytes = new byte[RecordEntries * EntrySize];
        void Put<T>(int entry, T value) where T : unmanaged => Raw(value).CopyTo(bytes, entry * EntrySize);

        var isMetallic = constants.TryGetValue(12, out var metallic) && (bool)metallic;
        ushort Uv(params int[] flags) => (ushort)(_random.Next(2) | flags.Where(_ => Chance(0.3)).Aggregate(0, (all, flag) => all | flag));
        var lighting = OneOf(0, 0, 0x100, 0x200 | _random.Next(4) << 10 | _random.Next(16) << 12);
        ushort Shininess() => isMetallic ? BitConverter.HalfToUInt16Bits((Half)Range(-0.5f, 0.5f)) : (ushort)Tex();
        Put(0, Filled<Material>(("shininessTex", Shininess()), ("shininessTex2", Shininess()), ("shininessTex3", Shininess()), ("shininessTex4", Shininess()),
            ("uvSet", (ushort)(_random.Next(2) | lighting)), ("uvSet2", Uv(0x100, 0x200, 0x400)), ("uvSet3", kind == "Outline" ? (ushort)0 : Uv(0x100, 0x200)), ("uvSet4", Uv())));
        Put(1, Filled<MaterialShading>(("DiffuseAlpha", new Vector4(Vector(0.2f, 1.2f), Chance(0.4) ? 0 : Range(0, 0.5f)))));
        Put(2, Filled<MaterialEffects>(("EmissiveColor", new Vector4(Vector(0, 1), kind == "Fur" ? Range(0, 1) : Chance(0.3) ? -1 : 0))));
        Put(3, Deform(constants.TryGetValue(60, out var deformer) ? (int)deformer : 0));
        Put(4, Filled<MaterialLayerTiling>());
        Put(5, Filled<MaterialBlend>(("Sharpness", Vector4Of(-1, 3)), ("Detail", Vector4Of(-1, 2)), ("Source1", Source(kind, 0, hasTexCoords)),
            ("Source2", Source(kind, 1, hasTexCoords)), ("Source3", Source(kind, 2, hasTexCoords))));
        Put(6, Filled<MaterialLayerTint>());
        Put(7, Filled<MaterialLayerScroll>());
        var stack = kind == "Stack" ? (uint)_random.Next(5) << 8 | MaterialDetail.HasStackEntries : 0;
        Put(8, Filled<MaterialDetail>(("Pad0", (Chance(0.4) ? 1u : 0) | stack), ("Pad1", BitConverter.SingleToUInt32Bits(Range(0, 2)))));
        Put(9, Filled<MaterialMagma>(("Tiling", new Vector4(Range(-1, 3), Range(-1, 3), Range(0, 3), Range(0.5f, 3))), ("RedSample", (uint)_random.Next(3)),
            ("Distort", Vector4Of(-0.5f, 0.5f)), ("Color", new Vector4(Vector(0, 2), Range(0.5f, 4)))));
        MaterialLayeredHeight Height() => new()
        {
            Tiling = Vector(-1, 3), Blend = Vector(0, 1), Scroll0 = Halves2(-1, 1), Scroll1 = Halves2(-1, 1), Scroll2 = Halves2(-1, 1), Extra0 = Range(0, 2)
        };
        if (kind == "Snow")
            Put(11, Filled3(Height()));
        else if (kind == "ReflectWater")
        {
            Put(11, new MaterialReflectWater
            {
                Color = Vector4Of(0, 1), Fresnel = new Vector4(Range(1, 6), Range(0, 0.3f), Range(0.3f, 1), Range(1, 40)),
                FresnelColor = new Vector4(Vector(0, 1), Range(0, 2)), Height = Height()
            });
        }
        else
        {
            Put(11, Filled<MaterialWater>(("Tint", new Vector4(Vector(0, 1), Chance(0.6) ? 1 : 0)), ("Scatter", new Vector4(Vector(0, 1), Range(0, 5))),
                ("Absorption", new Vector4(Vector(0, 2), 0))));
        }
        Put(13, Filled<MaterialLayerDetail>(("Channels3", new Vector4(Range(0, 1), Range(-1, 1), Range(-1, 1), Range(-1, 1)))));
        Put(14, Filled<MaterialLayerDetailExtra>());
        for (var i = 0; i < 5; i++)
        {
            var channel = _random.Next(4) + (Chance(0.3) ? 4 : 0) + (Chance(0.3) ? 8 : 0) + (Chance(0.3) ? 16 : 0);
            // The last is that of back faces, which many haven't
            Put(15 + i, Filled<MaterialDetailStackEntry>(("Weight", new Vector4(Range(0, 2), Range(-0.5f, 0.5f), Range(0.5f, 3), channel)),
                ("Textures", i == 4 && Chance(0.5) ? 0 : TwoTextures())));
        }

        // In place of the layers and what follows
        if (kind == "Customize")
        {
            var mode = (int)constants[14];
            var kinds = new uint[6].Select(_ => (uint)(_random.Next(2) | _random.Next(4) << 1 | _random.Next(3) << 3)).ToArray();
            var layout = kinds.Select((one, i) => one << i * 5).Aggregate(0u, (all, one) => all | one);
            Put(3, Filled<MaterialCustomize>(("Params", mode == 1 ? new Vector4(Range(0, 2), Range(1, 2) < 1.5f ? 1 : 2, _random.Next(2), 0) : Vector4Of(0, 2))));
            Put(4, Filled<MaterialCustomizeExtra>(("A", new Vector4(Vector(0, 1), Range(0.5f, 2))), ("B", mode == 1 ? new Vector4(Chance(0.3) ? -1 : Range(0, 1), 0, 0, 0) : Vector4Of(0, 1.5f)),
                ("C", Vector4Of(0.5f, 2))));
            Put(5, Filled<MaterialMakeup>(("Layout", layout), ("Count", (uint)_random.Next(7))));
        }
        else if (kind == "Paint")
        {
            Put(3, Filled<MaterialPaint>(("MaskCamoTex", TwoTextures()), ("BaseTex", TwoTextures()), ("Layer1Tex", TwoTextures()), ("Layer2Tex", TwoTextures()),
                ("Layer3Tex", TwoTextures()), ("Layer4Tex", TwoTextures()), ("Flags", (uint)_random.Next(8)), ("Kind1", (uint)_random.Next(7)),
                ("Kind2", (uint)_random.Next(7)), ("Kind3", (uint)_random.Next(7)), ("Kind4", (uint)_random.Next(7))));
        }
        else if (kind == "Laser")
        {
            Put(4, Filled<MaterialLaser>(("EdgeCoreTex", TwoTextures()), ("DistortFlowTex", TwoTextures()), ("MaskExtraTex", TwoTextures()),
                ("Flags", (uint)_random.Next(256)), ("Values1", Vector4Of(0.1f, 2)), ("Values2", new Vector4(Range(0.5f, 3), Range(0, 1), Range(3, 9), Range(0, 1))),
                ("Values3", new Vector4(Range(0.3f, 1), Range(0, 0.3f), Range(0, 1), Range(0, 2))), ("Values4", Vector4Of(0.5f, 2))));
        }
        return bytes;
    }

    private MaterialSnow Filled3(MaterialLayeredHeight height) => new()
    {
        Color = Vector4Of(0, 1), Surface = new Vector4(Range(0, 1), Range(0, 0.2f), Range(0, 0.5f), Range(1, 3)), Detail = Vector4Of(0, 2), Height = height
    };

    private MaterialDeform Deform(int deformer) => new()
    {
        Amplitude = Range(0.1f, 0.6f), Rate = deformer == 9 ? Range(0, 1) : Range(0.2f, 5), Extra0 = Range(0, 1), Extra1 = Range(0, 1),
        Direction = Vector4Of(-0.5f, 0.5f), VatPositionTex = Chance(0.15) ? 0 : (uint)_random.Next(4, TextureCount), VatNormalTex = deformer == 10 ? (uint)_random.Next(2) : Chance(0.15) ? 0 : (uint)_random.Next(4, TextureCount),
        Extra2 = Range(0, 1), Extra3 = Range(0, 1)
    };

    /// <summary>The variant, and the constants as a material of that kind has them</summary>
    private (string Variant, Dictionary<uint, object> Constants) Choose(string kind, int number)
    {
        var game = Games[number % Games.Length];
        var constants = new Dictionary<uint, object> { [0] = (int)game, [51] = Chance(0.3) };
        void Layers(int from = 2)
        {
            (constants[1], constants[2], constants[3]) = (Chance(0.7), Chance(0.7), Chance(0.7));
            constants[4] = _random.Next(from, 5);
        }
        var variant = OneOf("", "_blend", "_deform");
        switch (kind)
        {
            case "Plain":
                variant = OneOf("", "_blend");
                (constants[4], constants[15]) = (1, _random.Next(4));
                if (game == 3 && Chance(0.8))
                    (constants[16], constants[17]) = (_random.Next(1, 3), Range(0.5f, 1.5f));
                break;
            case "Layers":
                variant = OneOf("_blend", "_blendmask", "_blend_uv3", "_blendmask_uv3", "_deform_blend");
                Layers();
                constants[5] = variant == "_deform_blend";
                if (game == 3 && Chance(0.5))
                    (constants[16], constants[17]) = (_random.Next(1, 3), Range(0.5f, 1.5f));
                break;
            case "Recipe" or "Extended" or "Adjusted":
                variant = "_deform_blend";
                Layers();
                constants[7] = true;
                break;
            case "Detail" or "Stack":
                variant = OneOf("", "_blend", "_deform_blend");
                if (variant != "")
                    Layers();
                constants[8] = true;
                break;
            case "Magma":
                constants[9] = true;
                break;
            case "Unlit" or "Water" or "Fur" or "Snow" or "ReflectWater":
                constants[10] = kind switch { "Unlit" => 1, "Water" => 2, "Fur" => 3, "Snow" => 4, _ => 5 };
                if (kind == "Fur")
                    (variant, constants[4]) = ("_blend", 2);
                break;
            case "Laser":
                (variant, constants[10], constants[60]) = ("_deform", 6, 10);
                break;
            case "Customize":
                var mode = number % 9 + 1;
                variant = mode is 2 or 7 ? "_blend" : "";
                (constants[4], constants[14]) = (1, mode);
                break;
            case "Paint":
                (variant, constants[14]) = ("", 10);
                break;
            case "Deform":
                (variant, constants[60]) = (OneOf("_deform", "_deform_blend"), number % 9 + 1);
                break;
            case "Outline":
                (variant, constants[60]) = ("_deform_outline", number % 9 + 1);
                break;
        }
        constants[12] = kind == "Paint" || (game is 5 or 7 or 8 or 9 or 15 && Chance(0.7));
        constants[13] = Chance(0.1);
        var blending = Chance(0.5) ? 0 : _random.Next(1, 5);
        (constants[6], constants[11]) = (blending != 0, blending);
        return (variant, constants);
    }

    private SceneParam Params(int number, Vector3 eye, Matrix4x4 view, Matrix4x4 projection)
    {
        // Three metres across in half of the map, and depth from 0.3 to 0.7
        Matrix4x4 ToMap(float scale) => Matrix4x4.CreateFromYawPitchRoll(Range(-3, 3), Range(-3, 3), 0) * Matrix4x4.CreateScale(scale, scale, 0.1f) *
            Matrix4x4.CreateTranslation(0, 0, 0.5f);
        object scene = new SceneParam
        {
            Projection = projection, View = view, EyePosition = new Vector4(eye, 0), EnvMap = (uint)_random.Next(CubeCount), AmbientLightMult = Range(0.3f, 1.5f),
            DirectLightMult = Range(0.3f, 1.5f), IndirectLightMult = Range(0.3f, 1.5f), EmissiveMapMult = Range(0.3f, 1.5f), SceneBrightness = Range(0.5f, 1.5f),
            SelectionColor = Vector4Of(0, 1), OutlineColor = Vector4Of(0, 1), EnableDithering = Chance(0.6) ? 1u : 0, EnableTinting = Chance(0.6) ? 1u : 0,
            DitherOpacity = Range(0.3f, 0.9f), LightCount = Chance(0.6) ? 0 : (uint)_random.Next(1, 4), MaterialTime = Range(0, 20), WindPeriod = Range(1, 5),
            MaterialFeatures = Chance(0.7) ? 0xFFF : (uint)_random.Next(0x1000), Wind = new Vector4(Range(-1, 1), Range(-1, 1), Range(0, 5), Range(0, 5)),
            IrradianceVolumeStart = VolumeStart, IrradianceVolumeCount = Chance(0.4) ? 0 : (uint)_random.Next(1, VolumesInTable + 1),
            IrradianceVolumeExposure = Range(0.3f, 2), IrradianceVolumeFlags = (uint)_random.Next(2), MapLightingFlags = Chance(0.3) ? 0 : 1 | (uint)_random.Next(4) << 1,
            EnvMapScale = Vector4Of(0.3f, 1.5f), EnvMapSaturate = Range(0, 1), MapLightStart = LightStart, MapLightCount = Chance(0.4) ? 0 : (uint)_random.Next(1, LightCount + 1),
            LightmapStart = LightmapStart, LightingDebugView = Chance(0.8) ? 0 : (uint)_random.Next(1, 6),
            ShadowMatrix0 = ToMap(0.3f), ShadowMatrix1 = ToMap(0.25f), ShadowMatrix2 = ToMap(0.2f), ShadowMatrix3 = ToMap(0.15f),
            ShadowSplits = new Vector4(Range(1, 2.5f), Range(2.5f, 3), Range(3, 3.5f), Range(3.5f, 9)), ShadowTexelSizes = Vector4Of(0.05f, 0.4f),
            ShadowDepthScales = Vector4Of(0.05f, 0.2f), ShadowTexture = Chance(0.5) ? 0 : ShadowMap, ShadowCascadeCount = (uint)_random.Next(1, 5),
            ShadowFadeStart = Range(2, 4), ShadowFadeEnd = Range(4, 6), ShadowDepthBias = Range(0, 0.1f), ShadowSlopeBias = Range(0, 0.1f),
            ShadowCascadeFade = Range(0, 0.3f), ShadowStrength = Range(0.5f, 1), ShadowMapSize = ShadowSize,
            WetAlbedo = Chance(0.7) ? Vector4.Zero : Vector4Of(0, 1), WetShininess = Chance(0.7) ? Vector4.Zero : Vector4Of(0, 1),
            FogVolumeTexture = Chance(0.5) ? 0u : VolumeCount - 1, FogNear = 0.1f, FogLogRatio = MathF.Log(Range(30, 60)), FogSlices = VolumeSize,
            FogRange = new Vector4(Range(2, 5), Chance(0.4) ? 0 : Range(5, 9), Size, Size), FogDensity = Vector4Of(0, 0.5f), FogExtinction = Vector4Of(0, 0.5f),
            FogSky = Vector4Of(0, 1), FogDirect = Vector4Of(0, 1), FogOpposite = Vector4Of(0, 1), FogSun = Vector4Of(-1, 1), RainMatrix = ToMap(0.3f),
            RainTexture = Chance(0.5) ? 0 : RainMap, RainMapSize = ShadowSize, RainTexelSize = Range(0.05f, 0.4f), RainDepthScale = Range(0.05f, 0.2f),
            SceneDepthTexture = Chance(0.3) ? 0 : SceneDepth, CameraClip = new Vector4(Chance(0.1) ? 3 : 0, 0, 0, 0), WireframeColor = Vector4Of(0.2f, 1),
            WireframeParams = new Vector4(Range(1, 3), number % 2, 0, 0)
        };
        return (SceneParam)scene;
    }

    private SceneLightingData Lighting()
    {
        MapDirectionalLightData Sun() => new()
        {
            Direction = Chance(0.05) ? Vector4.Zero : new Vector4(Direction(), 0), Color = new Vector4(Vector(0, 1), Range(0, 3)),
            SpecColor = Chance(0.1) ? Vector4.Zero : new Vector4(Vector(0, 1), Range(0, 3))
        };
        uint Cube() => Chance(0.2) ? SceneLightingData.NoTexture : (uint)_random.Next(1, CubeCount);
        return new SceneLightingData
        {
            Sun = Sun(), HemiUp = Vector4Of(0, 1), HemiDown = Vector4Of(0, 1), ModelLight0 = Sun(), ModelLight1 = Sun(), ModelLight2 = Sun(), ModelLight3 = default,
            ModelHemiUp = Vector4Of(0, 1), ModelHemiDown = Vector4Of(0, 1), EnvDiffuseScale = new Vector4(Vector(0, 1), Chance(0.8) ? 1 : 0),
            EnvSpecularScale = Vector4Of(0, 1), EnvDiffuseTexture = Cube(), EnvSpecular0 = Cube(), EnvSpecular1 = Cube(), EnvSpecular2 = Cube(), EnvSpecular3 = Cube()
        };
    }

    /// <summary>Two triangles that cover most of the view, each turned its own way. Those of a wireframe have to end inside it: the lines of
    /// clipped triangles are up to the driver.</summary>
    private byte[] Vertices(VertexLayoutDescription layout, float scale)
    {
        Vector2[] corners = [new(-1.6f, -1.6f), new(1.6f, -1.6f), new(-1.6f, 1.6f), new(1.6f, 1.6f), new(-1.6f, 1.6f), new(1.6f, -1.6f)];
        var vertices = new MemoryStream();
        for (var i = 0; i < VertexCount; i++)
        {
            // One is seen from the front, the other from the back
            var corner = corners[i < 3 ? i : 8 - i];
            var (normal, tangent) = (Direction(), Direction());
            sbyte[] Packed(Vector3 v) => [(sbyte)(v.X * 127), (sbyte)(v.Y * 127), (sbyte)(v.Z * 127), (sbyte)_random.Next(BoneCount)];
            vertices.Write(Raw((new Vector3(corner, 0) + Vector(-0.3f, 0.3f)) * scale));
            vertices.Write(Raw((short)_random.Next(-3000, 3000), (short)_random.Next(-3000, 3000)));
            vertices.Write(Raw(Packed(normal)));
            vertices.Write(Raw(Packed(Vector3.Normalize(Vector3.Cross(normal, tangent)))));
            vertices.Write(Raw(Packed(tangent)));
            vertices.Write(Bytes(4));
            var left = (int)(layout.Stride * (i + 1) - vertices.Length);
            if (left == 20)
            {
                vertices.Write(Raw((short)_random.Next(-3000, 3000), (short)_random.Next(-3000, 3000)));
                vertices.Write(Bytes(8));
                vertices.Write(Halves(4, 0, 2));
            }
            else
            {
                for (; left > 0; left -= 2)
                    vertices.Write(Raw((short)_random.Next(-3000, 3000)));
            }
        }
        return vertices.ToArray();
    }

    private object Draw(string kind, int number, Stream data)
    {
        var (variant, constants) = Choose(kind, number);
        var isOutline = kind == "Outline";
        var look = isOutline ? "" : OneOf("", "", "", "", "_selected", "_focus", "_wire", number % 2 == 0 ? "_selected_wire" : "_focus_wire");
        var isDeformed = variant.StartsWith("_deform");
        var layout = isDeformed ? FlverLayoutDeform.Layout : variant.EndsWith("_uv3") ? FlverLayoutUV3.Layout : variant == "" ? FlverLayout.Layout : FlverLayoutUV2.Layout;
        var skin = isDeformed ? 0u : (uint)OneOf(0, 0, 1, 2);
        constants[50] = skin == 1;
        constants[97] = Chance(0.7);

        var record = Record(kind, (uint)(int)constants[0], constants, isDeformed);
        byte[] materials = [.. record, .. _tables[record.Length..]];
        var eye = new Vector3(Range(-0.7f, 0.7f), Range(-0.7f, 0.7f), 3);
        var projection = Matrix4x4.CreatePerspectiveFieldOfView(0.8f, 1, 0.1f, 20) * new Matrix4x4(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, -1, 0, 0, 0, 1, 1);
        var scene = Params(number, eye, Matrix4x4.CreateLookAt(eye, Vector3.Zero, Vector3.UnitY), projection);
        var parameters = Raw(scene);
        for (var i = 0; i < 3; i++)
            Raw(Light().Light).CopyTo(parameters, (int)Marshal.OffsetOf<SceneParam>("Lights") + i * Marshal.SizeOf<SceneLightData>());
        var lighting = Raw(Lighting(), Lighting(), Lighting());

        var bones = new MemoryStream();
        for (var i = 0; i < BoneCount; i++)
            bones.Write(Raw(Matrix4x4.CreateRotationY(Range(-0.3f, 0.3f)) * Matrix4x4.CreateTranslation(Vector(-0.3f, 0.3f))));
        for (var i = 0; i < VertexCount; i++)
        {
            bones.Write(Raw((ushort)_random.Next(BoneCount), (ushort)_random.Next(BoneCount), (ushort)_random.Next(BoneCount), (ushort)_random.Next(BoneCount)));
            var weight = (byte)_random.Next(256);
            bones.Write([weight, (byte)(255 - weight), 0, 0, 0, 0, 0, 0]);
        }
        var lightmap = OneOf(0u, 0u, 1u, 2u, InstanceData.MissingLightmap);
        var tint = Chance(0.7) ? (0, 0) : InstanceData.PackTint(Vector4Of(0.2f, 1.2f));
        var instance = new InstanceData
        {
            WorldMatrix = Matrix4x4.CreateFromYawPitchRoll(Range(-0.5f, 0.5f), Range(-0.5f, 0.5f), Range(-3, 3)) * Matrix4x4.CreateTranslation(Vector(-0.1f, 0.1f)),
            MaterialID = Chance(0.2) ? 0x8000_0000 : 0, EntityID = (uint)_random.Next(1 << 30), LightingSet = (uint)_random.Next(3),
            Fade = Chance(0.7) ? 0 : BitConverter.SingleToUInt32Bits(Range(0, 1)), TintRG = tint.Item1, TintBA = tint.Item2,
            SkinReference = skin switch { 1 => 1, 2 => 0x8000_0000 | BoneCount * 4, _ => lightmap == 0 ? 0 : InstanceData.LightmapFlag | lightmap }
        };
        var vertices = Vertices(layout, look.EndsWith("_wire") ? 0.35f : 1);

        using var vertexBuffer = Buffer(vertices, VkBufferUsageFlags.VertexBuffer);
        using var instances = Buffer(Raw(instance), VkBufferUsageFlags.StorageBuffer);
        using var materialBuffer = Buffer(materials, VkBufferUsageFlags.StorageBuffer);
        using var boneBuffer = Buffer(bones.ToArray(), VkBufferUsageFlags.StorageBuffer);
        using var lightingBuffer = Buffer(lighting, VkBufferUsageFlags.StorageBuffer);
        var shader = $"FlverShader{variant}{look}";

        var pipelines = new Dictionary<uint, Pipeline>();
        Pipeline MakePipeline(uint pass, Framebuffer framebuffer)
        {
            var names = new List<VkShaderStageFlags> { VkShaderStageFlags.Vertex, VkShaderStageFlags.Fragment };
            if (shader.EndsWith("_wire"))
                names.Insert(1, VkShaderStageFlags.Geometry);
            var stages = names.Select(stage => _factory.CreateShader(new ShaderDescription(stage, ShaderHelper.LoadBytecode($"FlverShader/{shader}", stage), "main"))).ToArray();
            var all = constants.Select(Constant).ToList();
            if (pass != 0)
                all.Add(new SpecializationConstant(pass, true));
            var blend = new BlendStateDescription(RgbaFloat.Black, Enumerable.Repeat(BlendAttachmentDescription.OverrideBlend, isOutline ? 1 : TargetCount).ToArray());
            return _factory.CreateGraphicsPipeline(new GraphicsPipelineDescription(blend, DepthStencilStateDescription.DepthOnlyGreaterEqual,
                new RasterizerStateDescription(isOutline ? VkCullModeFlags.Front : VkCullModeFlags.None, VkPolygonMode.Fill, VkFrontFace.CounterClockwise, true, false),
                VkPrimitiveTopology.TriangleList, new ShaderSetDescription([layout], stages, all.ToArray()), _layouts, framebuffer.OutputDescription));
        }

        // What is at the cursor, or nothing. The buffer has the depth and then the entity.
        uint[] Render(Vector2? cursor, uint pass)
        {
            var bytes = parameters.ToArray();
            if (cursor is { } at)
                Raw((int)at.X, (int)at.Y).CopyTo(bytes, (int)Marshal.OffsetOf<SceneParam>("CursorPosition"));
            using var view = Buffer(bytes, VkBufferUsageFlags.UniformBuffer);
            using var picked = Buffer(Raw<uint>(0, 0, uint.MaxValue, 0), VkBufferUsageFlags.StorageBuffer | VkBufferUsageFlags.TransferSrc);
            using var readBack = _factory.CreateBuffer(new BufferDescription(16, VkBufferUsageFlags.TransferDst, VmaMemoryUsage.Auto, VmaAllocationCreateFlags.Mapped));

            var framebuffer = isOutline ? _outlineTarget : _target;
            if (!pipelines.TryGetValue(pass, out var pipeline))
                pipelines[pass] = pipeline = MakePipeline(pass, framebuffer);

            var commands = _factory.CreateCommandList(QueueType.Graphics);
            commands.SetFramebuffer(framebuffer);
            for (var i = 0u; i < (isOutline ? 1 : TargetCount); i++)
                commands.ClearColorTarget(i, new RgbaFloat(0.25f, 0.25f, 0.25f, 0.25f));
            commands.ClearDepthStencil(0);
            commands.SetPipeline(pipeline);
            commands.SetVertexBuffer(0, vertexBuffer);
            commands.SetGraphicsResourceSet(0, _factory.CreateResourceSet(new ResourceSetDescription(_layouts[0], view, lightingBuffer)));
            commands.SetGraphicsResourceSet(2, _textures);
            commands.SetGraphicsResourceSet(3, _cubesAndVolumes);
            commands.SetGraphicsResourceSet(5, SamplerSet.SamplersSet);
            foreach (var (slot, buffer) in new[] { (1u, instances), (4u, materialBuffer), (6u, picked), (7u, boneBuffer) })
                commands.SetGraphicsResourceSet(slot, _factory.CreateResourceSet(new ResourceSetDescription(_layouts[slot], buffer)));
            commands.Draw(VertexCount);
            _device.SubmitCommands(commands);
            _device.WaitForIdle();
            var copy = _factory.CreateCommandList(QueueType.Graphics);
            copy.CopyBuffer(picked, 0, readBack, 0, 16);
            _device.SubmitCommands(copy);
            _device.WaitForIdle();
            var mapped = _device.Map<uint>(readBack, MapMode.Read);
            uint[] found = [mapped[2], mapped[0]];
            _device.Unmap(readBack);
            return found;
        }

        data.Write(PortedParams(scene, parameters));
        data.Write(lighting);
        data.Write(record);
        data.Write(vertices);
        data.Write(Raw(instance));
        data.Write(bones.ToArray());
        Render(null, 0);
        for (var i = 0; i < (isOutline ? 1 : TargetCount); i++)
            data.Write(Picture(_colors[i]));

        var picks = new List<object>();
        string kept = null;
        if (!isOutline && !look.EndsWith("_wire") && number % 3 == 0)
        {
            for (var i = 0; i < 6; i++)
            {
                var cursor = new Vector2(_random.Next((int)Size), _random.Next((int)Size));
                var found = Render(cursor, 99);
                picks.Add(new { X = (int)cursor.X, Y = (int)cursor.Y, Entity = found[0], Depth = BitConverter.UInt32BitsToSingle(found[1]) });
            }
            Render(null, 98);
            // It writes black
            var picture = MemoryMarshal.Cast<byte, Half>(Picture(_colors[0])).ToArray();
            kept = string.Concat(Enumerable.Range(0, (int)(Size * Size)).Select(pixel => picture[pixel * 4] == Half.Zero ? '1' : '0'));
        }
        foreach (var pipeline in pipelines.Values)
            pipeline.Dispose();
        return new
        {
            Kind = kind, Shader = shader, Constants = constants.Select(pair => new[] { pair.Key, Convert.ToDouble(pair.Value) }), Stride = layout.Stride, Picks = picks, Kept = kept
        };
    }

    private static SpecializationConstant Constant(KeyValuePair<uint, object> pair) => pair.Value switch
    {
        bool value => new SpecializationConstant(pair.Key, value),
        int value => new SpecializationConstant(pair.Key, value),
        _ => new SpecializationConstant(pair.Key, (float)pair.Value)
    };

    private static byte[] PortedParams(SceneParam scene, byte[] bytes)
    {
        bytes = bytes.ToArray();
        void Switch(string name, uint value) => Raw(value == 0 ? 0u : 1).CopyTo(bytes, (int)Marshal.OffsetOf<SceneParam>(name));
        Switch("ShadowTexture", scene.ShadowTexture);
        Switch("RainTexture", scene.RainTexture);
        Switch("FogVolumeTexture", scene.FogVolumeTexture);
        Switch("SceneDepthTexture", scene.SceneDepthTexture);
        var cursor = (int)Marshal.OffsetOf<SceneParam>("CursorPosition");
        return [.. bytes[..cursor], .. bytes[(cursor + 16)..]];
    }

    private DeviceBuffer Buffer(byte[] bytes, VkBufferUsageFlags usage)
    {
        var buffer = _factory.CreateBuffer(new BufferDescription((uint)bytes.Length, usage | VkBufferUsageFlags.TransferDst, VmaMemoryUsage.Auto, 0));
        _device.UpdateBuffer(buffer, 0, bytes);
        return buffer;
    }

    private byte[] Picture(Texture texture)
    {
        var copy = _factory.CreateCommandList(QueueType.Graphics);
        copy.CopyTexture(texture, _staging);
        _device.SubmitCommands(copy);
        _device.WaitForIdle();
        const int row = (int)Size * 8;
        var picture = new byte[Size * row];
        var mapped = _device.Map(_staging, MapMode.Read);
        for (var y = 0; y < Size; y++)
            Marshal.Copy(mapped.Data + y * (int)mapped.RowPitch, picture, y * row, row);
        _device.Unmap(_staging);
        return picture;
    }
}
