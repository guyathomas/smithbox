using System.Collections;
using System.Collections.Concurrent;
using System.Drawing;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Text;
using System.Text.Json;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Renderer;
using Veldrid;
using Veldrid.Utilities;
using Vortice.Vulkan;

namespace Smithbox.Parity.RendererDebugPrimitivesFixtures;

/// <summary>
/// The shapes of the markers, what each kind of marker looks like for some settings, what DebugPrimitiveRenderableProxy puts into a scene,
/// and the shapes of lights. Nothing is drawn, so all pipelines are built from the same small shader under the name of the one they should
/// have. It needs a Vulkan device (a software one will do). Floats are given as their bits.
/// </summary>
public sealed class RendererDebugPrimitives : IFixtureGenerator
{
    public string Crate => "sb-render";

    private const BindingFlags Hidden = BindingFlags.Instance | BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public;
    private static readonly string Natives = Path.Join(AppContext.BaseDirectory, "runtimes", "linux-x64", "native");
    private static readonly Type Cache = typeof(SceneRenderer).Assembly.GetType("StudioCore.Renderer.StaticResourceCache", true);

    private readonly Random _random = new(1);

    private static object Blank(Type type)
    {
        var made = RuntimeHelpers.GetUninitializedObject(type);
        GC.SuppressFinalize(made);
        return made;
    }

    private static T Blank<T>() => (T)Blank(typeof(T));

    private static FieldInfo Field(Type type, string name)
    {
        for (var at = type; at != null; at = at.BaseType)
        {
            if ((at.GetField(name, Hidden) ?? at.GetField($"<{name}>k__BackingField", Hidden)) is { } field)
                return field;
        }
        throw new MissingFieldException(type.Name, name);
    }

    private static void Set(object target, string name, object value) => Field(target.GetType(), name).SetValue(target, value);

    private static T Get<T>(object target, string name) => (T)Field(target.GetType(), name).GetValue(target);

    private static uint Bits(float value) => BitConverter.SingleToUInt32Bits(value);

    private static uint[] Words(Matrix4x4 m) => Enumerable.Range(0, 16).Select(i => Bits(m[i / 4, i % 4])).ToArray();

    private static uint[] Words(BoundingBox b) => new[] { b.Min.X, b.Min.Y, b.Min.Z, b.Max.X, b.Max.Y, b.Max.Z }.Select(Bits).ToArray();

    private static int[] Rgba(Color color) => [color.R, color.G, color.B, color.A];

    private float Range(float from, float to) => from + (float)_random.NextDouble() * (to - from);

    private bool Chance(double chance) => _random.NextDouble() < chance;

    private T OneOf<T>(params T[] values) => values[_random.Next(values.Length)];

    private Vector3 Vector(float from, float to) => new(Range(from, to), Range(from, to), Range(from, to));

    private Color AnyColor() => Color.FromArgb(_random.Next(256), _random.Next(256), _random.Next(256), _random.Next(256));

    private Matrix4x4 Place(float reach) => Matrix4x4.CreateScale(Vector(0.5f, 2)) *
        Matrix4x4.CreateFromYawPitchRoll(Range(-3, 3), Range(-1, 1), Range(-3, 3)) * Matrix4x4.CreateTranslation(Vector(-reach, reach));

    private static void Lines(Fixtures fixtures, string name, IEnumerable<object> lines) =>
        fixtures.Bytes($"debug_primitives/{name}.jsonl", Encoding.ASCII.GetBytes(string.Concat(lines.Select(line => JsonSerializer.Serialize(line) + "\n"))));

    public void Generate(Fixtures fixtures)
    {
        AssemblyLoadContext.Default.ResolvingUnmanagedDll += (_, name) =>
            NativeLibrary.TryLoad(Path.Join(Natives, $"lib{name}.so"), out var library) ? library : 0;
        CFG.Current = new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        var device = GraphicsDevice.CreateVulkan(new GraphicsDeviceOptions(false) { PreferStandardClipSpaceYDirection = true });
        // For the overlay, which goes on the window
        var swapchain = Blank<Swapchain>();
        var window = Blank(Field(typeof(Swapchain), "_framebuffer").FieldType);
        Set(window, "_outputDescription", new OutputDescription(new OutputAttachmentDescription(VkFormat.D32Sfloat), new OutputAttachmentDescription(VkFormat.B8G8R8A8Unorm)));
        Set(swapchain, "_framebuffer", window);
        Set(device, "_mainSwapchain", swapchain);
        SceneRenderer.Initialize(device);
        var sets = (IDictionary)Field(Cache, "s_shaderSets").GetValue(null)!;
        foreach (var name in new[] { "DebugWire", "ViewportGrid" })
        {
            var (vertex, fragment) = ShaderHelper.LoadSPIRV(device, SceneRenderer.Factory, "Collision");
            vertex.Name = name;
            sets[new ShaderSetCacheKey(name, ShaderHelper.GetSpecializations(device))] = (vertex, fragment);
        }

        RenderSettings.Viewport.DummyMeshSize = 0.07f;
        RenderSettings.Viewport.NodeMeshSize = 0.03f;
        RenderableHelper.InitializeDebugMeshes();
        Lines(fixtures, "shapes", Shapes());
        Lines(fixtures, "markers", Enumerable.Range(0, 3).Select(Markers));
        Lines(fixtures, "proxies", Enumerable.Range(0, 160).Select(Proxy));
        Lines(fixtures, "lights", Enumerable.Range(0, 60).Select(_ => Light()));
    }

    private static object Shape(string name, DbgPrim prim)
    {
        var vertices = Get<List<VertexPositionColorNormal>>(prim, "Vertices");
        var points = Get<List<short>>(prim, "Indices").Select(index => vertices[(ushort)index].Position);
        return new
        {
            Name = name, Lines = prim.Topology == VkPrimitiveTopology.LineList, Points = points.SelectMany(point => new[] { point.X, point.Y, point.Z }).Select(Bits),
            Bounds = Words(prim.Bounds), Framing = Words(prim.FramingBounds)
        };
    }

    private IEnumerable<object> Shapes()
    {
        foreach (var field in typeof(RenderableHelper).GetFields(Hidden).Where(field => field.FieldType.IsAssignableTo(typeof(DbgPrim))))
            yield return Shape(field.Name, (DbgPrim)field.GetValue(null));
        yield return Shape("dome", new DbgPrimWireCapsulePart(true));
        yield return Shape("tube", new DbgPrimWireCapsulePart(false));
        yield return Shape("solid dome", new DbgPrimSolidCapsulePart(true));
        yield return Shape("solid tube", new DbgPrimSolidCapsulePart(false));
        yield return Shape("grid", new DbgPrimGridPlane());
        yield return Shape("cursor", new DbgPrimWireSphere(Transform.Default, 1.0f, Color.White, 8, 12));
        yield return Shape("joint", new DbgPrimSolidSphere(Transform.Default, 1f, Color.White, 6, 8));
        yield return Shape("lines", new DbgPrimLineBatch(Enumerable.Range(0, 20).Select(_ => (Vector(-9, 9), Vector(-9, 9))).ToList()));
        yield return Shape("triangles", new DbgPrimWallCells(Enumerable.Range(0, 20).Select(_ => (Vector(-9, 9), Vector(-9, 9), Vector(-9, 9))).ToList()));
    }

    /// <summary>All kinds of markers with the same settings, which are those of the program in the first line</summary>
    private object Markers(int number)
    {
        Dictionary<string, object> Settings(object settings)
        {
            var written = new Dictionary<string, object>();
            foreach (var field in settings.GetType().GetFields())
            {
                var isColor = field.FieldType == typeof(Vector3) && field.Name.EndsWith("Color");
                if (isColor && number > 0)
                    field.SetValue(settings, Vector(0, 1));
                if (field.Name.EndsWith("_Alpha") && field.FieldType == typeof(float) && number > 0)
                    field.SetValue(settings, Range(0, 100));
                if (isColor && field.GetValue(settings) is Vector3 color)
                    written[field.Name] = new { color.X, color.Y, color.Z };
                else if (field.FieldType == typeof(float))
                    written[field.Name] = field.GetValue(settings);
            }
            return written;
        }
        var (viewport, graphics) = (Settings(RenderSettings.Viewport), Settings(RenderSettings.Graphics));

        var scene = new RenderScene();
        var color = Color.FromArgb(200, 17, 140, 251);
        var edge = new Vector3(17, 140, 251);
        var shapes = typeof(RenderableHelper).GetFields(Hidden).Where(field => field.FieldType.IsAssignableTo(typeof(DbgPrim))).ToArray();
        var markers = new Dictionary<string, object>();
        void Add(string name, DebugPrimitiveRenderableProxy proxy)
        {
            GC.SuppressFinalize(proxy);
            var prim = Get<IDbgPrim>(proxy, "_debugPrimitive");
            markers[name] = new
            {
                Shape = shapes.Single(field => ReferenceEquals(field.GetValue(null), prim)).Name,
                InOverlay = ReferenceEquals(Get<MeshRenderables>(proxy, "_renderablesSet"), scene.OverlayRenderables),
                Color = Rgba(proxy.BaseColor), Highlight = Rgba(proxy.HighlightedColor), proxy.Visible, proxy.Pickable, Translucent = proxy.RenderTranslucent,
                OnTop = proxy.RenderOverlay, Others = proxy.RenderOccludedOnly || proxy.RenderBeforeTranslucents || !proxy.LocalShape.IsIdentity
            };
        }
        Add("BoxRegion", RenderableHelper.GetBoxRegionProxy(scene));
        Add("BoxRegionFill", RenderableHelper.GetBoxRegionFillProxy(scene));
        Add("CylinderRegion", RenderableHelper.GetCylinderRegionProxy(scene));
        Add("CylinderRegionFill", RenderableHelper.GetCylinderRegionFillProxy(scene));
        Add("SphereRegion", RenderableHelper.GetSphereRegionProxy(scene));
        Add("SphereRegionFill", RenderableHelper.GetSphereRegionFillProxy(scene));
        Add("PointRegion", RenderableHelper.GetPointRegionProxy(scene));
        Add("PointRegionFill", RenderableHelper.GetPointRegionFillProxy(scene));
        Add("Part", RenderableHelper.GetDefaultBoxProxy(scene));
        Add("PartFill", RenderableHelper.GetDefaultBoxFillProxy(scene));
        Add("Enemy", RenderableHelper.GetEnemyBoxProxy(scene));
        Add("EnemyFill", RenderableHelper.GetEnemyBoxFillProxy(scene));
        Add("Player", RenderableHelper.GetPlayerBoxProxy(scene));
        Add("PlayerFill", RenderableHelper.GetPlayerBoxFillProxy(scene));
        Add("Interactable", RenderableHelper.GetInteractableSphereProxy(scene));
        Add("InteractableFill", RenderableHelper.GetInteractableSphereFillProxy(scene));
        Add("SpeedTree", RenderableHelper.GetSpeedTreeProxy(scene));
        Add("PointLight", RenderableHelper.GetPointLightProxy(scene));
        Add("SpotLight", RenderableHelper.GetSpotLightProxy(scene));
        Add("DirectionalLight", RenderableHelper.GetDirectionalLightProxy(scene));
        Add("PointLightPlace", RenderableHelper.GetLightMarkerProxy(scene, BTL.LightType.Point));
        Add("SpotLightPlace", RenderableHelper.GetLightMarkerProxy(scene, BTL.LightType.Spot));
        Add("DirectionalLightPlace", RenderableHelper.GetLightMarkerProxy(scene, BTL.LightType.Directional));
        Add("LightFill", RenderableHelper.GetLightFillProxy(scene));
        Add("LightProbe", RenderableHelper.GetLightProbeSphereProxy(scene));
        Add("Dummy", RenderableHelper.GetDummyPolyRegionProxy(scene));
        Add("Bone", RenderableHelper.GetBonePointProxy(scene));
        Add("AutoInvadePoint", RenderableHelper.GetAutoInvadeSphereProxy(scene));
        Add("LevelConnector", RenderableHelper.GetLevelConnectorSphereProxy(scene));
        Add("MultiplayerWall", RenderableHelper.GetMultiPlayerWallProxy(scene));
        Add("MultiplayerWallFill", RenderableHelper.GetMultiPlayerWallFillProxy(scene));
        Add("MapLimit", RenderableHelper.GetMapLimitEdgeProxy(scene));
        Add("MapLimitFill", RenderableHelper.GetMapLimitEdgeFillProxy(scene));
        Add("FogVolume", RenderableHelper.GetFogVolumeWireProxy(scene));
        Add("FogVolumeFill", RenderableHelper.GetFogVolumeFillProxy(scene));
        Add("Placement", RenderableHelper.GetPlacementOrbProxy(scene));
        Add("EdgeStart", RenderableHelper.GetEdgePoint_Start(scene));
        Add("EdgeEnd", RenderableHelper.GetEdgePoint_End(scene));
        Add("EdgePull", RenderableHelper.GetEdgePoint_Pull(scene));
        Add("Edge", RenderableHelper.GetEdgeMarkerWireProxy(scene, false, edge, false));
        Add("EdgeOnTop", RenderableHelper.GetEdgeMarkerWireProxy(scene, true, edge, true));
        Add("EdgeFill", RenderableHelper.GetEdgeMarkerFillProxy(scene, false, edge));
        Add("EdgeCylinderFill", RenderableHelper.GetEdgeMarkerFillProxy(scene, true, edge));
        Add("Detection", RenderableHelper.GetDetectionSphereProxy(scene, color));
        Add("DetectionFill", RenderableHelper.GetDetectionSphereFillProxy(scene, color));
        Add("UnitBox", RenderableHelper.GetUnitBoxWireProxy(scene, color));
        Add("UnitBoxFill", RenderableHelper.GetUnitBoxFillProxy(scene, color));
        return new { Viewport = viewport, Graphics = graphics, Color = Rgba(color)[..3], Markers = markers };
    }

    private object Proxy(int number)
    {
        var kind = (number % 4) switch { < 2 => "Lines", 2 => "Triangles", _ => "Grid" };
        var points = Enumerable.Range(0, 6).Select(_ => Vector(-5, 5)).ToArray();
        DbgPrim prim = kind switch
        {
            "Lines" => new DbgPrimLineBatch([(points[0], points[1]), (points[2], points[3]), (points[4], points[5])]),
            "Triangles" => new DbgPrimWallCells([(points[0], points[1], points[2]), (points[3], points[4], points[5])]),
            _ => new DbgPrimGridPlane()
        };
        var buffer = Blank<VertexIndexBufferAllocator.VertexIndexBuffer>();
        Set(buffer, "AllocStatus", VertexIndexBufferAllocator.VertexIndexBuffer.Status.Resident);
        var handle = Blank<VertexIndexBufferAllocator.VertexIndexBufferHandle>();
        Set(handle, "_buffer", buffer);
        Set(handle, "IAllocationSize", (uint)Get<List<short>>(prim, "Indices").Count * 2);
        Set(prim, "GeometryBuffer", handle);

        var isOverlay = number % 5 == 4;
        var scene = new RenderScene();
        var set = isOverlay ? scene.OverlayRenderables : scene.OpaqueRenderables;
        // So that the number of the renderable isn't always 0
        for (var i = 0; i < number % 3; i++)
        {
            var (bounds, parameters) = (new BoundingBox(), new MeshDrawParametersComponent());
            set.CreateMesh(ref bounds, ref parameters);
        }
        var proxy = new DebugPrimitiveRenderableProxy(set, prim, autoregister: false);
        GC.SuppressFinalize(proxy);
        proxy.World = Place(100);
        proxy.LocalShape = Chance(0.5) ? Place(3) : Matrix4x4.Identity;
        (proxy.BaseColor, proxy.HighlightedColor) = (AnyColor(), AnyColor());
        (proxy.GridCells, proxy.GridFadeDistance, proxy.GridAxisLines) = (Range(0, 100), Range(0, 1000), Chance(0.5));
        (proxy.GridMajorInterval, proxy.GridOffset, proxy.GridLineWidth) = (OneOf(0, 10, 70000), new(_random.Next(-9, 9), _random.Next(-9, 9)), Range(0, 4));
        // The program doesn't let a click on a grid select anything, by turning this off
        proxy.Pickable = kind != "Grid" && Chance(0.6);
        (proxy.Visible, proxy.DrawFilter) = (Chance(0.8), OneOf(RenderFilter.All, RenderFilter.Region));
        (proxy.RenderSelectionOutline, proxy.RenderFocusGhost) = (Chance(0.3), Chance(0.3));
        (proxy.RenderTranslucent, proxy.RenderBeforeTranslucents, proxy.RenderOccludedOnly) = (Chance(0.5), Chance(0.3), Chance(0.3));
        // Setting it to false also turns it on
        if (Chance(0.3))
            proxy.RenderOverlay = true;
        Set(proxy, "_registered", true);

        var commands = SceneRenderer.Factory.CreateCommandList(QueueType.Graphics);
        proxy.ConstructRenderables(SceneRenderer.Device, commands, null);
        SceneRenderer.Device.SubmitCommands(commands);
        SceneRenderer.Device.WaitForIdle();
        var slot = Get<int>(proxy, "_renderable");
        var draw = set.cDrawParameters[slot]._indirectArgs;
        var key = set.cRenderKeys[slot];
        var order = set.cBackToFront[slot] ? "Transparent" : key.Equals(new RenderKey(RenderKey.BackToFrontStart)) ? "BeforeTransparent"
            : key.Equals(new RenderKey(ulong.MaxValue)) ? "OnTop" : "Opaque";
        var material = Get<GPUBufferAllocator.GPUBufferHandle>(proxy, "_materialBuffer");
        return new
        {
            Kind = kind, Points = points.SelectMany(point => new[] { point.X, point.Y, point.Z }).Select(Bits), Overlay = isOverlay,
            World = Words(proxy.World), Shape = Words(proxy.LocalShape), Color = Rgba(proxy.BaseColor), Highlight = Rgba(proxy.HighlightedColor),
            Cells = Bits(proxy.GridCells), Fade = Bits(proxy.GridFadeDistance), AxisLines = proxy.GridAxisLines, Major = proxy.GridMajorInterval,
            Offset = new[] { proxy.GridOffset.X, proxy.GridOffset.Y }, Width = Bits(proxy.GridLineWidth),
            proxy.Pickable, proxy.Visible, Filter = (int)proxy.DrawFilter, Selected = proxy.RenderSelectionOutline, OutOfFocus = proxy.RenderFocusGhost,
            Translucent = proxy.RenderTranslucent, BeforeTranslucents = proxy.RenderBeforeTranslucents, OnlyHidden = proxy.RenderOccludedOnly, OnTop = proxy.RenderOverlay,
            Order = order, Bounds = Words(set.cBounds[slot]), WorldBounds = Words(proxy.GetBounds()), LocalBounds = Words(proxy.GetLocalBounds()), Framing = Words(proxy.GetFramingBounds()),
            SeenVisible = set.cVisible[slot]._visible, SeenFilter = (int)set.cSceneVis[slot]._renderFilter, draw.IndexCount, draw.InstanceCount, Slot = slot,
            Main = Description(set.cPipelines[slot]), Picking = Description(set.cSelectionPipelines[slot]),
            Instance = Read(SceneRenderer.UniformBufferAllocator, Get<GPUBufferAllocator.GPUBufferHandle>(proxy, "_worldBuffer")),
            Material = Read(SceneRenderer.MaterialBufferAllocator, material), MaterialIndex = material.AllocationStart / 32
        };
    }

    private static uint[] Read(GPUBufferAllocator allocator, GPUBufferAllocator.GPUBufferHandle slot)
    {
        var staging = SceneRenderer.Factory.CreateBuffer(new BufferDescription(slot.AllocationSize, VkBufferUsageFlags.TransferDst, VmaMemoryUsage.Auto, VmaAllocationCreateFlags.Mapped));
        var commands = SceneRenderer.Factory.CreateCommandList(QueueType.Graphics);
        commands.CopyBuffer(allocator.BackingBuffer, slot.AllocationStart, staging, 0, slot.AllocationSize);
        SceneRenderer.Device.SubmitCommands(commands);
        SceneRenderer.Device.WaitForIdle();
        var bytes = new byte[slot.AllocationSize];
        Marshal.Copy(SceneRenderer.Device.Map(staging, MapMode.Read).Data, bytes, 0, bytes.Length);
        SceneRenderer.Device.Unmap(staging);
        staging.Dispose();
        return MemoryMarshal.Cast<byte, uint>(bytes).ToArray();
    }

    private static object Description(Pipeline pipeline)
    {
        var all = (ConcurrentDictionary<GraphicsPipelineDescription, Pipeline>)Field(Cache, "s_pipelines").GetValue(null)!;
        var d = all.Single(pair => ReferenceEquals(pair.Value, pipeline)).Key;
        var (color, others) = (d.BlendState.AttachmentStates[0], d.BlendState.AttachmentStates[1..]);
        return new
        {
            Shader = d.ShaderSet.Shaders[0].Name, Constants = d.ShaderSet.Specializations.Select(constant => new[] { constant.ID, constant.Data }),
            Color = $"{color.SourceColorFactor} {color.DestinationColorFactor} {color.ColorFunction}",
            Alpha = $"{color.SourceAlphaFactor} {color.DestinationAlphaFactor} {color.AlphaFunction}", color.BlendEnabled,
            WritesOthers = others.Any(other => !other.ColorWriteDisabled), Targets = d.Outputs.ColorAttachments.Length,
            DepthTest = d.DepthStencilState.DepthTestEnabled, DepthWrite = d.DepthStencilState.DepthWriteEnabled, Compare = d.DepthStencilState.DepthComparison.ToString(),
            Cull = d.RasterizerState.CullMode.ToString(), Bias = new[] { d.RasterizerState.DepthBiasConstant, d.RasterizerState.DepthBiasSlope },
            Topology = d.PrimitiveTopology.ToString()
        };
    }

    private object Light()
    {
        var light = new BTL.Light
        {
            Type = OneOf(BTL.LightType.Point, BTL.LightType.Spot, BTL.LightType.Spot, BTL.LightType.Directional),
            Radius = OneOf(0, Range(0, 0.2f), Range(0, 50)), HorizontalFov = OneOf(0, 180, Range(0, 180), -30), VerticalFov = OneOf(0, 180, Range(0, 180))
        };
        return new
        {
            Kind = light.Type.ToString(), Radius = Bits(light.Radius), Horizontal = Bits(light.HorizontalFov), Vertical = Bits(light.VerticalFov),
            Shape = Words(RenderableHelper.GetLightShape(light))
        };
    }
}
