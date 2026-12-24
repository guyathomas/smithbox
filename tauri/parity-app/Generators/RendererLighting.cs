using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Text;
using System.Text.Json;
using StudioCore.Renderer;
using Veldrid;
using Vortice.Vulkan;

namespace Smithbox.Parity.RendererLightingFixtures;

/// <summary>
/// The tables of a map's light as the shaders read them, and what LightClusters.comp lists for each cluster of a few random
/// views. The latter needs a Vulkan device (a software one will do).
///
/// lights.jsonl has lights and their bytes, lightmaps.jsonl what is done with a LightmapTable and what is in it then, layouts.json
/// where the fields of the entries begin. views.jsonl has the views, with the lights by their place in lights.jsonl, and
/// clusters.bin what their clusters list: a number for each cluster, in which bit i is light i and bit 24 + i is volume i.
/// </summary>
public sealed class RendererLighting : IFixtureGenerator
{
    public string Crate => "sb-render";

    private const int LightCount = 200, ViewCount = 6, LightsInView = 24, VolumesInView = 8;

    private const BindingFlags Fields = BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Instance;
    private static readonly MethodInfo ToGpu = typeof(SceneLight).GetMethod("ToMapGpu", Fields);
    private static readonly string Natives = Path.Join(AppContext.BaseDirectory, "runtimes", "linux-x64", "native");
    private static readonly JsonSerializerOptions Options = new() { IncludeFields = true };

    private readonly Random _random = new(1);
    private GraphicsDevice _device;
    private ResourceFactory _factory;

    public void Generate(Fixtures fixtures)
    {
        // An earlier build of the application (-p:AppBinaries) brings its libraries, but doesn't say where they are
        AssemblyLoadContext.Default.ResolvingUnmanagedDll += (_, name) =>
            NativeLibrary.TryLoad(Path.Join(Natives, $"lib{name}.so"), out var library) ? library : 0;

        var lights = Enumerable.Range(0, LightCount).Select(_ => Light()).ToArray();
        var records = lights.Select(light => (MapLightData)ToGpu.Invoke(light, null)).ToArray();
        Lines(fixtures, "lights", lights.Zip(records, (light, record) => new
        {
            Kind = (int)light.Type, Position = Numbers(light.Position), Direction = Numbers(light.Direction), Color = Numbers(light.Color), light.Intensity,
            light.Range, light.FadeAcrossRange, light.FullStrengthRange, light.LinearFade, light.InnerConeAngleDegrees, light.OuterConeAngleDegrees,
            Axis = Numbers(light.HorizontalAxis), Horizontal = light.HorizontalOuterConeAngleDegrees,
            Specular = light.SpecularColor is { } color ? Numbers(color) : null, light.SpecularIntensity, Bytes = Convert.ToHexString(Raw(record))
        }));
        Lines(fixtures, "lightmaps", Enumerable.Range(0, 4).Select(_ => Lightmaps()));
        Lines(fixtures, "layouts", [Layout<MapLightData>(), Layout<IrradianceVolumeData>(), Layout<LightmapData>()]);

        _device = GraphicsDevice.CreateVulkan(new GraphicsDeviceOptions(false) { PreferStandardClipSpaceYDirection = true });
        _factory = _device.ResourceFactory;
        var clusters = new MemoryStream();
        Lines(fixtures, "views", Enumerable.Range(0, ViewCount).Select(number => View(number, records, clusters)));
        fixtures.Bytes("lighting/clusters.bin", clusters.ToArray());
    }

    private static void Lines(Fixtures fixtures, string name, IEnumerable<object> lines)
    {
        var text = string.Concat(lines.Select(line => JsonSerializer.Serialize(line, Options) + "\n"));
        fixtures.Bytes($"lighting/{name}.jsonl", Encoding.ASCII.GetBytes(text));
    }

    private float Range(float from, float to) => from + (float)_random.NextDouble() * (to - from);

    private bool Chance(double chance) => _random.NextDouble() < chance;

    private Vector3 Vector(float from, float to) => new(Range(from, to), Range(from, to), Range(from, to));

    private static float[] Numbers(Vector3 vector) => [vector.X, vector.Y, vector.Z];

    private static float[] Numbers(Matrix4x4 matrix) => MemoryMarshal.Cast<Matrix4x4, float>(new ReadOnlySpan<Matrix4x4>(ref matrix)).ToArray();

    private static byte[] Raw<T>(params T[] values) where T : unmanaged => MemoryMarshal.AsBytes<T>(values).ToArray();

    private static object Layout<T>() => typeof(T).GetFields(Fields)
        .Select(field => new { field.Name, Start = (int)Marshal.OffsetOf<T>(field.Name) }).Append(new { Name = "", Start = Marshal.SizeOf<T>() }).ToArray();

    private SceneLight Light()
    {
        var outer = Range(-5, 100);
        return new SceneLight
        {
            Type = (SceneLightType)(Chance(0.05) ? 0 : _random.Next(1, 3)), Position = Vector(-60, 60), Direction = Chance(0.05) ? Vector3.Zero : Vector(-1, 1),
            Color = Vector(0, 1), Intensity = Range(-0.2f, 5), Range = Chance(0.03) ? 0 : Chance(0.03) ? -1 : Range(1, 25), FadeAcrossRange = Chance(0.7),
            FullStrengthRange = Range(-2, 20), LinearFade = Chance(0.3), InnerConeAngleDegrees = Range(-5, 95), OuterConeAngleDegrees = outer,
            HorizontalAxis = Chance(0.1) ? Vector3.Zero : Vector(-1, 1),
            HorizontalOuterConeAngleDegrees = Chance(0.2) ? 0 : Chance(0.1) ? outer : Chance(0.1) ? 0.2f : Range(-5, 100),
            SpecularColor = Chance(0.5) ? Vector(0, 1) : null, SpecularIntensity = Chance(0.5) ? Range(-0.2f, 5) : null
        };
    }

    /// <summary>What is done with a table, without the buffer of a graphics card. A number that isn't negative takes that lightmap away.</summary>
    private object Lightmaps()
    {
        var table = (LightmapTable)RuntimeHelpers.GetUninitializedObject(typeof(LightmapTable));
        FieldInfo Field(string name) => typeof(LightmapTable).GetField(name, Fields);
        var entries = new LightmapData[LightmapTable.Capacity];
        Field("_entries").SetValue(table, entries);
        Field("_free").SetValue(table, new Stack<uint>());
        Field("_next").SetValue(table, 1u);

        var (steps, there) = (new List<object>(), new List<uint>());
        for (var i = 0; i < 60; i++)
        {
            if (there.Count > 0 && Chance(0.4))
            {
                var place = _random.Next(there.Count);
                table.Remove(there[place]);
                steps.Add(new { Remove = there[place] });
                there.RemoveAt(place);
                continue;
            }
            var (color, direction, uv, hdr) = ((uint)_random.Next(1 << 15), (uint)_random.Next(1 << 15), new Vector4(Vector(0, 1), Range(0, 1)), Vector(0, 9));
            var index = table.Add(new LightmapData { ColorTexture = color, DirectionTexture = direction, UvScaleOffset = uv, HdrScale = new Vector4(hdr, 1) });
            steps.Add(new { Add = index, Color = color, Direction = direction, Uv = new[] { uv.X, uv.Y, uv.Z, uv.W }, Hdr = Numbers(hdr) });
            there.Add(index.Value);
        }
        var (sharpness, scale, missing) = (Range(-1, 1), Vector(0, 2), Range(0, 1));
        table.SetGlobals(sharpness, scale, missing);
        var next = (int)(uint)Field("_next").GetValue(table);
        return new
        {
            Steps = steps, Sharpness = sharpness, Scale = Numbers(scale), Missing = missing, table.Count, Bytes = Convert.ToHexString(Raw(entries[..next]))
        };
    }

    private object View(int number, MapLightData[] records, Stream clusters)
    {
        const uint RowSize = 16;
        var eye = Vector(-40, 40);
        var view = Matrix4x4.CreateLookAt(eye, Vector(-20, 20), Vector3.UnitY);
        // Depth is 1 at the front and 0 at the back
        var projection = Matrix4x4.CreatePerspectiveFieldOfView(Range(0.4f, 1.6f), Range(0.7f, 2.4f), 0.1f, 5000) *
            new Matrix4x4(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, -1, 0, 0, 0, 1, 1);
        // Without lights, or without volumes, too
        var chosen = Enumerable.Range(0, number == 1 ? 0 : LightsInView).Select(_ => _random.Next(records.Length)).ToArray();
        var volumes = Enumerable.Range(0, number == 2 ? 0 : VolumesInView).Select(_ =>
        {
            var (middle, half) = (Vector(-60, 60), Vector(1, 25));
            return (Min: middle - half, Max: middle + half);
        }).ToArray();

        // The tables and the clusters are in one buffer: 2 lights that aren't of this view, the lights, the volumes, the clusters
        var volumeStart = (uint)(((2 + LightsInView) * MapLightData.Size + IrradianceVolumeData.Size - 1) / IrradianceVolumeData.Size);
        var clusterStart = (volumeStart + VolumesInView) * IrradianceVolumeData.Size / RowSize;
        var bytes = new byte[(clusterStart + LightClusterPass.ClusterCount * LightClusterPass.Stride) * RowSize];
        Raw(chosen.Select(light => records[light]).ToArray()).CopyTo(bytes, 2 * MapLightData.Size);
        Raw(volumes.Select(volume => new IrradianceVolumeData { BoundsMin = new Vector4(volume.Min, 0), BoundsMax = new Vector4(volume.Max, 0) }).ToArray())
            .CopyTo(bytes, volumeStart * IrradianceVolumeData.Size);
        var depth = new Vector4(1, (LightClusterPass.ClustersZ - 1) / MathF.Log2(4000), 100000, 0);
        var scene = new SceneParam
        {
            Projection = projection, View = view, EyePosition = new Vector4(eye, 0), MapLightStart = 2, MapLightCount = (uint)chosen.Length,
            IrradianceVolumeStart = volumeStart, IrradianceVolumeCount = (uint)volumes.Length, LightClusterStart = clusterStart, LightClustersBuilt = 1,
            LightClusterDepth = depth
        };

        using var parameters = Buffer(Raw(scene), VkBufferUsageFlags.UniformBuffer);
        using var materials = Buffer(bytes, VkBufferUsageFlags.StorageBuffer | VkBufferUsageFlags.TransferSrc);
        using var readBack = _factory.CreateBuffer(new BufferDescription((uint)bytes.Length, VkBufferUsageFlags.TransferDst, VmaMemoryUsage.Auto, VmaAllocationCreateFlags.Mapped));
        var layout = _factory.CreateResourceLayout(new ResourceLayoutDescription(
            new ResourceLayoutElementDescription("SceneParams", VkDescriptorType.UniformBuffer, VkShaderStageFlags.Compute),
            new ResourceLayoutElementDescription("Materials", VkDescriptorType.StorageBuffer, VkShaderStageFlags.Compute)));
        var code = ShaderHelper.LoadBytecode("LightClusters", VkShaderStageFlags.Compute);
        var shader = _factory.CreateShader(new ShaderDescription(VkShaderStageFlags.Compute, code, "main"));
        var pipeline = _factory.CreateComputePipeline(new ComputePipelineDescription(shader, [layout], 64, 1, 1));
        var commands = _factory.CreateCommandList(QueueType.Graphics);
        commands.SetPipeline(pipeline);
        commands.SetComputeResourceSet(0, _factory.CreateResourceSet(new ResourceSetDescription(layout, parameters, materials)));
        commands.Dispatch(LightClusterPass.ClusterCount / 64, 1, 1);
        _device.SubmitCommands(commands);
        _device.WaitForIdle();
        var copy = _factory.CreateCommandList(QueueType.Graphics);
        copy.CopyBuffer(materials, 0, readBack, 0, (uint)bytes.Length);
        _device.SubmitCommands(copy);
        _device.WaitForIdle();
        var words = new int[bytes.Length / 4];
        var mapped = _device.Map(readBack, MapMode.Read);
        Marshal.Copy(mapped.Data, words, 0, words.Length);
        _device.Unmap(readBack);

        for (var cluster = 0; cluster < LightClusterPass.ClusterCount; cluster++)
        {
            var start = (int)(clusterStart + cluster * LightClusterPass.Stride) * 4;
            var listed = 0u;
            void List(int count, int row, int bit)
            {
                var last = -1;
                for (var i = 0; i < count; i++)
                {
                    var entry = (words[start + row * 4 + i / 2] >> (i % 2 * 16)) & 0xFFFF;
                    if (entry <= last)
                        throw new InvalidDataException("The list isn't in order");
                    listed |= 1u << (bit + entry);
                    last = entry;
                }
            }
            List(words[start], 1, 0);
            List(words[start + 1], 1 + (int)LightClusterPass.MaxLights / 8, LightsInView);
            clusters.Write(Raw(listed));
        }
        return new
        {
            Projection = Numbers(projection), View = Numbers(view), Eye = Numbers(eye), Lights = chosen,
            Volumes = volumes.Select(volume => new[] { Numbers(volume.Min), Numbers(volume.Max) })
        };
    }

    private DeviceBuffer Buffer(byte[] bytes, VkBufferUsageFlags usage)
    {
        var buffer = _factory.CreateBuffer(new BufferDescription((uint)bytes.Length, usage | VkBufferUsageFlags.TransferDst, VmaMemoryUsage.Auto, 0));
        _device.UpdateBuffer(buffer, 0, bytes);
        return buffer;
    }
}
