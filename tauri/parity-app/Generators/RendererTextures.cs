using System.Buffers.Binary;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Text;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Renderer;
using Veldrid;
using Vortice.Vulkan;

namespace Smithbox.Parity.RendererTexturesFixtures;

/// <summary>
/// What TextureResource puts on the graphics card for textures of every platform: its loader and its upload task run as
/// in the application, on a Vulkan device without a window (a software one will do), and the images are read back. A line
/// is what the texture is made from and, after the bar, what became of it. The test makes the same data from the same
/// numbers, so only hashes of the images are kept.
/// </summary>
public sealed class RendererTextures : IFixtureGenerator
{
    public string Crate => "sb-render";

    /// <summary>A texture. The fields from Flags on are those of the DDS file of a PC texture.</summary>
    private sealed record Case(TPF.TPFPlatform Platform, int Length)
    {
        public byte Format;
        public TPF.TexType Type;
        public int Width = 64;
        public int Height = 64;
        public int Count;
        public int Mips = 1;
        public int Dxgi;
        public DDS.DDPF Flags = DDS.DDPF.FOURCC;
        public string FourCC = "";
        public int Bits;
        public uint Red;
        public uint Alpha;
        public DDS.DDSCAPS2 Caps2;
        public DDS.DIMENSION Dimension = DDS.DIMENSION.TEXTURE2D;
        public string Name = "texture";
        /// <summary>Whether a project is open with some other editor in front, for which sizes are checked</summary>
        public bool Checked;
    }

    private static readonly string Natives =
        Path.Join(AppContext.BaseDirectory, "runtimes", RuntimeInformation.RuntimeIdentifier, "native");

    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Static | BindingFlags.Instance;

    private readonly byte[] _data = Noise(1, 0x100000);

    private readonly List<string> _lines = [];

    private readonly ErrorCounter _errors = new();

    private readonly ProjectEntry _project = Blank<ProjectEntry>();

    private Queue<Action<GraphicsDevice, CommandList>> _uploads;

    private static T Blank<T>() => (T)RuntimeHelpers.GetUninitializedObject(typeof(T));

    public void Generate(Fixtures fixtures)
    {
        // An earlier build of the application (-p:AppBinaries) brings its libraries, but doesn't say where they are
        AssemblyLoadContext.Default.ResolvingUnmanagedDll += (_, name) =>
            NativeLibrary.TryLoad(Path.Join(Natives, $"lib{name}.so"), out var library) ? library : 0;

        CFG.Current = new CFG();
        // Texts are only for the log
        Startup.Current = new Startup { SetProgramLanguage = true, Program_Language = "Test Language" };
        StudioCore.Smithbox.SbLoggerFactory = LoggerFactory.Create(builder => builder.AddProvider(_errors));
        StudioCore.Smithbox.Orchestrator = Blank<ProjectOrchestrator>();
        typeof(ProjectEntry).GetField("Handler", Hidden).SetValue(_project, Blank<ProjectEditorHandler>());

        // What SceneRenderer.Initialize makes and the textures need
        SceneRenderer.Device = GraphicsDevice.CreateVulkan(new GraphicsDeviceOptions(false));
        typeof(SceneRenderer).GetField("_acceptsWork", Hidden).SetValue(null, true);
        _uploads = (Queue<Action<GraphicsDevice, CommandList>>)typeof(SceneRenderer)
            .GetField("LowPriorityBackgroundUploadQueueBackfill", Hidden).GetValue(null);
        var cubes = new TexturePool(SceneRenderer.Device, "globalCubeTextures", 4096, "globalVolumeTextures", 4096);
        void Pool(string name, TexturePool pool) => typeof(SceneRenderer).GetProperty(name).SetValue(null, pool);
        Pool("GlobalTexturePool", new TexturePool(SceneRenderer.Device, "globalTextures", 4096));
        Pool("GlobalCubeTexturePool", cubes);
        Pool("GlobalVolumeTexturePool", cubes.Secondary);

        PC();
        PS3();
        PS4();
        Switch2();
        Add(new(TPF.TPFPlatform.Xbox360, 0x4000) { Dxgi = 71 });
        Add(new(TPF.TPFPlatform.Xbone, 0x4000) { Dxgi = 71 });
        Add(new(TPF.TPFPlatform.PS5, 0x4000) { Dxgi = 71 });

        fixtures.Bytes("textures/tpf.txt", Encoding.ASCII.GetBytes(string.Join('\n', _lines)));
    }

    private void PC()
    {
        Case File(string fourCC, int length = 0x10000) => new(TPF.TPFPlatform.PC, length) { FourCC = fourCC };
        Case Dx10(int dxgi, int length = 0x10000) => File("DX10", length) with { Dxgi = dxgi };

        string[] fourCCs = ["DXT1", "DXT2", "DXT3", "DXT4", "DXT5", "ATI1", "BC4U", "BC4S", "ATI2", "BC5U", "q\0\0\0", "t\0\0\0", ""];
        foreach (var fourCC in fourCCs)
        {
            Add(File(fourCC) with { Mips = 7 });
            foreach (byte format in new byte[] { 38, 108 })
                Add(File(fourCC) with { Format = format });
        }
        for (var dxgi = 0; dxgi < 116; dxgi++)
            Add(Dx10(dxgi) with { Mips = 3 });
        foreach (var dxgi in new[] { 71, 72, 97, 98, 99 })
        foreach (byte format in new byte[] { 38, 108 })
            Add(Dx10(dxgi) with { Format = format });

        // Uncompressed files, and the names that make them linear
        uint[] masks = [0x00FF0000, 0x000000FF, 0];
        foreach (var flags in new[] { DDS.DDPF.RGB, DDS.DDPF.RGB | DDS.DDPF.ALPHAPIXELS, DDS.DDPF.ALPHAPIXELS, DDS.DDPF.RGB | DDS.DDPF.FOURCC })
        foreach (var bits in new[] { 32, 24, 16 })
        foreach (var red in masks)
        foreach (var alpha in new[] { 0xFF000000, 0u })
            Add(File("DXT5") with { Flags = flags, Bits = bits, Red = red, Alpha = alpha, Width = 20, Height = 12, Mips = 3 });
        foreach (var name in new[] { "a_vat", "a_VAN", "a_vat_n", "_van", "vat", "" })
        foreach (var red in masks)
            Add(File("") with { Flags = DDS.DDPF.RGB, Bits = 32, Red = red, Name = name });

        // Sizes that aren't whole blocks or powers of two, with and without the rule against them
        (int, int)[] sizes =
        [
            (1, 1), (2, 2), (3, 5), (5, 5), (6, 64), (64, 6), (9, 9), (10, 10), (17, 33), (60, 100), (62, 100), (100, 62), (1, 64),
            (256, 2), (140, 105), (280, 210), (12, 12)
        ];
        foreach (var (width, height) in sizes)
        foreach (var name in new[] { "texture", "menu_compass", "Compass", "a_van" })
        foreach (var isChecked in new[] { false, true })
        {
            if (name != "texture" && !isChecked)
                continue;
            Add(File("DXT5", 0x40000) with { Width = width, Height = height, Mips = 9, Name = name, Checked = isChecked });
            Add(File("", 0x40000) with
            {
                Width = width, Height = height, Mips = 9, Name = name, Checked = isChecked, Flags = DDS.DDPF.RGB, Bits = 32, Red = 255
            });
        }

        // More levels than there are, none, and files that end early
        foreach (var fourCC in new[] { "DXT1", "ATI2", "q\0\0\0" })
        foreach (var mips in new[] { 0, -1, 1, 5, 7, 8, 40 })
        foreach (var length in new[] { 0x10000, 0x800, 0x7FF, 0x1000, 0xAA8, 0x1555, 0x5554, 0x5558, 0 })
            Add(File(fourCC, length) with { Mips = mips });

        // Cubes and volumes, by either header
        foreach (var fourCC in new[] { "DXT1", "DX10" })
        foreach (var caps2 in new[] { DDS.CUBEMAP_ALLFACES, DDS.DDSCAPS2.VOLUME, DDS.CUBEMAP_ALLFACES | DDS.DDSCAPS2.VOLUME })
        foreach (var count in new[] { 0, 1, 5, 16 })
        foreach (var length in new[] { 0x10000, 0x5000, 0x4000, 0x3000, 0xC00, 0x800 })
            Add(File(fourCC, length) with { Dxgi = 98, Caps2 = caps2, Width = 32, Height = 32, Count = count, Mips = 6 });
        foreach (var dxgi in new[] { 10, 71, 95, 98, 28 })
        {
            Add(Dx10(dxgi) with { Dimension = DDS.DIMENSION.TEXTURE3D, Width = 20, Height = 12, Count = 7, Mips = 4, Checked = true });
            Add(Dx10(dxgi) with { Dimension = DDS.DIMENSION.TEXTURE3D, Width = 8, Height = 8, Count = 32, Mips = 0 });
            Add(Dx10(dxgi) with { Caps2 = DDS.CUBEMAP_ALLFACES, Mips = 7, Length = 0x20000 });
        }
        // Volumes can have any size
        foreach (var dxgi in new[] { 71, 98 })
            Add(Dx10(dxgi) with { Dimension = DDS.DIMENSION.TEXTURE3D, Width = 10, Height = 6, Count = 4, Mips = 2, Checked = true });
    }

    private void PS3()
    {
        byte[] formats = [0, 1, 3, 5, 6, 8, 9, 10, 16, 22, 23, 24, 25, 26, 29, 33, 108];
        foreach (var format in formats)
        foreach (var (width, height) in new[] { (64, 64), (32, 128), (16, 16), (40, 24), (2, 2) })
        {
            var dxgi = (int)Headerizer.textureFormatMap[format];
            var texture = new Case(TPF.TPFPlatform.PS3, 0x20000) { Format = format, Dxgi = dxgi, Width = width, Height = height };
            Add(texture with { Mips = 3 });
            Add(texture with { Mips = 0 });
            if (width == height)
                Add(texture with { Mips = 2, Type = TPF.TexType.Cubemap });
        }
        foreach (byte format in new byte[] { 1, 10 })
            Add(new(TPF.TPFPlatform.PS3, 0x20000) { Format = format, Dxgi = 28, Type = TPF.TexType.Volume, Count = 4, Width = 16, Height = 16 });
        Add(new(TPF.TPFPlatform.PS3, 0x100) { Format = 1, Dxgi = 71 });
        AddChecked(new(TPF.TPFPlatform.PS3, 0x20000) { Format = 1, Dxgi = 71 });
        AddChecked(new(TPF.TPFPlatform.PS3, 0x20000) { Format = 10, Dxgi = 28 });
    }

    private void PS4()
    {
        Case Tiles(byte format, int dxgi, int length = 0x100000) =>
            new(TPF.TPFPlatform.PS4, length) { Format = format, Dxgi = dxgi };

        (byte, int)[] formats =
        [
            (0, 71), (1, 72), (5, 77), (5, 78), (22, 10), (25, 71), (100, 95), (102, 98), (103, 80), (104, 83), (105, 28), (105, 29),
            (106, 99), (107, 98), (108, 71), (109, 71), (110, 77), (24, 80), (33, 77), (112, 99), (113, 95)
        ];
        (int, int)[] sizes =
        [
            (32, 32), (64, 64), (128, 32), (32, 128), (256, 256), (16, 16), (4, 4), (1, 1), (60, 100), (62, 101), (168, 169), (256, 4), (100, 40)
        ];
        foreach (var (format, dxgi) in formats)
        {
            foreach (var (width, height) in sizes)
            {
                // Of uncompressed ones the C# fills only a part, so what it shows changes from run to run
                if (format != 105 || width == 16 || width % 32 != 0 || height % 32 != 0)
                    Add(Tiles(format, dxgi) with { Width = width, Height = height, Mips = 1 });
                Add(Tiles(format, dxgi) with { Width = width, Height = height, Mips = 0 });
            }
            // Not with more levels: the renderer takes all levels of a face to come first, but Headerizer.cs, which also
            // writes such files, puts a level of all faces first
            if (format != 105)
                Add(Tiles(format, dxgi) with { Type = TPF.TexType.Cubemap });
            // Lookup tables of the color grading, the only uncompressed textures the C# reads right
            Add(Tiles(format, dxgi) with { Width = 16, Height = 256 });
        }
        // The first of several images. With a volume the C# has it in the table of volumes, which can't hold it.
        Add(Tiles(0, 71) with { Type = TPF.TexType.Volume, Count = 4 });
        Add(Tiles(0, 71) with { Type = TPF.TexType.TextureArray, Count = 4 });
        Add(Tiles(38, 98));
        Add(Tiles(102, 98) with { Dxgi = 0 });

        // Every length a texture can have by either layout, and one byte less
        foreach (var (width, height, mips) in new[] { (168, 169, 0), (100, 40, 0), (256, 100, 3), (64, 64, 4), (680, 677, 0), (64, 64, 1), (200, 200, 1) })
        foreach (var layers in new[] { 1, 6 })
        {
            if (layers == 6 && mips != 1)
                continue;
            foreach (var pow2 in new[] { false, true })
            foreach (var missing in new[] { 0, 1 })
            {
                var length = Chain((width + 3) & ~3, (height + 3) & ~3, mips, pow2) * layers - missing;
                var type = layers == 6 ? TPF.TexType.Cubemap : TPF.TexType.Texture;
                if (length <= _data.Length)
                    Add(Tiles(0, 71, length) with { Width = width, Height = height, Mips = mips, Type = type, Checked = true });
            }
        }
    }

    /// <summary>The length of a chain of BC1 levels in tiles of 32 pixels, or padded to powers of two.</summary>
    private static int Chain(int width, int height, int mips, bool pow2)
    {
        int Padded(int side) => pow2 ? Math.Max(32, (int)System.Numerics.BitOperations.RoundUpToPowerOf2((uint)side)) : (side + 31) & ~31;
        var length = 0;
        for (var level = 0; level < (mips == 0 ? 1 + (int)Math.Log2(Math.Max(width, height)) : mips); level++)
            length += Padded(Math.Max(1, width >> level)) * Padded(Math.Max(1, height >> level)) / 2;
        return length;
    }

    private void Switch2()
    {
        foreach (var dxgi in new[] { 71, 72, 77, 80, 83, 95, 98, 99, 28, 29, 10, 134, 135, 151 })
        {
            var texture = new Case(TPF.TPFPlatform.NintendoSwitch2, 0x40000) { Format = 102, Dxgi = dxgi };
            Add(texture with { Mips = 4 });
            Add(texture with { Width = 60, Height = 28, Mips = 2, Checked = true });
            Add(texture with { Type = TPF.TexType.Cubemap, Mips = 2 });
            Add(texture with { Format = 38 });
        }
        Add(new(TPF.TPFPlatform.NintendoSwitch2, 0x40000) { Dxgi = 71, Type = TPF.TexType.Volume, Count = 4, Width = 16, Height = 16 });
        AddChecked(new(TPF.TPFPlatform.NintendoSwitch2, 0x40000) { Format = 102, Dxgi = 71 });
    }

    /// <summary>In sizes that aren't whole blocks, with and without the rule against them.</summary>
    private void AddChecked(Case texture)
    {
        foreach (var (width, height) in new[] { (62, 100), (10, 10) })
        foreach (var isChecked in new[] { false, true })
            Add(texture with { Width = width, Height = height, Checked = isChecked });
    }

    private void Add(Case texture)
    {
        ((ProjectOrchestrator)StudioCore.Smithbox.Orchestrator).SelectedProject = texture.Checked ? _project : null;
        var data = _data[..texture.Length];
        var tpf = new TPF.Texture(texture.Platform)
        {
            Name = texture.Name, Format = texture.Format, Type = texture.Type, Mipmaps = (byte)texture.Mips,
            Bytes = texture.Platform == TPF.TPFPlatform.PC ? File(texture, data) : data,
            Header = new()
            {
                Width = (short)texture.Width, Height = (short)texture.Height, TextureCount = texture.Count, DXGIFormat = texture.Dxgi
            }
        };

        string result;
        _errors.Count = 0;
        using var resource = new TextureResource(new TPF { Platform = texture.Platform, Textures = { tpf } }, 0);
        try
        {
            resource.LoadVulkanTexture(AccessLevel.AccessGPUOptimizedOnly);
            result = Upload() && resource.GPUTexture.Resident ? Read(resource) : _errors.Count == 0 ? "silent" : "logged";
        }
        catch (Exception e)
        {
            // The renderer logs what fails in an upload task, and the texture stays out
            if (e is NullReferenceException)
                throw;
            result = "error";
        }

        _lines.Add(string.Join(' ',
            texture.Platform, texture.Format, (int)texture.Type, texture.Width, texture.Height, texture.Count, texture.Mips, texture.Dxgi,
            (uint)texture.Flags, Convert.ToHexString(Encoding.ASCII.GetBytes(texture.FourCC.PadRight(4, '\0'))), texture.Bits, texture.Red,
            texture.Alpha, (uint)texture.Caps2, (int)texture.Dimension, texture.Name.Length == 0 ? "-" : texture.Name, texture.Checked ? 1 : 0,
            texture.Length, "|", result));
    }

    /// <summary>Whether a texture was left out without a word depends on it.</summary>
    private sealed class ErrorCounter : ILoggerProvider, ILogger
    {
        public int Count;

        public ILogger CreateLogger(string name) => this;

        public IDisposable BeginScope<T>(T state) => null;

        public bool IsEnabled(LogLevel level) => true;

        public void Log<T>(LogLevel level, EventId id, T state, Exception exception, Func<T, Exception, string> format)
        {
            if (level >= LogLevel.Error)
                Count++;
        }

        public void Dispose()
        {
        }
    }

    private static byte[] File(Case texture, byte[] data)
    {
        var dds = new DDS
        {
            dwWidth = texture.Width, dwHeight = texture.Height, dwDepth = texture.Count, dwMipMapCount = texture.Mips, dwCaps2 = texture.Caps2
        };
        dds.ddspf.dwFlags = texture.Flags;
        dds.ddspf.dwFourCC = texture.FourCC;
        dds.ddspf.dwRGBBitCount = texture.Bits;
        dds.ddspf.dwRBitMask = texture.Red;
        dds.ddspf.dwABitMask = texture.Alpha;
        if (texture.FourCC == "DX10")
            dds.header10 = new() { dxgiFormat = (DDS.DXGI_FORMAT)texture.Dxgi, resourceDimension = texture.Dimension };
        return dds.Write(data);
    }

    /// <summary>Runs the upload task as SceneRenderer does. Returns whether there was one.</summary>
    private bool Upload()
    {
        var wasQueued = _uploads.TryDequeue(out var upload);
        if (wasQueued)
            Submit(commands => upload(SceneRenderer.Device, commands));
        return wasQueued;
    }

    private static void Submit(Action<CommandList> record)
    {
        var commands = SceneRenderer.Factory.CreateCommandList(QueueType.Graphics);
        try
        {
            record(commands);
        }
        finally
        {
            SceneRenderer.Device.SubmitCommands(commands);
            SceneRenderer.Device.WaitForIdle();
            SceneRenderer.Device.NextFrame();
        }
    }

    /// <summary>What became of the texture, then a hash for each level, of all its layers one after another.</summary>
    private static string Read(TextureResource resource)
    {
        var handle = resource.GPUTexture;
        var image = (Texture)typeof(TexturePool.TextureHandle).GetField("_texture", Hidden).GetValue(handle);
        var isCube = image.CreateFlags.HasFlag(VkImageCreateFlags.CubeCompatible);
        var pool = handle.Pool == SceneRenderer.GlobalTexturePool ? "2D" : handle.Pool == SceneRenderer.GlobalCubeTexturePool ? "Cube" : "Volume";
        var kind = isCube ? "Cube" : image.Type == VkImageType.Image3D ? "Volume" : "2D";
        var result = $"{pool} {kind} {image.Width} {image.Height} {image.Depth} {image.Format} {(resource.LegacySrgbBc1 ? 1 : 0)}";
        for (uint level = 0; level < image.MipLevels; level++)
            result += $" {Hash(ReadLevel(image, level, isCube ? 6u : 1)):x8}";
        return result;
    }

    /// <summary>One level at a time: with more, Veldrid gets the layers wrong.</summary>
    private static byte[] ReadLevel(Texture image, uint level, uint layers)
    {
        uint Side(uint side) => Math.Max(1, side >> (int)level);
        var (width, height, depth) = (Side(image.Width), Side(image.Height), Side(image.Depth));
        using var staging = SceneRenderer.Factory.CreateTexture(new TextureDescription
        {
            Width = width, Height = height, Depth = depth, MipLevels = 1, ArrayLayers = layers, Format = image.Format, Type = image.Type,
            SampleCount = VkSampleCountFlags.Count1, Tiling = VkImageTiling.Linear
        });
        Submit(commands => commands.CopyTexture(image, 0, 0, 0, level, 0, staging, 0, 0, 0, 0, 0, width, height, depth, layers));
        // The size is that of one slice
        var map = SceneRenderer.Device.Map(staging, MapMode.Read);
        var bytes = new byte[map.SizeInBytes * depth * layers];
        Marshal.Copy(map.Data, bytes, 0, bytes.Length);
        SceneRenderer.Device.Unmap(staging);
        return bytes;
    }

    /// <summary>FNV-1a, folded.</summary>
    private static uint Hash(byte[] bytes)
    {
        var hash = bytes.Aggregate(0xCBF29CE484222325, (hash, b) => (hash ^ b) * 0x100000001B3);
        return (uint)(hash ^ hash >> 32);
    }

    /// <summary>SplitMix64.</summary>
    private static byte[] Noise(ulong state, int length)
    {
        var bytes = new byte[length];
        for (var i = 0; i < length; i += 8)
        {
            var z = state += 0x9E3779B97F4A7C15;
            z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9;
            z = (z ^ (z >> 27)) * 0x94D049BB133111EB;
            BinaryPrimitives.WriteUInt64LittleEndian(bytes.AsSpan(i), z ^ (z >> 31));
        }
        return bytes;
    }
}
