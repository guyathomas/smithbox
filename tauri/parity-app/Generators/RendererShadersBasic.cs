using System.Numerics;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Text;
using System.Text.Json;
using StudioCore.Renderer;
using Veldrid;
using Vortice.Vulkan;

namespace Smithbox.Parity.RendererShadersBasicFixtures;

/// <summary>
/// What the shaders of collision, navmeshes, markers, grids and untextured models draw of a few random triangles, and what
/// they find under the cursor. It needs a Vulkan device (a software one will do, and is best, as the test has the same).
///
/// cases.jsonl has what is drawn, one case on each line, and pictures.bin the pictures after each other: 4 bytes for each
/// pixel, row by row from the top.
/// </summary>
public sealed class RendererShadersBasic : IFixtureGenerator
{
    public string Crate => "sb-render";

    private const uint Size = 32;
    private const int CasesPerShader = 6;
    private const int BoneCount = 4;

    private static readonly string Natives = Path.Join(AppContext.BaseDirectory, "runtimes", "linux-x64", "native");
    private static readonly JsonSerializerOptions Options = new() { IncludeFields = true };

    private static readonly string[] Shaders =
    [
        "Collision", "Collision_selected", "Collision_focus", "NavSolid", "NavSolid_selected", "NavSolid_focus", "NavWire", "NavWire_focus",
        "DebugWire", "ViewportGrid", "SimpleFlver", "SimpleFlver_selected", "SimpleFlver_focus", "SimpleFlver_wire", "SimpleFlver_selected_wire",
        "SimpleFlver_focus_wire", "SimpleFlver_Outline"
    ];

    private readonly Random _random = new(1);
    private GraphicsDevice _device;
    private ResourceFactory _factory;
    private Texture _color, _staging;
    private Framebuffer _target;

    public void Generate(Fixtures fixtures)
    {
        // An earlier build of the application (-p:AppBinaries) brings its libraries, but doesn't say where they are
        AssemblyLoadContext.Default.ResolvingUnmanagedDll += (_, name) =>
            NativeLibrary.TryLoad(Path.Join(Natives, $"lib{name}.so"), out var library) ? library : 0;
        _device = GraphicsDevice.CreateVulkan(new GraphicsDeviceOptions(false) { PreferStandardClipSpaceYDirection = true });
        _factory = _device.ResourceFactory;
        _color = Texture(VkFormat.R8G8B8A8Unorm, VkImageUsageFlags.ColorAttachment | VkImageUsageFlags.Sampled);
        _target = _factory.CreateFramebuffer(new FramebufferDescription(Texture(VkFormat.D32Sfloat, VkImageUsageFlags.DepthStencilAttachment), _color));
        _staging = _factory.CreateTexture(new TextureDescription
        {
            Width = Size, Height = Size, Depth = 1, MipLevels = 1, ArrayLayers = 1, Format = VkFormat.R8G8B8A8Unorm, Type = VkImageType.Image2D,
            Tiling = VkImageTiling.Linear, SampleCount = VkSampleCountFlags.Count1
        });

        var (cases, pictures) = (new StringBuilder(), new MemoryStream());
        foreach (var shader in Shaders)
        {
            for (var number = 0; number < CasesPerShader; number++)
                cases.Append(JsonSerializer.Serialize(Draw(shader, number, pictures), Options)).Append('\n');
        }
        fixtures.Bytes("basic_shaders/cases.jsonl", Encoding.ASCII.GetBytes(cases.ToString()));
        fixtures.Bytes("basic_shaders/pictures.bin", pictures.ToArray());
    }

    private Texture Texture(VkFormat format, VkImageUsageFlags usage) => _factory.CreateTexture(TextureDescription.Texture2D(
        Size, Size, 1, 1, format, usage, VkImageCreateFlags.None, VkImageTiling.Optimal, VkSampleCountFlags.Count1));

    private float Range(float from, float to) => from + (float)_random.NextDouble() * (to - from);

    private bool Chance(double chance) => _random.NextDouble() < chance;

    private Vector3 Vector(float from, float to) => new(Range(from, to), Range(from, to), Range(from, to));

    private Vector4 Color() => new(Vector(0, 1), Range(0.3f, 1));

    private byte[] Bytes(int count)
    {
        var bytes = new byte[count];
        _random.NextBytes(bytes);
        return bytes;
    }

    private static byte[] Raw<T>(params T[] values) where T : unmanaged => MemoryMarshal.AsBytes<T>(values).ToArray();

    /// <summary>Triangles in front of the camera, or lines, as the shader reads them</summary>
    private byte[] Vertices(string shader, int count, bool isFlat)
    {
        if (shader == "ViewportGrid")
            return Raw<float>(-1, 0, -1, 1, 0, -1, 1, 0, 1, -1, 0, -1, 1, 0, 1, -1, 0, 1);
        var vertices = new MemoryStream();
        byte[][] corners = [[1, 0], [0, 1], [0, 0]];
        var flags = (byte)0;
        for (var i = 0; i < count; i++)
        {
            if (i % 3 == 0)
                flags = (byte)(isFlat ? 0 : _random.Next(4));
            vertices.Write(Raw(Vector(-1, 1)));
            if (shader is "DebugWire")
                continue;
            if (!shader.StartsWith("NavWire"))
                vertices.Write([.. Bytes(3), (byte)_random.Next(BoneCount)]);
            if (!shader.StartsWith("SimpleFlver"))
                vertices.Write(Bytes(4));
            if (shader.StartsWith("Collision") || shader.StartsWith("NavSolid"))
                vertices.Write([.. corners[i % 3], flags, 0]);
        }
        return vertices.ToArray();
    }

    private static VertexLayoutDescription Layout(string shader)
    {
        var position = new VertexElementDescription("position", VkFormat.R32G32B32Sfloat);
        var normal = new VertexElementDescription("normal", VkFormat.R8G8B8A8Sint);
        return shader switch
        {
            // Its shader also has a colour and a normal, but doesn't use them
            "DebugWire" or "ViewportGrid" => new VertexLayoutDescription(position),
            _ when shader.StartsWith("NavWire") => PositionColor.Layout,
            _ when shader.StartsWith("SimpleFlver") => new VertexLayoutDescription(position, normal),
            _ => CollisionLayout.Layout
        };
    }

    private object Draw(string shader, int number, Stream pictures)
    {
        var isLines = shader.StartsWith("NavWire") || (shader == "DebugWire" && number % 2 == 1);
        var isLinear = number % 2 == 0;
        var vertices = Vertices(shader, isLines ? 24 : 18, number < 2);
        var layout = Layout(shader);

        var isGrid = shader == "ViewportGrid";
        var eye = isGrid ? new Vector3(Range(-3, 3), Range(1, 4), Range(2, 5)) : Vector(-1, 1) + new Vector3(0, 1, 3);
        var isOrthographic = number % 3 == 2;
        // Depth is 1 at the front and 0 at the back
        var projection = isOrthographic
            ? Matrix4x4.CreateOrthographic(4, 4, 20, 0.1f)
            : Matrix4x4.CreatePerspectiveFieldOfView(1, 1, 0.1f, 20) * new Matrix4x4(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, -1, 0, 0, 0, 1, 1);
        if (isOrthographic && Chance(0.5))
            (projection.M31, projection.M32) = (Range(-0.1f, 0.1f), Range(-0.1f, 0.1f));
        var parameters = new Dictionary<string, object>
        {
            ["Projection"] = projection, ["View"] = Matrix4x4.CreateLookAt(eye, Vector3.Zero, Vector3.UnitY), ["EyePosition"] = new Vector4(eye, 0),
            ["SimpleFlver_Brightness"] = Range(0.2f, 1), ["SimpleFlver_Saturation"] = Range(0.3f, 0.7f), ["SelectionColor"] = Color(),
            ["OutlineColor"] = Color(), ["EnableDithering"] = number % 3 == 0 ? 1u : 0, ["EnableTinting"] = number % 2 == 0 ? 1u : 0,
            ["DitherOpacity"] = Range(0.2f, 0.9f), ["CollisionOpacity"] = Range(0.2f, 1), ["NavVolumeSliceHeight"] = Range(-0.5f, 0.5f),
            ["NavVolumeSliceFlags"] = (uint)(number == 2 ? 0 : number % 2 == 0 ? 3 : 1), ["CameraClip"] = new Vector4(number == 4 ? 3 : 0, 0, 0, 0),
            ["WireframeColor"] = Color(), ["WireframeParams"] = new Vector4(Range(1, 4), number % 2, 0, 0)
        };

        var world = isGrid ? Matrix4x4.CreateScale(Range(2, 8)) : Matrix4x4.CreateFromYawPitchRoll(Range(-3, 3), Range(-1, 1), Range(-1, 1));
        world *= Matrix4x4.CreateTranslation(Vector(-0.2f, 0.2f));
        var bones = Enumerable.Range(0, BoneCount).Select(_ => Matrix4x4.CreateRotationY(Range(-1, 1)) * Matrix4x4.CreateTranslation(Vector(-0.3f, 0.3f)));
        var rows = new MemoryStream();
        rows.Write(Raw(bones.ToArray()));
        for (var vertex = 0; vertex < vertices.Length / 16; vertex++)
        {
            for (var i = 0; i < 4; i++)
                rows.Write(Raw((ushort)_random.Next(BoneCount)));
            var weight = (byte)_random.Next(256);
            rows.Write([weight, (byte)(255 - weight), 0, 0, 0, 0, 0, 0]);
        }
        // Not animated, with a bone for each vertex, or weighted
        var skin = number switch { 1 or 2 => 1u, 3 or 4 => 0x8000_0000 | (uint)BoneCount * 4, _ => 0u };
        var (tint, _) = Chance(0.5) ? InstanceData.PackTint(Color()) : (0, 0);
        var instance = new InstanceData
        {
            WorldMatrix = world, MaterialID = 1, SkinReference = skin, EntityID = (uint)_random.Next(1 << 30), TintRG = tint, TintBA = tint
        };
        byte[] material =
        [
            .. Bytes(4), .. Raw((float)_random.Next(1, 9), number % 2 == 0 ? 0 : Range(3, 9)),
            .. Raw((uint)(number % 2) | (uint)(number < 3 ? 0 : number) << 16), .. Raw<float>(_random.Next(-9, 9), _random.Next(-9, 9), Range(0, 2), 0)
        ];

        var scene = new SceneParam();
        foreach (var (name, value) in parameters)
        {
            object boxed = scene;
            typeof(SceneParam).GetField(name, BindingFlags.Instance | BindingFlags.Public).SetValue(boxed, value);
            scene = (SceneParam)boxed;
        }

        using var vertexBuffer = Buffer(vertices, VkBufferUsageFlags.VertexBuffer);
        using var instances = Buffer(Raw(instance), VkBufferUsageFlags.StorageBuffer);
        using var materials = Buffer([.. new byte[32], .. material], VkBufferUsageFlags.StorageBuffer);
        using var boneBuffer = Buffer(rows.ToArray(), VkBufferUsageFlags.StorageBuffer);
        var constants = new List<SpecializationConstant> { new(97, isLinear), new(50, skin == 1) };

        // What is at the cursor, or nothing. The buffer has the depth and then the entity.
        uint[] Render(Vector2? cursor)
        {
            var bytes = Raw(scene);
            if (cursor is { } at)
                Raw((int)at.X, (int)at.Y).CopyTo(bytes, (int)Marshal.OffsetOf<SceneParam>("CursorPosition"));
            using var view = Buffer(bytes, VkBufferUsageFlags.UniformBuffer);
            using var picked = Buffer(Raw<uint>(0, 0, uint.MaxValue, 0), VkBufferUsageFlags.StorageBuffer | VkBufferUsageFlags.TransferSrc);
            using var readBack = _factory.CreateBuffer(new BufferDescription(16, VkBufferUsageFlags.TransferDst, VmaMemoryUsage.Auto, VmaAllocationCreateFlags.Mapped));

            ResourceLayout Of(VkDescriptorType type) => _factory.CreateResourceLayout(new ResourceLayoutDescription(
                new ResourceLayoutElementDescription("a", type, VkShaderStageFlags.Vertex | VkShaderStageFlags.Fragment)));
            var storage = Of(VkDescriptorType.StorageBuffer);
            ResourceLayout[] layouts = [Of(VkDescriptorType.UniformBuffer), storage, storage, storage, storage, storage, storage, storage];
            var names = new List<VkShaderStageFlags> { VkShaderStageFlags.Vertex, VkShaderStageFlags.Fragment };
            if (shader.EndsWith("_wire"))
                names.Insert(1, VkShaderStageFlags.Geometry);
            var stages = names.Select(stage => _factory.CreateShader(new ShaderDescription(stage, ShaderHelper.LoadBytecode(shader, stage), "main"))).ToArray();
            var pipeline = _factory.CreateGraphicsPipeline(new GraphicsPipelineDescription(BlendStateDescription.SingleOverrideBlend,
                DepthStencilStateDescription.DepthOnlyGreaterEqual,
                new RasterizerStateDescription(shader == "SimpleFlver_Outline" ? VkCullModeFlags.Front : VkCullModeFlags.None, VkPolygonMode.Fill,
                    VkFrontFace.CounterClockwise, true, false),
                isLines ? VkPrimitiveTopology.LineList : VkPrimitiveTopology.TriangleList,
                new ShaderSetDescription([layout], stages, cursor == null ? [.. constants] : [.. constants, new(99, true)]), layouts,
                _target.OutputDescription));

            var commands = _factory.CreateCommandList(QueueType.Graphics);
            commands.SetFramebuffer(_target);
            commands.ClearColorTarget(0, new RgbaFloat(0.2f, 0.4f, 0.6f, 0));
            commands.ClearDepthStencil(0);
            commands.SetPipeline(pipeline);
            commands.SetVertexBuffer(0, vertexBuffer);
            foreach (var (slot, buffer) in new[] { (0u, view), (1u, instances), (4u, materials), (6u, picked), (7u, boneBuffer) })
                commands.SetGraphicsResourceSet(slot, _factory.CreateResourceSet(new ResourceSetDescription(layouts[slot], buffer)));
            commands.Draw((uint)(vertices.Length / Stride(layout)));
            _device.SubmitCommands(commands);
            _device.WaitForIdle();
            var copy = _factory.CreateCommandList(QueueType.Graphics);
            copy.CopyTexture(_color, _staging);
            copy.CopyBuffer(picked, 0, readBack, 0, 16);
            _device.SubmitCommands(copy);
            _device.WaitForIdle();
            var mapped = _device.Map<uint>(readBack, MapMode.Read);
            uint[] found = [mapped[2], mapped[0]];
            _device.Unmap(readBack);
            pipeline.Dispose();
            return found;
        }

        Render(null);
        pictures.Write(Picture());
        string[] unpickable = ["NavWire", "ViewportGrid", "SimpleFlver_Outline"];
        var picks = new List<object>();
        if (!unpickable.Any(shader.StartsWith) && !shader.EndsWith("_wire"))
        {
            for (var i = 0; i < 12; i++)
            {
                var cursor = new Vector2(_random.Next((int)Size), _random.Next((int)Size));
                var found = Render(cursor);
                picks.Add(new { Cursor = new[] { (int)cursor.X, (int)cursor.Y }, Entity = found[0], Depth = BitConverter.UInt32BitsToSingle(found[1]) });
            }
        }

        return new
        {
            Shader = shader, IsLinear = isLinear, IsLines = isLines, Stride = Stride(layout), Vertices = Convert.ToHexString(vertices),
            Params = parameters.ToDictionary(pair => pair.Key, pair => Numbers(pair.Value)), World = Numbers(world), Skin = skin,
            Entity = instance.EntityID, Tint = new[] { tint, tint }, Material = Convert.ToHexString(material), Bones = Convert.ToHexString(rows.ToArray()),
            Picks = picks
        };
    }

    private static int Stride(VertexLayoutDescription layout) => (int)layout.Stride;

    private static float[] Numbers(object value) => value switch
    {
        Matrix4x4 matrix => MemoryMarshal.Cast<Matrix4x4, float>(new ReadOnlySpan<Matrix4x4>(ref matrix)).ToArray(),
        Vector4 vector => [vector.X, vector.Y, vector.Z, vector.W],
        _ => [Convert.ToSingle(value)]
    };

    private DeviceBuffer Buffer(byte[] bytes, VkBufferUsageFlags usage)
    {
        var buffer = _factory.CreateBuffer(new BufferDescription((uint)bytes.Length, usage | VkBufferUsageFlags.TransferDst, VmaMemoryUsage.Auto, 0));
        _device.UpdateBuffer(buffer, 0, bytes);
        return buffer;
    }

    private byte[] Picture()
    {
        var picture = new byte[Size * Size * 4];
        var mapped = _device.Map(_staging, MapMode.Read);
        for (var y = 0; y < Size; y++)
            Marshal.Copy(mapped.Data + y * (int)mapped.RowPitch, picture, y * (int)Size * 4, (int)Size * 4);
        _device.Unmap(_staging);
        return picture;
    }
}
