using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Text;
using System.Text.Json;
using Microsoft.Extensions.Logging;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Renderer;
using Veldrid;
using Veldrid.Utilities;
using Vortice.Vulkan;

namespace Smithbox.Parity.RendererSceneCoreFixtures;

/// <summary>
/// The bytes and keys of the scene, and what RenderScene and RenderQueue draw of made-up scenes, in which order and in
/// which batches. The queue only gathers the draws and doesn't record them, so nothing is drawn and the pipelines can be
/// empty objects. It does need a Vulkan device for its buffers, without a window (a software one will do).
///
/// Every file has one JSON value on each line. Floats that matter to the last bit are given as their bits.
/// </summary>
public sealed class RendererSceneCore : IFixtureGenerator
{
    public string Crate => "sb-render";

    private const BindingFlags Hidden = BindingFlags.Instance | BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public;
    private static readonly string Natives = Path.Join(AppContext.BaseDirectory, "runtimes", "linux-x64", "native");

    private readonly Random _random = new(1);

    private static T Blank<T>() => (T)RuntimeHelpers.GetUninitializedObject(typeof(T));

    private static object Get(object from, string field) => from.GetType().GetField(field, Hidden).GetValue(from);

    private static uint Bits(float value) => BitConverter.SingleToUInt32Bits(value);

    private static byte[] Lines(IEnumerable<object> values) =>
        Encoding.ASCII.GetBytes(string.Concat(values.Select(value => JsonSerializer.Serialize(value) + "\n")));

    public void Generate(Fixtures fixtures)
    {
        // An earlier build of the application (-p:AppBinaries) brings its libraries, but doesn't say where they are
        AssemblyLoadContext.Default.ResolvingUnmanagedDll += (_, name) =>
            NativeLibrary.TryLoad(Path.Join(Natives, $"lib{name}.so"), out var library) ? library : 0;
        CFG.Current = new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        SceneRenderer.Device = GraphicsDevice.CreateVulkan(new GraphicsDeviceOptions(false));

        fixtures.Bytes("scene_core/back_to_front.jsonl", Lines(BackToFront()));
        fixtures.Bytes("scene_core/tints.jsonl", Lines(Tints()));
        fixtures.Bytes("scene_core/instances.jsonl", Lines(Instances()));

        var large = new Scene(_random, 260);
        var small = new Scene(_random, 14);
        fixtures.Bytes("scene_core/large_scene.jsonl", Lines(large.Things));
        fixtures.Bytes("scene_core/small_scene.jsonl", Lines(small.Things));
        fixtures.Bytes("scene_core/large_lists.jsonl", Lines(new Cases(_random, large).Lists(14)));
        fixtures.Bytes("scene_core/small_lists.jsonl", Lines(new Cases(_random, small).Lists(14)));
        fixtures.Bytes("scene_core/signatures.jsonl", Lines(new Cases(_random, small).Signatures()));
    }

    private IEnumerable<object> BackToFront()
    {
        float[] edges =
        [
            0, -0f, -1, float.MinValue, float.MaxValue, float.NaN, float.NegativeInfinity, float.PositiveInfinity, float.Epsilon,
            0.001f, 0.0019f, 0.002f, 0.0021f, 0.003f, 0.0035f, 1, 1.0005f, 16777.215f, 16777.217f, 3999999.9f, 4000000, 4000001, 4294967.5f, 1e10f
        ];
        var values = edges.Concat(Enumerable.Range(0, 100).Select(_ => (float)Math.Pow(10, _random.NextDouble() * 11 - 4)));
        return values.Select(value => (object)new[] { Bits(value), RenderKey.CreateBackToFront(value).Value });
    }

    /// <summary>The bits of four floats, and what they are packed into</summary>
    private IEnumerable<object> Tints()
    {
        // Around every place where the form of a half float changes, on both sides of the middle between two of them
        uint[] places =
        [
            0, 0x33000000, 0x33800000, 0x33C00000, 0x34000000, 0x34200000, 0x387FC000, 0x387FE000, 0x38800000, 0x38801000, 0x38803000,
            0x3F800000, 0x3F801000, 0x3F803000, 0x3FFFF000, 0x477FE000, 0x477FF000, 0x47800000, 0x7F7FFFFF, 0x7F800000, 0x7FC00000, 0x7F812345,
            0x7FFFFFFF, 0x00000001, 0x00800000
        ];
        var bits = places.SelectMany(place => new[] { place, place + 1, place - 1 }).Where(place => place != uint.MaxValue)
            .SelectMany(place => new[] { place, place | 0x80000000 }).ToList();
        bits.AddRange([0, 0, 0, 0]);
        while (bits.Count < 400)
            bits.Add((uint)_random.Next(0x32000000, 0x48000000) | (uint)_random.Next(2) << 31);
        return bits.Chunk(4).Where(chunk => chunk.Length == 4).Select(chunk =>
        {
            var tint = chunk.Select(BitConverter.UInt32BitsToSingle).ToArray();
            var (rg, ba) = InstanceData.PackTint(new Vector4(tint[0], tint[1], tint[2], tint[3]));
            return (object)new[] { chunk, [rg, ba] };
        });
    }

    /// <summary>The fields as bits in their order, and all bytes</summary>
    private IEnumerable<object> Instances()
    {
        uint Word() => (uint)_random.NextInt64(1L << 32);
        for (var i = 0; i < 8; i++)
        {
            var rows = Enumerable.Range(0, 16).Select(_ => (float)_random.NextDouble() * 200 - 100).ToArray();
            var data = new InstanceData
            {
                WorldMatrix = MemoryMarshal.Read<Matrix4x4>(MemoryMarshal.AsBytes<float>(rows)), MaterialID = Word(), BoneStartIndex = Word(),
                SkinReference = Word(), EntityID = Word(), LightingSet = Word(), Fade = Bits((float)_random.NextDouble()), TintRG = Word(), TintBA = Word()
            };
            var m = data.WorldMatrix;
            float[] world = [m.M11, m.M12, m.M13, m.M14, m.M21, m.M22, m.M23, m.M24, m.M31, m.M32, m.M33, m.M34, m.M41, m.M42, m.M43, m.M44];
            uint[] rest = [data.MaterialID, data.BoneStartIndex, data.SkinReference, data.EntityID, data.LightingSet, data.Fade, data.TintRG, data.TintBA];
            yield return new { World = world.Select(Bits), Rest = rest, Bytes = Convert.ToHexString(MemoryMarshal.AsBytes(new ReadOnlySpan<InstanceData>(ref data))) };
        }
        yield return new[]
        {
            InstanceData.LightmapFlag, InstanceData.MissingLightmap, InstanceData.SkinReferenceKindMask,
            (uint)typeof(MeshRenderableProxy).GetField("NoShadowMaterialFlag", Hidden).GetValue(null)
        };
    }

    /// <summary>A renderable as the test gets it. Its number is that of its line, which also is its first instance.</summary>
    private sealed record Thing(int[] Bounds, string Order, int Filter, int Groups, bool Visible, bool HiddenInWireframe, bool Glows,
        int Selects, int Pipeline, int[] Special, bool Grass, bool Wide, int Geometry, uint[] Arguments);

    /// <summary>A mesh that can glow or not, and has 32-bit indices or not</summary>
    private sealed class Mesh(bool glows, bool wide) : MeshProvider
    {
        public override bool MayGlow => glows;
        public override bool Is32Bit => wide;
        public override MeshLayoutType LayoutType => throw new NotSupportedException();
        public override VertexLayoutDescription LayoutDescription => throw new NotSupportedException();
        public override BoundingBox Bounds => throw new NotSupportedException();
        public override VertexIndexBufferAllocator.VertexIndexBufferHandle GeometryBuffer => throw new NotSupportedException();
        public override GPUBufferAllocator.GPUBufferHandle MaterialBuffer => throw new NotSupportedException();
        public override string ShaderName => throw new NotSupportedException();
        public override SpecializationConstant[] SpecializationConstants => throw new NotSupportedException();
    }

    private sealed class Selectable : ISelectable
    {
        public void OnSelected() { }
        public void OnDeselected() { }
    }

    /// <summary>The draw groups that objects share. The first is none at all, the second is always visible.</summary>
    private static readonly object[] Scopes = [new(), new()];

    private static readonly DrawGroup[] Groups =
    [
        null, new(), new([1, 0]), new([2, 0]), new([0, 4]), new([0, 0]), new([0, 0]) { ZeroGroupsHidden = true },
        new([1, 0]) { Scope = Scopes[0] }, new([0, 4]) { Scope = Scopes[1] }, new([2, 4]) { IsCharacter = true }
    ];

    private sealed class Scene
    {
        public readonly List<Thing> Things = [];
        public readonly RenderScene Renderer = new();
        public readonly List<Pipeline> Pipelines;
        public readonly List<Selectable> Selectables = Enumerable.Range(0, 5).Select(_ => new Selectable()).ToList();
        public readonly GPUBufferAllocator Instances;
        public readonly GPUBufferAllocator Grass;

        private const int PipelineCount = 12;
        private static readonly string[] Orders = ["OnTop", "Opaque", "ScreenEffect", "Transparent", "BeforeTransparent", "DepthPrepass"];

        public Scene(Random random, int count)
        {
            // The key has the lowest 21 bits of the pipeline's hash, which is another one in each run. Sorted by it, the
            // pipelines come in the same order in all of them.
            ulong Hash(Pipeline pipeline) => (uint)pipeline.GetHashCode() & 0x1FFFFF;
            Pipelines = Enumerable.Range(0, 1000).Select(_ => Blank<Pipeline>()).DistinctBy(Hash).Take(PipelineCount * 4).OrderBy(Hash).ToList();
            Pipelines.ForEach(GC.SuppressFinalize);
            const VkShaderStageFlags stages = VkShaderStageFlags.Vertex | VkShaderStageFlags.Fragment;
            Instances = new GPUBufferAllocator(4096, VkBufferUsageFlags.StorageBuffer, 96);
            Grass = new GPUBufferAllocator(4096, VkBufferUsageFlags.StorageBuffer, 96);
            var layout = SceneRenderer.Factory.CreateResourceLayout(new ResourceLayoutDescription(
                new ResourceLayoutElementDescription("WorldBuffer", VkDescriptorType.StorageBuffer, stages, VkDescriptorBindingFlags.None)));

            for (var i = 0; i < count; i++)
            {
                // The small scene has some of each, so that there are equal keys
                var order = count <= 16 ? Orders[i % Orders.Length] : random.Next(20) switch
                {
                    < 2 => "DepthPrepass", < 12 => "Opaque", 12 => "BeforeTransparent", < 18 => "Transparent", 18 => "ScreenEffect", _ => "OnTop"
                };
                var isMesh = order is "Opaque" or "Transparent";
                var main = random.Next(PipelineCount);
                // The C# leaves the order of equal keys open when there are more than 16. So in the large scene all with
                // the same key are drawn the same way, and in the small one anything goes.
                var isFixed = order is "BeforeTransparent" or "ScreenEffect" or "OnTop" && count > 16;
                if (isFixed)
                    main = 3;
                int Special(int kind, bool has) => has ? PipelineCount * kind + (kind == 2 ? main / 3 : main) : -1;
                var min = new[] { random.Next(-200, 200), random.Next(-30, 30), random.Next(-200, 200) };
                var size = new[] { random.Next(0, 30), random.Next(0, 30), random.Next(0, 30) };
                Things.Add(new Thing([.. min, .. min.Zip(size, (a, b) => a + b)], order, random.Next(4) == 0 ? (int)RenderFilter.All : 4 << random.Next(4),
                    // Those of one object are next to each other
                    i > 0 && random.Next(2) == 0 ? Things[i - 1].Groups : random.Next(Groups.Length),
                    random.Next(10) != 0, order == "DepthPrepass" || random.Next(12) == 0, random.Next(3) == 0, random.Next(-1, 5), main,
                    [
                        // As with real meshes, a depth pipeline is the one of the shadow, also where there is none
                        Special(1, main % 4 != 0), Special(2, isMesh && main % 3 != 0), Special(2, isMesh && main % 5 != 0), Special(3, main % 2 == 0)
                    ],
                    !isFixed && random.Next(8) == 0, !isFixed && random.Next(3) == 0, isFixed ? 1 : random.Next(4),
                    [(uint)random.Next(1, 1000) * 3, (uint)random.Next(1, 4), (uint)random.Next(100000), (uint)random.Next(100000), (uint)i]));
                Add(Renderer.OpaqueRenderables, Things[i], layout);
                Add(Renderer.OverlayRenderables, Things[i], layout);
            }
        }

        private void Add(MeshRenderables set, Thing thing, ResourceLayout layout)
        {
            var arguments = thing.Arguments;
            var parameters = new MeshDrawParametersComponent
            {
                _indirectArgs = new()
                {
                    IndexCount = arguments[0], InstanceCount = arguments[1], FirstIndex = arguments[2], VertexOffset = (int)arguments[3],
                    FirstInstance = arguments[4]
                },
                _objectBuffer = thing.Grass ? Grass : Instances, _objectLayout = layout,
                _indexFormat = thing.Wide ? VkIndexType.Uint32 : VkIndexType.Uint16, _bufferIndex = thing.Geometry
            };
            var bounds = Bounds(thing.Bounds);
            var slot = set.CreateMesh(ref bounds, ref parameters);
            var mesh = new Mesh(thing.Glows, thing.Wide);

            // A mesh's own code makes the key
            var proxy = Blank<MeshRenderableProxy>();
            GC.SuppressFinalize(proxy);
            void Set(string field, object value) => typeof(MeshRenderableProxy).GetField(field, Hidden).SetValue(proxy, value);
            Set("_meshProvider", mesh);
            Set("_renderablesSet", set);
            Set("_renderable", slot);
            Set("_pipeline", Pipelines[thing.Pipeline]);
            Set("_prepassPipeline", Pipelines[thing.Pipeline]);
            Set("_worldBufferInstances", thing.Grass ? 1 : 0);
            set.cRenderKeys[slot] = thing.Order switch
            {
                "BeforeTransparent" => new RenderKey(RenderKey.BackToFrontStart),
                "ScreenEffect" => new RenderKey(RenderKey.ScreenEffect),
                "OnTop" => new RenderKey(ulong.MaxValue),
                _ => proxy.GetRenderKey(0, thing.Order == "DepthPrepass")
            };
            set.cBackToFront[slot] = thing.Order == "Transparent";
            set.cDepthPrepass[slot] = thing.Order == "DepthPrepass";
            set.cSceneVis[slot]._renderFilter = (RenderFilter)thing.Filter;
            set.cSceneVis[slot]._drawGroup = Groups[thing.Groups];
            set.cVisible[slot]._visible = thing.Visible;
            set.cHiddenInWireframe[slot] = thing.HiddenInWireframe;
            set.cGlowSources[slot] = mesh;
            set.cSelectables[slot] = thing.Selects < 0 ? null : new WeakReference<ISelectable>(Selectables[thing.Selects]);
            Pipeline Special(int kind) => thing.Special[kind] < 0 ? null : Pipelines[thing.Special[kind]];
            set.cPipelines[slot] = Pipelines[thing.Pipeline];
            set.cSelectionPipelines[slot] = Special(0) ?? Pipelines[thing.Pipeline];
            set.cShadowPipelines[slot] = Special(1);
            set.cDepthPipelines[slot] = Special(2);
            set.cWireframePipelines[slot] = Special(3);
        }
    }

    private static BoundingBox Bounds(int[] b) => new(new Vector3(b[0], b[1], b[2]), new Vector3(b[3], b[4], b[5]));

    private sealed class Cases(Random random, Scene scene)
    {
        private static readonly RenderFilter[] Filters =
            [RenderFilter.All, RenderFilter.MapPiece | RenderFilter.Object, RenderFilter.Collision, RenderFilter.All & ~RenderFilter.MapPiece, 0];

        /// <summary>What a scene shows, as the test gets it: the groups for all, and those of each map</summary>
        private static readonly (DrawGroup Groups, object ForTest)[] Displays =
        [
            (new(), new { Mask = (int[])null, Maps = new Dictionary<int, int[]>() }),
            (new([1, 0]), new { Mask = new[] { 1, 0 }, Maps = new Dictionary<int, int[]>() }),
            (new([2, 4]), new { Mask = new[] { 2, 4 }, Maps = new Dictionary<int, int[]>() }),
            (new([1, 4]) { ScopeOverrides = new() { [Scopes[0]] = new([2, 0]), [Scopes[1]] = new([0, 4]) } },
                new { Mask = new[] { 1, 4 }, Maps = new Dictionary<int, int[]> { [0] = [2, 0], [1] = [0, 4] } }),
            // The groups of the maps don't count while everything is shown
            (new() { ScopeOverrides = new() { [Scopes[0]] = new([2, 0]) } },
                new { Mask = (int[])null, Maps = new Dictionary<int, int[]> { [0] = [2, 0] } }),
        ];

        private Matrix4x4 Camera(out Vector3 eye)
        {
            float Next(float range) => (float)(random.NextDouble() * 2 - 1) * range;
            eye = new Vector3(Next(200), Next(50), Next(200));
            var to = eye + new Vector3(Next(1), Next(0.3f), Next(1));
            return Matrix4x4.CreateLookAt(eye, to, Vector3.UnitY) *
                   Matrix4x4.CreatePerspectiveFieldOfView(0.6f + (float)random.NextDouble(), 1.5f, 0.1f, 50 + (float)random.NextDouble() * 400);
        }

        private static uint[] Matrix(Matrix4x4 m) => Enumerable.Range(0, 16).Select(i => Bits(m[i / 4, i % 4])).ToArray();

        public IEnumerable<object> Lists(int count)
        {
            for (var i = 0; i < count; i++)
            {
                var filter = Filters[i % 4 == 3 ? random.Next(Filters.Length) : 0];
                var (groups, display) = Displays[i % Displays.Length];
                var culling = i % 5 != 4;
                var prepass = random.Next(2) == 0;
                scene.Renderer.DrawFilter = filter;
                scene.Renderer.DisplayGroup = groups;
                RenderSettings.Viewport.Viewport_Enable_Culling = culling;
                RenderSettings.Viewport.Viewport_Depth_Prepass = prepass;
                RenderSettings.Viewport.Viewport_Render_Mode = (int)ViewportRenderMode.Game;

                foreach (var look in new[] { "Shaded", "Wireframe", "Picking" })
                {
                    if (look != "Shaded" && scene.Things.Count > 16 && i % 3 != 0)
                        continue;
                    var matrix = Camera(out var eye);
                    var view = Blank<SceneRenderPipeline>();
                    typeof(SceneRenderPipeline).GetProperty("Eye").SetValue(view, eye);
                    RenderSettings.Viewport.Viewport_Wireframe_Enable = look == "Wireframe";
                    var (queue, overlay) = (Queue(captures: true), Queue(captures: true));
                    queue.PickingEnabled = overlay.PickingEnabled = look == "Picking";
                    scene.Renderer.Render(queue, overlay, new BoundingFrustum(matrix), view);
                    var lists = new[] { Drawn(queue), Drawn(overlay) };
                    // The large scene only differs in the wireframe view
                    yield return new
                    {
                        Kind = "View", Filter = (int)filter, Display = display, Culling = culling, Prepass = prepass, Look = look,
                        Eye = new[] { eye.X, eye.Y, eye.Z }.Select(Bits), Frustums = new[] { Matrix(matrix) }, Glows = view.GlowSubmitted,
                        Lists = scene.Things.Count > 16 && look != "Wireframe" ? lists[..1] : lists
                    };
                }

                {
                    var matrices = Enumerable.Range(0, 1 + i % 4).Select(_ => Camera(out Vector3 _)).ToArray();
                    var queues = Enumerable.Range(0, 4).Select(_ => Queue()).ToArray();
                    scene.Renderer.OpaqueRenderables.SubmitShadowCasters(queues,
                        matrices.Select(matrix => new BoundingFrustum(matrix)).ToArray(), matrices.Length, filter, groups);
                    foreach (var queue in queues)
                        queue.SetDrawParameters(scene.Renderer.OpaqueRenderables.cDrawParameters, scene.Renderer.OpaqueRenderables.cShadowPipelines);
                    yield return new
                    {
                        Kind = "Shadow", Filter = (int)filter, Display = display, Culling = culling, Frustums = matrices.Select(Matrix),
                        Lists = queues.Take(matrices.Length).Select(Drawn)
                    };
                }

                {
                    var matrix = Camera(out _);
                    var excluded = Enumerable.Range(0, i % 3).ToArray();
                    var queue = Queue();
                    scene.Renderer.OpaqueRenderables.SubmitDepthCasters(queue, new BoundingFrustum(matrix), filter, groups,
                        excluded.Select(ISelectable (number) => scene.Selectables[number]).ToHashSet());
                    queue.SetDrawParameters(scene.Renderer.OpaqueRenderables.cDrawParameters, scene.Renderer.OpaqueRenderables.cDepthPipelines);
                    yield return new
                    {
                        Kind = "Depth", Filter = (int)filter, Display = display, Excluded = excluded, Frustums = new[] { Matrix(matrix) },
                        Lists = new[] { Drawn(queue) }
                    };
                }
            }
        }

        private static SceneRenderer.RenderQueue Queue(bool captures = false)
        {
            var queue = new SceneRenderer.RenderQueue("test", SceneRenderer.Device, null) { CapturesSceneDepth = captures };
            queue.SetPredrawSetupAction((_, _) => { });
            return queue;
        }

        /// <summary>
        /// The slots in the order in which they are drawn; for each batch its pipeline, 1 for grass, 1 for 32-bit indices, its geometry
        /// and how many it draws; and before which batches the depth and the colour are copied, or -1
        /// </summary>
        private object Drawn(SceneRenderer.RenderQueue queue)
        {
            queue.Execute(SceneRenderer.Factory.CreateCommandList(QueueType.Graphics), SceneRenderer.Factory.CreateFence(true));
            SceneRenderer.Device.WaitForIdle();
            // The first frame of a queue gathers its draws in the second encoder, for the next frame
            var encoder = ((List<SceneRenderer.IndirectDrawEncoder>)Get(queue, "_drawEncoders"))[1];
            var count = (int)((uint[])Get(encoder, "_batchCount"))[0];
            var draws = (int)((uint[])Get(encoder, "_indirectDrawCount"))[0];
            var arguments = (SceneRenderer.IndirectDrawIndexedArgumentsPacked[])Get(encoder, "_indirectStagingBuffer");
            var slots = arguments.Take(draws).Select(argument => argument.FirstInstance).ToArray();
            foreach (var (argument, slot) in arguments.Zip(slots))
            {
                uint[] drawn = [argument.IndexCount, argument.InstanceCount, argument.FirstIndex, (uint)argument.VertexOffset, argument.FirstInstance];
                if (!drawn.SequenceEqual(scene.Things[(int)slot].Arguments))
                    throw new InvalidDataException("A draw got other arguments.");
            }

            var all = (Array)Get(encoder, "_batches");
            var starts = Enumerable.Range(0, count).Select(i => (int)(uint)Get(all.GetValue(i), "_batchStart")).Append(draws).ToArray();
            var grass = Get(scene.Grass, "_objectResourceSet");
            var batches = Enumerable.Range(0, count).Select(i =>
            {
                var batch = all.GetValue(i);
                return new[]
                {
                    scene.Pipelines.IndexOf((Pipeline)Get(batch, "_pipeline")), Get(batch, "_objectRS") == grass ? 1 : 0,
                    (VkIndexType)Get(batch, "_indexFormat") == VkIndexType.Uint32 ? 1 : 0, (int)Get(batch, "_bufferIndex"), starts[i + 1] - starts[i]
                };
            });
            return new { Slots = slots, Batches = batches, Depth = ((int[])Get(encoder, "_depthCaptureBatch"))[0], Colour = ((int[])Get(encoder, "_colorCaptureBatch"))[0] };
        }

        /// <summary>Changes that are made one after the other, and whether the signature of the shadow casters is another one then</summary>
        public IEnumerable<object> Signatures()
        {
            var set = scene.Renderer.OpaqueRenderables;
            var last = 0;
            for (var i = 0; i < 80; i++)
            {
                var slot = random.Next(scene.Things.Count);
                var (visible, move) = (random.Next(3) != 0, random.Next(2) == 0 ? random.Next(3) : 0);
                var filter = random.Next(4) == 0 ? Filters[1] : RenderFilter.All;
                var (groups, display) = Displays[random.Next(8) == 0 ? 2 : 0];
                if (i > 0)
                {
                    set.cVisible[slot]._visible = visible;
                    var bounds = set.cBounds[slot];
                    set.cBounds[slot] = new BoundingBox(bounds.Min, bounds.Max + new Vector3(0, move, 0));
                }
                var now = set.ShadowCasterSignature(filter, groups);
                yield return new { Slot = slot, Visible = visible, Move = move, Filter = (int)filter, Display = display, Changed = i > 0 && now != last };
                last = now;
            }
        }
    }
}
