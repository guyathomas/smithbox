using System.Collections;
using System.Collections.Concurrent;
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

namespace Smithbox.Parity.RendererMeshProxiesFixtures;

/// <summary>
/// What MeshRenderableProxy puts into a scene for made-up meshes: the descriptions of the pipelines, the draws, the instances, and what
/// is visible. Nothing is drawn, so all pipelines are built from the same small shader under the name of the one they should have. It
/// needs a Vulkan device (a software one will do).
///
/// cases.jsonl has one case on each line, and pipelines.jsonl the pipelines that they name by their number. Floats are given as their bits.
/// </summary>
public sealed class RendererMeshProxies : IFixtureGenerator
{
    public string Crate => "sb-render";

    private const BindingFlags Hidden = BindingFlags.Instance | BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public;
    private const int CaseCount = 260;
    private const uint InstanceSize = 96, RecordSize = 48;
    private const uint Lightmap = 77;
    private const string MaterialName = "C[A]_One";
    private static readonly string Natives = Path.Join(AppContext.BaseDirectory, "runtimes", "linux-x64", "native");

    private static readonly string[] Shaders =
    [
        @"FlverShader\FlverShader", @"FlverShader\FlverShader_blend", @"FlverShader\FlverShader_blendmask", @"FlverShader\FlverShader_blend_uv3",
        @"FlverShader\FlverShader_blendmask_uv3", @"FlverShader\FlverShader_deform", @"FlverShader\FlverShader_deform_blend"
    ];

    private static readonly Type Cache = typeof(SceneRenderer).Assembly.GetType("StudioCore.Renderer.StaticResourceCache", true);

    private readonly Random _random = new(1);
    private readonly List<string> _pipelines = [];

    private static T Blank<T>() => (T)Blank(typeof(T));

    private static object Blank(Type type)
    {
        var made = RuntimeHelpers.GetUninitializedObject(type);
        GC.SuppressFinalize(made);
        return made;
    }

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

    private static object Get(object target, string name) => Field(target.GetType(), name).GetValue(target);

    private static uint Bits(float value) => BitConverter.SingleToUInt32Bits(value);

    private static uint[] Words(Matrix4x4 m) => Enumerable.Range(0, 16).Select(i => Bits(m[i / 4, i % 4])).ToArray();

    private static uint[] Words(BoundingBox b) => new[] { b.Min.X, b.Min.Y, b.Min.Z, b.Max.X, b.Max.Y, b.Max.Z }.Select(Bits).ToArray();

    private float Range(float from, float to) => from + (float)_random.NextDouble() * (to - from);

    private bool Chance(double chance) => _random.NextDouble() < chance;

    private T OneOf<T>(params T[] values) => values[_random.Next(values.Length)];

    private Vector3 Vector(float from, float to) => new(Range(from, to), Range(from, to), Range(from, to));

    private Matrix4x4 Place(float reach) => Matrix4x4.CreateScale(Vector(0.5f, 2)) *
        Matrix4x4.CreateFromYawPitchRoll(Range(-3, 3), Range(-1, 1), Range(-3, 3)) * Matrix4x4.CreateTranslation(Vector(-reach, reach));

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
        SeedShaders();

        var cases = Enumerable.Range(0, CaseCount).Select(number => JsonSerializer.Serialize(Case(number)) + "\n");
        fixtures.Bytes("mesh_proxies/cases.jsonl", Encoding.ASCII.GetBytes(string.Concat(cases)));
        fixtures.Bytes("mesh_proxies/pipelines.jsonl", Encoding.ASCII.GetBytes(string.Concat(_pipelines.Select(pipeline => pipeline + "\n"))));
    }

    /// <summary>Has the same shaders found under each name that a mesh can ask for</summary>
    private static void SeedShaders()
    {
        var sets = (IDictionary)Field(Cache, "s_shaderSets").GetValue(null);
        var device = SceneRenderer.Device;
        var names = Shaders.Append("SimpleFlver").Append("Collision").Append("NavSolid")
            .SelectMany(name => new[] { "", "_selected", "_focus" }.Select(look => name + look)).SelectMany(name => new[] { name, name + "_wire" });
        foreach (var name in names.Append("SimpleFlver_Outline").Append(@"FlverShader\FlverShader_deform_outline"))
        {
            var (vertex, fragment) = ShaderHelper.LoadSPIRV(device, SceneRenderer.Factory, "Collision");
            vertex.Name = name + "-Vertex";
            sets[new ShaderSetCacheKey(name, ShaderHelper.GetSpecializations(device))] = (vertex, fragment);
        }
    }

    /// <summary>A mesh of neither a model nor collision, as those of the navmeshes and markers</summary>
    private sealed class Other : MeshProvider
    {
        public BoundingBox Box;
        public VertexIndexBufferAllocator.VertexIndexBufferHandle Geometry;
        public int[] Indices;
        public bool Transparent, Writes, Lines, Selected, Replaces;
        public VkCullModeFlags Cull;

        public override MeshLayoutType LayoutType => MeshLayoutType.LayoutCollision;
        public override VertexLayoutDescription LayoutDescription => CollisionLayout.Layout;
        public override BoundingBox Bounds => Box;
        public override VertexIndexBufferAllocator.VertexIndexBufferHandle GeometryBuffer => Geometry;
        public override GPUBufferAllocator.GPUBufferHandle MaterialBuffer => null;
        public override string ShaderName => "NavSolid";
        public override SpecializationConstant[] SpecializationConstants => [];
        public override VkCullModeFlags CullMode => Cull;
        public override VkPrimitiveTopology Topology => Lines ? VkPrimitiveTopology.LineList : VkPrimitiveTopology.TriangleList;
        public override BlendStateDescription BlendState => Transparent ? BlendStateDescription.SingleAlphaBlend : BlendStateDescription.SingleOverrideBlend;
        public override bool DepthWrite => Writes;
        public override bool IsTransparent => Transparent;
        public override bool Is32Bit => true;
        public override int IndexOffset => Indices[0];
        public override int IndexCount => Indices[1];
        public override uint VertexSize => 28;
        public override bool UseSelectedShader => Selected;
        public override bool SelectedUseBackface => !Replaces;
        public override bool SelectedRenderBaseMesh => !Replaces;
        public override bool HasMeshData() => true;
    }

    private static ResourceHandle<T> Loaded<T>(T resource) where T : class, IResource, IDisposable, new()
    {
        var handle = new ResourceHandle<T>(null, "mesh");
        Set(handle, "Resource", resource);
        Set(handle, "IsLoaded", true);
        return handle;
    }

    private object Case(int number)
    {
        var kind = (number % 13) switch { < 8 => "Model", 8 => "PlainModel", < 11 => "Collision", _ => "Other" };
        var isModel = kind is "Model" or "PlainModel";
        var isOverlay = number % 7 == 6;
        var stride = kind switch { "Collision" => CollisionLayout.SizeInBytes, "Other" => 28u, _ => 32u };
        var wide = !isModel || Chance(0.3);
        // In vertices and indices of the buffer
        uint[] geometry = [(uint)_random.Next(1000), (uint)_random.Next(500) * 4];
        var indices = new[] { isModel || kind == "Other" ? _random.Next(100) * 3 : 0, _random.Next(1, 100) * 3 };
        var bounds = new BoundingBox(Vector(-5, 0), Vector(0, 5));
        var local = isModel && Chance(0.6) ? Place(2) : Matrix4x4.Identity;
        var buffer = Blank<VertexIndexBufferAllocator.VertexIndexBuffer>();
        Set(buffer, "AllocStatus", VertexIndexBufferAllocator.VertexIndexBuffer.Status.Resident);
        var handle = Blank<VertexIndexBufferAllocator.VertexIndexBufferHandle>();
        Set(handle, "_buffer", buffer);
        Set(handle, "VAllocationStart", geometry[0] * stride);
        Set(handle, "IAllocationStart", geometry[1] * (wide ? 4u : 2));

        var shader = kind switch { "Model" => Shaders[_random.Next(Shaders.Length)], "PlainModel" => "SimpleFlver", "Collision" => "Collision", _ => "NavSolid" };
        var blending = isModel && Chance(0.4) ? OneOf(MaterialBlending.Alpha, MaterialBlending.Add, MaterialBlending.Subtract, MaterialBlending.Multiply) : MaterialBlending.Opaque;
        var (writes, culls, cullNone, decal, strip, neverDrawn) = (Chance(0.8), Chance(0.6), Chance(0.2), isModel && Chance(0.2), isModel && Chance(0.4), isModel && Chance(0.05));
        var (glows, lightmapped, record, bones) = (isModel && Chance(0.3), isModel && Chance(0.5), (uint)_random.Next(1, 1000), isModel && Chance(0.3));
        var constants = new[] { (Id: 5u, Is: true), (Id: 6u, Is: false), (Id: 12u, Is: true) }.Where(_ => isModel && Chance(0.5)).ToArray();
        var (transparent, lines, hasSelected, replaces) = (Chance(0.4), Chance(0.3), Chance(0.7), Chance(0.4));
        const uint firstBone = 21;

        MeshProvider provider;
        if (isModel)
        {
            var definition = Blank<StudioCore.Renderer.MaterialDefinition>();
            Set(definition, "CullNone", cullNone);
            Set(definition, "Magma", glows ? Blank<MaterialResolvedMagma>() : null);
            var material = Blank<FlverResource.FlverMaterial>();
            var data = default(Material);
            data.emissiveTex = 2;
            foreach (var (name, value) in new (string, object)[]
                     {
                         ("ShaderName", shader), ("Blending", blending), ("DepthWrite", writes), ("MeshDecal", decal), ("NeverDrawn", neverDrawn), ("Definition", definition),
                         ("UsesLightmap", lightmapped), ("MaterialName", MaterialName), ("VertexLayout", CollisionLayout.Layout), ("VertexSize", stride), ("MaterialData", data),
                         ("MaterialBuffer", new GPUBufferAllocator.GPUBufferHandle(null, record * RecordSize, RecordSize)),
                         ("SpecializationConstants", constants.Select(constant => new SpecializationConstant(constant.Id, constant.Is)).ToList())
                     })
                Set(material, name, value);
            GC.SuppressFinalize(material.MaterialBuffer!);
            var mesh = new FlverResource.FlverSubmesh { LocalTransform = local, Bounds = bounds, GeomBuffer = handle, Material = material };
            mesh.MeshFacesets.Add(new() { IndexOffset = indices[0], IndexCount = indices[1], BackfaceCulling = culls, IsTriangleStrip = strip, Is32Bit = wide });
            var resource = Blank<FlverResource>();
            resource.GPUMeshes = [mesh];
            if (bones)
            {
                var matrices = new GPUBufferAllocator.GPUBufferHandle(null, firstBone * 64, 64);
                GC.SuppressFinalize(matrices);
                Set(resource, "StaticBoneBuffer", matrices);
            }
            provider = new FlverSubmeshProvider(Loaded(resource), 0);
        }
        else if (kind == "Collision")
        {
            RenderSettings.Viewport.Viewport_Collision_Opacity = transparent ? 0.5f : 1;
            writes = !transparent;
            culls = false;
            var resource = Blank<HavokCollisionResource>();
            resource.GPUMeshes = [new CollisionSubmesh { IndexCount = indices[1], VertexCount = 3, GeomBuffer = handle, Bounds = bounds }];
            Set(resource, "FrontFace", VkFrontFace.CounterClockwise);
            provider = new CollisionSubmeshProvider(Loaded(resource), 0);
        }
        else
        {
            provider = new Other
            {
                Box = bounds, Geometry = handle, Indices = indices, Transparent = transparent, Writes = writes, Lines = lines, Selected = hasSelected, Replaces = replaces,
                Cull = culls ? VkCullModeFlags.Back : VkCullModeFlags.None
            };
        }

        var (selected, focus, outlines) = (Chance(0.35), Chance(0.25), Chance(0.7));
        var (visible, filter, casts, receives) = (Chance(0.85), OneOf(RenderFilter.All, RenderFilter.MapPiece, RenderFilter.Collision), Chance(0.8), Chance(0.8));
        var opacity = Chance(0.3) ? OneOf(0, 0.25f, 0.7f) : 1;
        Vector4? tint = Chance(0.3) ? new Vector4(Vector(0, 2), Range(0, 1)) : null;
        Vector4? hitColor = kind == "Collision" && Chance(0.5) ? new Vector4(Vector(0, 1), 1) : null;
        var lightSet = (byte)(Chance(0.3) ? _random.Next(1, 4) : 0);
        var lightmap = OneOf("None", "Other", "Found");
        var (world, attach) = (Place(100), Chance(0.4) ? Place(3) : Matrix4x4.Identity);
        var instances = Chance(0.15) ? Enumerable.Range(0, _random.Next(1, 5)).Select(_ => Place(20)).ToArray() : null;
        var animator = isModel && Chance(0.3) ? Animator() : null;

        RenderSettings.Viewport.Viewport_Enable_Selection_Outline = outlines;
        RenderSettings.Viewport.Viewport_Collision_Color_By_Hit_Filter = hitColor != null;
        RenderSettings.Viewport.Viewport_Collision_Hit_Filter_Colors.Clear();
        if (hitColor is { } color)
            RenderSettings.Viewport.Viewport_Collision_Hit_Filter_Colors[(string)typeof(CollisionHitFilterColors).GetMethod("Key", Hidden)!
                .Invoke(null, [typeof(CollisionHitFilterColors).GetProperty("CurrentGame", Hidden)!.GetValue(null), 8])!] = color;

        var scene = new RenderScene();
        var set = isOverlay ? scene.OverlayRenderables : scene.OpaqueRenderables;
        // So that the number of the renderable isn't always 0
        for (var i = 0; i < number % 3; i++)
        {
            var parameters = new MeshDrawParametersComponent();
            set.CreateMesh(ref bounds, ref parameters);
        }
        var proxy = new MeshRenderableProxy(set, provider, autoregister: false);
        GC.SuppressFinalize(proxy);
        if (instances != null)
            proxy.InstanceTransforms = instances;
        LightmapBinding binding = null;
        if (lightmap != "None")
        {
            binding = new LightmapBinding();
            binding.Add(lightmap == "Found" ? MaterialName.ToUpperInvariant() : "Other", Lightmap);
        }
        foreach (var (name, value) in new (string, object)[]
                 {
                     ("_registered", true), ("_world", world), ("_attachTransform", attach), ("_visible", visible), ("_drawfilter", filter), ("_renderOutline", selected),
                     ("_renderFocusGhost", focus), ("_castsShadow", casts), ("_receivesShadow", receives), ("_opacity", opacity), ("_tint", tint),
                     ("_hitFilter", hitColor != null ? 8 : null), ("_lightSet", lightSet), ("_lightmap", binding), ("_animator", animator)
                 })
            Set(proxy, name, value);

        var commands = SceneRenderer.Factory.CreateCommandList(QueueType.Graphics);
        proxy.ConstructRenderables(SceneRenderer.Device, commands, null);
        var slot = proxy._worldBuffer;
        var allocator = instances != null ? SceneRenderer.GrassInstanceAllocator.Value : SceneRenderer.UniformBufferAllocator;
        var staging = SceneRenderer.Factory.CreateBuffer(new BufferDescription(slot.AllocationSize, VkBufferUsageFlags.TransferDst, VmaMemoryUsage.Auto, VmaAllocationCreateFlags.Mapped));
        SceneRenderer.Device.SubmitCommands(commands);
        SceneRenderer.Device.WaitForIdle();
        commands = SceneRenderer.Factory.CreateCommandList(QueueType.Graphics);
        commands.CopyBuffer(allocator.BackingBuffer, slot.AllocationStart, staging, 0, slot.AllocationSize);
        SceneRenderer.Device.SubmitCommands(commands);
        SceneRenderer.Device.WaitForIdle();
        var mapped = SceneRenderer.Device.Map(staging, MapMode.Read);
        var bytes = new byte[slot.AllocationSize];
        Marshal.Copy(mapped.Data, bytes, 0, bytes.Length);
        SceneRenderer.Device.Unmap(staging);
        staging.Dispose();
        var words = MemoryMarshal.Cast<byte, uint>(bytes).ToArray();

        object pose = null;
        if (animator != null)
        {
            var isMoved = animator.TryGetMeshState(0, geometry[0], out var start, out var skin, out var moved);
            pose = isMoved ? new { FirstBone = start, Skin = skin, Transform = moved is { } m ? Words(m) : null } : throw new InvalidDataException("not posed");
        }

        return new
        {
            Kind = kind, Overlay = isOverlay, Shader = shader, Blending = blending.ToString(), DepthWrite = writes, Culls = culls, CullNone = cullNone, Decal = decal, Strip = strip,
            Wide = wide, NeverDrawn = neverDrawn, Glows = glows, Lightmapped = lightmapped, Material = isModel ? record : 0, Bones = bones ? firstBone : (uint?)null,
            Constants = constants.Select(constant => new { constant.Id, constant.Is }), Transparent = transparent, Lines = lines, HasSelectedLook = hasSelected, Replaces = replaces,
            Geometry = geometry, Indices = indices, Bounds = Words(bounds), Local = Words(local),
            Outlines = outlines, World = Words(world), Attach = Words(attach), Instances = instances?.Select(Words), Visible = visible, Filter = (int)filter,
            Selected = selected, OutOfFocus = focus, CastsShadow = casts, ReceivesShadow = receives, Opacity = opacity, Tint = Floats(tint), HitColor = Floats(hitColor),
            LightingSet = lightSet, Lightmap = lightmap, Pose = pose,
            Mesh = Renderable(set, proxy._renderable), Prepass = Renderable(set, proxy._depthPrepassRenderable),
            Outline = Renderable(set, proxy._selectionOutlineRenderable), Data = words.Chunk((int)InstanceSize / 4)
        };
    }

    private static float[] Floats(Vector4? v) => v is { } value ? [value.X, value.Y, value.Z, value.W] : null;

    /// <summary>One that moves its only mesh in one of the three ways there are</summary>
    private ModelAnimator Animator()
    {
        var mode = OneOf(MeshSkinMode.Skinned, MeshSkinMode.RigidNormalW, MeshSkinMode.RigidMesh);
        var animator = Blank<ModelAnimator>();
        Set(animator, "_rig", new ModelRig { NodeNames = ["a", "b"], Meshes = [new MeshRig { Mode = mode, NodeIndex = 1 }] });
        Set(animator, "_followedNodeWorld", new[] { Place(1), Place(1) });
        Set(animator, "_meshSkinStart", new[] { 40 });
        foreach (var (name, start) in new[] { ("_boneBuffer", 64u * 300), ("_skinBuffer", 16u * 50) })
        {
            var slot = new GPUBufferAllocator.GPUBufferHandle(null, start, 64);
            GC.SuppressFinalize(slot);
            Set(animator, name, slot);
        }
        return animator;
    }

    private object Renderable(MeshRenderables set, int slot)
    {
        if (slot == -1)
            return null;
        var draw = set.cDrawParameters[slot];
        var arguments = draw._indirectArgs;
        return new
        {
            Slot = slot, Bounds = Words(set.cBounds[slot]), Visible = set.cVisible[slot]._visible, Filter = (int)set.cSceneVis[slot]._renderFilter,
            IsTransparent = set.cBackToFront[slot], IsPrepass = set.cDepthPrepass[slot], HiddenInWireframe = set.cHiddenInWireframe[slot],
            Glows = set.cGlowSources[slot]?.MayGlow == true, Wide = draw._indexFormat == VkIndexType.Uint32,
            Grass = ReferenceEquals(draw._objectBuffer, SceneRenderer.GrassInstanceAllocator.Value),
            Draw = new[] { arguments.IndexCount, arguments.InstanceCount, arguments.FirstIndex, (uint)arguments.VertexOffset },
            Main = Description(set.cPipelines[slot]), Picking = Description(set.cSelectionPipelines[slot]), Shadow = Description(set.cShadowPipelines[slot]),
            Depth = Description(set.cDepthPipelines[slot]), Wireframe = set.cWireframePending[slot] ? Description(set.cWireframeDescriptions[slot]) : null
        };
    }

    private object Description(Pipeline pipeline)
    {
        if (pipeline == null)
            return null;
        var all = (ConcurrentDictionary<GraphicsPipelineDescription, Pipeline>)Field(Cache, "s_pipelines").GetValue(null);
        return Description(all.Single(pair => ReferenceEquals(pair.Value, pipeline)).Key);
    }

    /// <summary>The number of its line in the file of the pipelines</summary>
    private object Description(GraphicsPipelineDescription d)
    {
        // There are none where only the depth is drawn
        var blends = d.BlendState.AttachmentStates.DefaultIfEmpty().ToArray();
        var (color, others) = (blends[0], blends[1..]);
        if (others.Any(other => other.BlendEnabled))
            throw new InvalidDataException("A surface is blended.");
        var text = JsonSerializer.Serialize(new
        {
            Shader = d.ShaderSet.Shaders[0].Name[..^"-Vertex".Length],
            Constants = d.ShaderSet.Specializations.Select(constant => new { Id = constant.ID, Is = constant.Data != 0 }),
            Color = new[] { color.SourceColorFactor.ToString(), color.DestinationColorFactor.ToString(), color.ColorFunction.ToString() },
            Alpha = new[] { color.SourceAlphaFactor.ToString(), color.DestinationAlphaFactor.ToString(), color.AlphaFunction.ToString() },
            Writes = !color.ColorWriteDisabled, WritesOthers = others.Any(other => !other.ColorWriteDisabled),
            DepthTest = d.DepthStencilState.DepthTestEnabled, DepthWrite = d.DepthStencilState.DepthWriteEnabled, Compare = d.DepthStencilState.DepthComparison.ToString(),
            Cull = d.RasterizerState.CullMode.ToString(), Front = d.RasterizerState.FrontFace.ToString(),
            Bias = new[] { d.RasterizerState.DepthBiasConstant, d.RasterizerState.DepthBiasSlope }, Topology = d.PrimitiveTopology.ToString(),
            Targets = d.Outputs.ColorAttachments?.Length ?? 0
        });
        if (!_pipelines.Contains(text))
            _pipelines.Add(text);
        return _pipelines.IndexOf(text);
    }
}
