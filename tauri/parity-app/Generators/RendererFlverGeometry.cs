using System.Collections;
using System.Numerics;
using System.Reflection;
using System.Reflection.Emit;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Text;
using System.Text.Json;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Renderer;
using Veldrid;
using Vortice.Vulkan;

namespace Smithbox.Parity.RendererFlverGeometryFixtures;

/// <summary>
/// The vertices and indices FlverResource makes of random models: of FLVER2s once from the file (LoadInternalFast) and once from the
/// object (LoadInternal), and of FLVER0s. Then the vertex layouts of the shaders.
///
/// cases.jsonl has the cases, and data.bin the files and results that they name with their first byte and their length.
/// </summary>
/// <remarks>
/// The loads themselves make materials out of definitions and textures, so this repeats what they do around ProcessMesh. The materials
/// are empty but for what the vertices depend on. The memory for the vertices needs a Vulkan device, which can be a software one.
/// </remarks>
public sealed class RendererFlverGeometry : IFixtureGenerator
{
    public string Crate => "sb-render";

    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Static | BindingFlags.Instance;
    private const int CasesPerKind = 8;

    private static readonly Type Resource = typeof(FlverResource);

    /// <summary>The version of each game's models</summary>
    private static readonly (ProjectType Game, int Version, bool BigEndian)[] Kinds =
    [
        (ProjectType.DS1, 0x2000C, true), (ProjectType.DS1R, 0x2000D, false), (ProjectType.DS2S, 0x20010, false), (ProjectType.BB, 0x20013, false),
        (ProjectType.DS3, 0x20014, false), (ProjectType.SDT, 0x2001A, false), (ProjectType.ER, 0x2001A, false), (ProjectType.AC6, 0x2001B, false),
        (ProjectType.NR, 0x20021, false)
    ];

    private readonly MemoryStream _data = new();
    private readonly StringBuilder _cases = new();
    private Random _random;
    private ProjectEntry _project;

    public void Generate(Fixtures fixtures)
    {
        var natives = Path.Join(AppContext.BaseDirectory, "runtimes", "linux-x64", "native");
        AssemblyLoadContext.Default.ResolvingUnmanagedDll += (_, name) =>
            NativeLibrary.TryLoad(Path.Join(natives, $"lib{name}.so"), out var library) ? library : 0;
        CFG.Current = new CFG();
        Startup.Current = new Startup { SetProgramLanguage = true, Program_Language = "Test Language" };
        StudioCore.Smithbox.SbLoggerFactory = LoggerFactory.Create(_ => { });
        StudioCore.Smithbox.Orchestrator = (ProjectOrchestrator)RuntimeHelpers.GetUninitializedObject(typeof(ProjectOrchestrator));

        var device = GraphicsDevice.CreateVulkan(new GraphicsDeviceOptions(false));
        SetStatic(typeof(SceneRenderer), "Device", device);
        SetStatic(typeof(SceneRenderer), "GeometryBufferAllocator", new VertexIndexBufferAllocator(device, 1 << 26, 1 << 26));

        foreach (var (game, version, bigEndian) in Kinds)
        {
            Open(game);
            for (var number = 0; number < CasesPerKind; number++)
            {
                _random = new Random(version * 100 + (int)game * 10_000 + number);
                Flver2Case(game, version, bigEndian, number, false);
            }
            if (game is ProjectType.ER or ProjectType.NR)
            {
                for (var number = 0; number < 4; number++)
                    Flver2Case(game, version, bigEndian, number, true);
            }
        }

        Open(ProjectType.DES);
        for (var number = 0; number < CasesPerKind * 2; number++)
        {
            _random = new Random(number);
            Flver0Case(number);
        }

        fixtures.Bytes("flver_geometry/cases.jsonl", Encoding.UTF8.GetBytes(_cases.ToString()));
        fixtures.Bytes("flver_geometry/data.bin", _data.ToArray());
        fixtures.Bytes("flver_geometry/layouts.json", JsonSerializer.SerializeToUtf8Bytes(Enum.GetValues<MeshLayoutType>().ToDictionary(t => t.ToString(), t => new
        {
            Size = MeshLayoutUtils.GetLayoutVertexSize(t),
            Elements = MeshLayoutUtils.GetLayoutDescription(t).Elements.Select(e => e.Format.ToString())
        }), new JsonSerializerOptions { WriteIndented = true }));
    }

    private void Open(ProjectType game)
    {
        _project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game, ProjectPath = "", DataPath = "" } };
        StudioCore.Smithbox.Orchestrator.SelectedProject = _project;
    }

    ///------------------------------------------------------------
    /// Reflection
    ///------------------------------------------------------------
    private static void SetStatic(Type type, string name, object value)
    {
        if (type.GetField(name, Hidden) is { } field)
            field.SetValue(null, value);
        else
            type.GetProperty(name, Hidden).SetValue(null, value);
    }

    private static void Set(object of, string name, object value)
    {
        if (of.GetType().GetField(name, Hidden) is { } field)
            field.SetValue(of, value);
        else
            of.GetType().GetProperty(name, Hidden).SetValue(of, value);
    }

    private static T Get<T>(object of, string name) => of.GetType().GetField(name, Hidden) is { } field
        ? (T)Convert.ChangeType(field.GetValue(of), typeof(T))
        : (T)of.GetType().GetProperty(name, Hidden).GetValue(of);

    /// <summary>A list of one of the structures the resource reads its file into</summary>
    private static Array Read(string type, int count, Func<object[]> arguments)
    {
        var element = Resource.GetNestedType(type, Hidden);
        var constructor = element.GetConstructors(Hidden).First(c => !c.IsStatic && c.GetParameters().Length > 0);
        var list = Array.CreateInstance(element, count);
        for (var i = 0; i < count; i++)
            list.SetValue(constructor.Invoke(arguments()), i);
        return list;
    }

    private delegate void ProcessFileMesh(FlverResource resource, Array meshes, int mesh, BinaryReaderEx br, int version, Array buffers, Array layouts, Array faceSets, FlverResource.FlverSubmesh to);

    private delegate bool[] FileFading(BinaryReaderEx br, int materials, Array meshes, Array buffers, Array layouts);

    private static readonly ProcessFileMesh ProcessMesh = Emit<ProcessFileMesh>("ProcessMesh", 7);
    private static readonly FileFading Fading = Emit<FileFading>("FadingMaterials", 5);

    /// <summary>Calls a method that takes spans, or a reference to one mesh of a list. Reflection can't.</summary>
    private static T Emit<T>(string name, int parameterCount) where T : Delegate
    {
        var target = Resource.GetMethods(Hidden).Single(m => m.Name == name && m.GetParameters().Length == parameterCount);
        var invoke = typeof(T).GetMethod("Invoke");
        var method = new DynamicMethod(name, invoke.ReturnType, invoke.GetParameters().Select(p => p.ParameterType).ToArray(), Resource, true);
        var il = method.GetILGenerator();
        var next = 0;
        if (!target.IsStatic)
            il.Emit(OpCodes.Ldarg, next++);
        foreach (var parameter in target.GetParameters().Select(p => p.ParameterType))
        {
            il.Emit(OpCodes.Ldarg, next++);
            if (parameter.IsByRef)
            {
                il.Emit(OpCodes.Castclass, parameter.GetElementType().MakeArrayType());
                il.Emit(OpCodes.Ldarg, next++);
                il.Emit(OpCodes.Ldelema, parameter.GetElementType());
            }
            else if (parameter.IsGenericType && parameter.GetGenericTypeDefinition() == typeof(Span<>))
            {
                var array = parameter.GetGenericArguments()[0].MakeArrayType();
                il.Emit(OpCodes.Castclass, array);
                il.Emit(OpCodes.Newobj, parameter.GetConstructor([array]));
            }
        }
        il.Emit(OpCodes.Call, target);
        il.Emit(OpCodes.Ret);
        return method.CreateDelegate<T>();
    }

    ///------------------------------------------------------------
    /// Loads
    ///------------------------------------------------------------
    private sealed record Needs(MeshLayoutType Layout, bool ThirdFur, int Third, int Fade, int Blend, int Blend2, bool Color, bool Column, bool Laser);

    private static FlverResource.FlverMaterial Material(Needs needs, float uvScale)
    {
        var material = (FlverResource.FlverMaterial)RuntimeHelpers.GetUninitializedObject(typeof(FlverResource.FlverMaterial));
        GC.SuppressFinalize(material);
        var definition = (MaterialDefinition)RuntimeHelpers.GetUninitializedObject(typeof(MaterialDefinition));
        T Blank<T>() => (T)RuntimeHelpers.GetUninitializedObject(typeof(T));
        void Define(string name, object value) => Set(definition, name, value);
        object New(string property) => RuntimeHelpers.GetUninitializedObject(typeof(MaterialDefinition).GetProperty(property, Hidden).PropertyType);
        Define("VertexColor", needs.Color);
        Define("BlendVertexAttribute", needs.Blend);
        Define("BlendVertexAttribute2", needs.Blend2);
        Define("Blend", New("Blend"));
        if (needs.Column)
            Define("Deformer", MaterialDeformer.VatFrame);
        if (needs.Laser)
            Define("Laser", New("Laser"));
        if (needs.ThirdFur)
        {
            var fur = Blank<MaterialResolvedFur>();
            fur.ThirdUv = true;
            Define("Fur", fur);
        }
        material.Definition = definition;
        material.LayoutType = needs.Layout;
        material.VertexSize = MeshLayoutUtils.GetLayoutVertexSize(needs.Layout);
        material.OpacityUvIndex = needs.Third;
        material.MaskBlendUvIndex = -1;
        material.OpacityFadeUvIndex = needs.Fade;
        material.UvPackScale = uvScale;
        return material;
    }

    private FlverResource NewResource(Needs[] needs, float uvScale, int meshes)
    {
        var resource = new FlverResource { GPUMaterials = needs.Select(n => Material(n, uvScale)).ToArray(), GPUMeshes = new FlverResource.FlverSubmesh[meshes] };
        // Its materials have nothing to free
        GC.SuppressFinalize(resource);
        Set(resource, "_uvPackScale", uvScale);
        return resource;
    }

    private static bool AllFaceSets => RenderSettings.Viewport.Viewport_Enable_LOD_Facesets;

    private (FlverResource, bool[]) FromFile(byte[] file, Needs[] needs)
    {
        var br = new BinaryReaderEx(false, file);
        br.AssertASCII("FLVER\0");
        br.BigEndian = br.ReadASCII(2) == "B\0";
        var version = br.ReadInt32();
        var dataOffset = br.ReadUInt32();
        br.ReadInt32();
        var counts = br.ReadInt32s(5);
        br.Position += 24 + 8;
        int headerIndexSize = br.ReadByte();
        br.Position += 7;
        var counts2 = br.ReadInt32s(3);
        br.Position += 4 + 8 + 2;
        var speedTree = br.ReadInt16() == -32768;
        br.Position += 20 + counts[0] * 64;

        Read("FlverMaterialDef", counts[1], () => [br]);
        var bones = Read("FlverBone", counts[2], () => [br]);
        var meshes = Read("FlverMesh", counts[3], () => [br]);
        var faceSets = Read("FlverFaceset", counts2[0], () => [br, version, headerIndexSize, dataOffset]);
        var buffers = Read("FlverVertexBuffer", counts[4], () => [br, dataOffset]);
        var layouts = Read("FlverBufferLayout", counts2[1], () => [br]);

        var resource = NewResource(needs, version >= 0x2000E ? 2048 : 1024, meshes.Length);
        resource.IsSpeedtree = speedTree;
        var leavesOut = !AllFaceSets || Get<bool>(resource, "HasSpeedTreeVertices");
        for (var i = 0; i < faceSets.Length; i++)
        {
            var flags = (FLVER2.FaceSet.FSFlags)faceSets.GetType().GetElementType().GetField("flags").GetValue(faceSets.GetValue(i));
            if (leavesOut && flags != FLVER2.FaceSet.FSFlags.None && flags != FLVER2.FaceSet.FSFlags.EdgeCompressed)
                faceSets.SetValue(Activator.CreateInstance(faceSets.GetType().GetElementType()), i);
        }

        var boneList = (IList)Activator.CreateInstance(typeof(List<>).MakeGenericType(bones.GetType().GetElementType()));
        foreach (var bone in bones)
            boneList.Add(bone);
        Set(resource, "FBones", boneList);
        var world = Resource.GetMethod("GetBoneWorldMatrix", Hidden);
        Set(resource, "StaticBoneTransforms", bones.Cast<object>().Select(b => (Matrix4x4)world.Invoke(null, [boneList, b])).ToArray());

        var fading = Fading(br, counts[1], meshes, buffers, layouts);
        for (var i = 0; i < meshes.Length; i++)
        {
            resource.GPUMeshes[i] = new FlverResource.FlverSubmesh();
            Clear();
            ProcessMesh(resource, meshes, i, br, version, buffers, layouts, faceSets, resource.GPUMeshes[i]);
        }
        return (resource, fading);
    }

    private (FlverResource, bool[]) FromObject(byte[] file, Needs[] needs)
    {
        var flver = FLVER2.Read(file);
        var resource = NewResource(needs, flver.Header.Version >= 0x2000E ? 2048 : 1024, flver.Meshes.Count);
        resource.Flver = flver;
        resource.IsSpeedtree = flver.IsSpeedtree();
        Set(resource, "Bones", flver.Nodes);
        Set(resource, "StaticBoneTransforms", flver.Nodes.Select(b => StudioCore.Utilities.Utils.GetBoneWorldMatrix(b, flver.Nodes)).ToArray());
        var fading = (bool[])Resource.GetMethod("FadingMaterials", Hidden, [typeof(FLVER2)]).Invoke(null, [flver]);
        ProcessObjects(resource, flver.Meshes);
        return (resource, fading);
    }

    private FlverResource FromFlver0(byte[] file, Needs[] needs)
    {
        var flver = FLVER0.Read(file);
        var resource = NewResource(needs, 2048, flver.Meshes.Count);
        resource.FlverDeS = flver;
        Set(resource, "Bones", flver.Nodes);
        Set(resource, "BoneTransforms", flver.Nodes.Select(b => StudioCore.Utilities.Utils.GetBoneWorldMatrix(b, flver.Nodes)).ToList());
        ProcessObjects(resource, flver.Meshes);
        return resource;
    }

    private void ProcessObjects<T>(FlverResource resource, List<T> meshes)
    {
        var process = Resource.GetMethod("ProcessMesh", Hidden, [typeof(T), typeof(FlverResource.FlverSubmesh)]);
        for (var i = 0; i < meshes.Count; i++)
        {
            resource.GPUMeshes[i] = new FlverResource.FlverSubmesh();
            Clear();
            process.Invoke(resource, [meshes[i], resource.GPUMeshes[i]]);
        }
    }

    /// <summary>What isn't written is whatever was in the memory before</summary>
    private static unsafe void Clear()
    {
        var staging = typeof(VertexIndexBufferAllocator).GetField("_currentStaging", Hidden).GetValue(SceneRenderer.GeometryBufferAllocator);
        var (vertices, indices) = (Get<long>(staging, "_stagingVertsSize"), Get<long>(staging, "_stagingIndicesSize"));
        var mapped = (MappedResource)staging.GetType().GetField("_mappedStagingBufferVerts", Hidden).GetValue(staging);
        new Span<byte>((byte*)mapped.Data + vertices, 1 << 16).Clear();
        mapped = (MappedResource)staging.GetType().GetField("_mappedStagingBufferIndices", Hidden).GetValue(staging);
        new Span<byte>((byte*)mapped.Data + indices, 1 << 16).Clear();
    }

    private int[] Keep(byte[] bytes)
    {
        var start = (int)_data.Position;
        _data.Write(bytes);
        return [start, bytes.Length];
    }

    private object Result(FlverResource resource, bool[] fading) => new
    {
        Triangles = resource.DetailTriangleCount,
        Area = resource.DetailSurfaceArea,
        Fading = fading,
        Meshes = resource.GPUMeshes.Select(Mesh).ToArray()
    };

    private static float[] Numbers(params Vector3[] vectors) => vectors.SelectMany(v => new[] { v.X, v.Y, v.Z }).ToArray();

    private object Mesh(FlverResource.FlverSubmesh mesh)
    {
        byte[] Copy(nint from, int length)
        {
            var bytes = new byte[length];
            Marshal.Copy(from, bytes, 0, length);
            return bytes;
        }
        var is32 = mesh.MeshFacesets.Any(f => f.Is32Bit);
        var count = mesh.MeshFacesets.Sum(f => f.IndexCount);
        var m = mesh.LocalTransform;
        return new
        {
            Vertices = Keep(Copy(mesh.GeomBuffer.MapVBuffer(), mesh.VertexCount * (int)mesh.Material.VertexSize)),
            Indices = Keep(Copy(mesh.GeomBuffer.MapIBuffer(), count * (is32 ? 4 : 2))),
            Is32 = is32,
            FaceSets = mesh.MeshFacesets.Select(f => new object[] { f.IndexOffset, f.IndexCount, f.IsTriangleStrip, f.BackfaceCulling, f.LOD, f.IsMotionBlur }),
            Bounds = Numbers(mesh.Bounds.Min, mesh.Bounds.Max),
            Local = Enumerable.Range(0, 16).Select(i => m[i / 4, i % 4]),
            Node = mesh.UseNormalWBoneTransform
        };
    }

    ///------------------------------------------------------------
    /// Models
    ///------------------------------------------------------------
    private int Next(int below) => _random.Next(below);

    private bool Chance(double chance) => _random.NextDouble() < chance;

    private T Pick<T>(params T[] of) => of[Next(of.Length)];

    private float Range(float from, float to) => from + (float)_random.NextDouble() * (to - from);

    private Vector3 Vector(float reach) => new(Range(-reach, reach), Range(-reach, reach), Range(-reach, reach));

    private void Flver2Case(ProjectType game, int version, bool bigEndian, int number, bool speedTree)
    {
        var flver = new FLVER2();
        flver.Header.Version = version;
        flver.Header.BigEndian = bigEndian;
        flver.Header.Unicode = true;
        flver.Skeletons = new FLVER2.SkeletonSet();
        if (speedTree)
            flver.Header.SpecialModifier = -32768;
        flver.Nodes = Nodes();

        // One with buffers that split what belongs together, whose normals are along the axes: then both ways give them alike
        var split = !speedTree && number % 4 == 3;
        var needs = new Needs[3];
        for (var i = 0; i < needs.Length; i++)
        {
            needs[i] = RandomNeeds(i + number);
            flver.Materials.Add(new FLVER2.Material { Name = $"m{i}", MTD = $"m{i}.mtd" });
            flver.Meshes.Add(speedTree ? SpeedTreeMesh(flver, i) : RandomMesh(flver, i, split));
        }
        var file = flver.Write();

        RenderSettings.Viewport.Viewport_Enable_LOD_Facesets = number % 3 == 0;
        var (fromFile, fadingFile) = FromFile(file, needs);
        var (fromObject, fadingObject) = FromObject(file, needs);
        Add(new
        {
            Game = game.ToString(), File = Keep(file), AllFaceSets, SpeedTree = speedTree, Split = split, Needs = needs.Select(Describe),
            FromFile = Result(fromFile, fadingFile), FromObject = Result(fromObject, fadingObject)
        });
    }

    private void Add(object line) => _cases.Append(JsonSerializer.Serialize(line)).Append('\n');

    private static object Describe(Needs needs) => new
    {
        Layout = needs.Layout.ToString(), Sets = needs.ThirdFur ? 3 : 2, Third = Math.Max(needs.Third, 0), Fade = needs.Fade < 0 ? (int?)null : needs.Fade,
        Blend = new[] { needs.Blend, needs.Blend2 }, needs.Color, needs.Column, needs.Laser
    };

    private Needs RandomNeeds(int number)
    {
        var layout = (number % 6) switch
        {
            0 => MeshLayoutType.LayoutStandard,
            1 => MeshLayoutType.LayoutUV2,
            2 => MeshLayoutType.LayoutUV3,
            3 => MeshLayoutType.LayoutSky,
            _ => MeshLayoutType.LayoutDeform
        };
        var deforms = layout == MeshLayoutType.LayoutDeform;
        var (blend, blend2) = Pick((1, 0), (1, 0), (1, 5), (2, 0), (5, 0), (2, 3));
        return new Needs(layout, Chance(0.3), Next(5) - 1, Chance(0.5) ? Next(5) : -1, blend, blend2, Chance(0.5), deforms && Chance(0.4), deforms && Chance(0.3));
    }

    private List<FLVER.Node> Nodes()
    {
        var nodes = new List<FLVER.Node>();
        var count = 1 + Next(5);
        for (var i = 0; i < count; i++)
        {
            nodes.Add(new FLVER.Node
            {
                Name = $"n{i}", ParentIndex = (short)(Next(i + 1) - 1), Translation = Vector(4), Rotation = Vector(3), Scale = Chance(0.5) ? Vector3.One : Vector(2)
            });
        }
        return nodes;
    }

    private static FLVER.LayoutMember Member(FLVER.LayoutType type, FLVER.LayoutSemantic semantic, int index = 0) => new(type, semantic, index);

    private void Shuffle<T>(List<T> list)
    {
        for (var i = list.Count - 1; i > 0; i--)
        {
            var other = Next(i + 1);
            (list[i], list[other]) = (list[other], list[i]);
        }
    }

    private FLVER2.Mesh RandomMesh(FLVER2 flver, int material, bool split)
    {
        var normals = new List<FLVER.LayoutType>
        {
            FLVER.LayoutType.Float3, FLVER.LayoutType.Float4, FLVER.LayoutType.UByte4, FLVER.LayoutType.UByte4Norm, FLVER.LayoutType.Short4Norm,
            FLVER.LayoutType.Half4, FLVER.LayoutType.Byte4, FLVER.LayoutType.Byte4E, FLVER.LayoutType.Color
        };
        if (split)
            normals = [FLVER.LayoutType.Float3, FLVER.LayoutType.UByte4Norm, FLVER.LayoutType.Short4Norm];
        else if (flver.Header.Version == 0x2001B)
            normals.Add(FLVER.LayoutType.UShort4);

        // Tangents come after the normal, as in all of the games' models
        List<FLVER.LayoutMember> members = [Member(Pick(normals.ToArray()), FLVER.LayoutSemantic.Normal)];
        var tangents = Next(3);
        for (var i = 0; i < tangents; i++)
        {
            members.Add(Member(Pick(FLVER.LayoutType.Float4, FLVER.LayoutType.UByte4Norm, FLVER.LayoutType.UByte4, FLVER.LayoutType.Byte4Norm,
                FLVER.LayoutType.Short4Norm, FLVER.LayoutType.Color, FLVER.LayoutType.Byte4E), FLVER.LayoutSemantic.Tangent, i));
        }
        List<FLVER.LayoutMember> others = [];
        if (Chance(0.7))
            others.Add(Member(FLVER.LayoutType.UByte4Norm, FLVER.LayoutSemantic.Bitangent));
        var firstColor = Next(2);
        var colors = Next(3);
        for (var i = 0; i < colors; i++)
            others.Add(Member(Pick(FLVER.LayoutType.Float4, FLVER.LayoutType.UByte4Norm, FLVER.LayoutType.Color), FLVER.LayoutSemantic.VertexColor, firstColor + i));
        if (Chance(0.5))
        {
            others.Add(Member(Pick(FLVER.LayoutType.UByte4, FLVER.LayoutType.UShort4), FLVER.LayoutSemantic.BoneIndices));
            others.Add(Member(Pick(FLVER.LayoutType.UByte4Norm, FLVER.LayoutType.Short4Norm), FLVER.LayoutSemantic.BoneWeights));
        }
        List<FLVER.LayoutMember> uvs = [];
        var uvCount = Next(6);
        for (var i = 0; i < uvCount; i++)
        {
            var type = i == 0
                ? Pick(FLVER.LayoutType.Short2, FLVER.LayoutType.Half2, FLVER.LayoutType.Float2, FLVER.LayoutType.Float3, FLVER.LayoutType.Float4, FLVER.LayoutType.Short4, FLVER.LayoutType.Byte4)
                : Pick(FLVER.LayoutType.UByte4Norm, FLVER.LayoutType.UByte4Norm, FLVER.LayoutType.UByte4Norm, FLVER.LayoutType.Half4, FLVER.LayoutType.Short4, FLVER.LayoutType.Short2);
            uvs.Add(Member(type, FLVER.LayoutSemantic.UV, i));
        }
        members.Insert(0, Member(Chance(0.8) ? FLVER.LayoutType.Float3 : FLVER.LayoutType.Float4, FLVER.LayoutSemantic.Position));

        var layouts = new List<FLVER2.BufferLayout> { new() };
        layouts[0].AddRange(members);
        if (split)
        {
            layouts.Add(new FLVER2.BufferLayout());
            layouts[1].AddRange(layouts[0].Where(m => m.Semantic == FLVER.LayoutSemantic.Tangent));
            layouts[0].RemoveAll(m => m.Semantic == FLVER.LayoutSemantic.Tangent);
        }
        // The first color of a vertex is the one with the lowest number in the games' models
        // The UVs are last. In the original a color after them takes the place of an alpha that is in a UV, if it reads the file.
        if (split)
            layouts[0].AddRange(uvs.Take(1));
        layouts[^1].AddRange(others);
        layouts[^1].AddRange(uvs.Skip(split ? 1 : 0));

        var mesh = new FLVER2.Mesh { MaterialIndex = material, NodeIndex = Next(flver.Nodes.Count + 1) - 1, UseBoneWeights = Chance(0.4) };
        for (var i = Next(5); i > 0; i--)
            mesh.BoneIndices.Add(Next(flver.Nodes.Count));
        foreach (var layout in layouts.Where(l => l.Count > 0))
        {
            mesh.VertexBuffers.Add(new FLVER2.VertexBuffer(flver.BufferLayouts.Count));
            flver.BufferLayouts.Add(layout);
        }

        var painted = Chance(0.5);
        for (var count = 3 + Next(12); count > 0; count--)
            mesh.Vertices.Add(RandomVertex(layouts.SelectMany(l => l), flver.Nodes.Count, split, painted));
        FaceSets(mesh);
        return mesh;
    }

    private FLVER.Vertex RandomVertex(IEnumerable<FLVER.LayoutMember> members, int nodes, bool alongAxis, bool painted)
    {
        var vertex = new FLVER.Vertex { Position = Vector(5), Normal = Vector3.Normalize(Vector(1)), NormalW = Next(nodes + 2), Bitangent = new Vector4(Vector(1), 1) };
        if (alongAxis)
            vertex.Normal = Pick(Vector3.UnitX, Vector3.UnitY, -Vector3.UnitZ);
        for (var i = 0; i < 4; i++)
        {
            vertex.BoneIndices[i] = Next(nodes);
            vertex.BoneWeights[i] = 0.25f;
        }
        foreach (var member in members)
        {
            switch (member.Semantic)
            {
                case FLVER.LayoutSemantic.Tangent:
                    vertex.Tangents.Add(new Vector4(Vector3.Normalize(Vector(1)), Pick(-1f, 1f)));
                    break;
                case FLVER.LayoutSemantic.VertexColor:
                    vertex.Colors.Add(new FLVER.VertexColor(painted ? Pick(0f, 1f, Range(0, 1)) : 1f, Range(0, 1), Range(0, 1), Range(0, 1)));
                    break;
                case FLVER.LayoutSemantic.UV:
                    var bytes = member.Type == FLVER.LayoutType.UByte4Norm;
                    var sets = member.Type is FLVER.LayoutType.Float4 or FLVER.LayoutType.UByte4Norm or FLVER.LayoutType.Short4 or FLVER.LayoutType.Half4 ? 2 : 1;
                    for (var i = 0; i < sets; i++)
                    {
                        // Beyond what fits too
                        vertex.UVs.Add(member.Type == FLVER.LayoutType.Float2 ? new Vector3(Next(70000) - 35000, Next(20000), 0)
                            : bytes ? new Vector3(Range(0, 1), Range(0, 1), 0)
                            : Vector(member.Type is FLVER.LayoutType.Float3 or FLVER.LayoutType.Float4 ? 20 : 15));
                    }
                    break;
            }
        }
        return vertex;
    }

    private void FaceSets(FLVER2.Mesh mesh)
    {
        var flags = new[]
        {
            FLVER2.FaceSet.FSFlags.None, FLVER2.FaceSet.FSFlags.LodLevel1, FLVER2.FaceSet.FSFlags.LodLevel2, FLVER2.FaceSet.FSFlags.LodLevelEx,
            FLVER2.FaceSet.FSFlags.MotionBlur, FLVER2.FaceSet.FSFlags.MotionBlur | FLVER2.FaceSet.FSFlags.LodLevel1
        };
        for (var i = Next(4); i >= 0; i--)
        {
            var strip = Chance(0.5);
            var count = strip ? 3 + Next(20) : 3 * Next(8);
            // Some name vertices that aren't there
            var indices = Enumerable.Range(0, count).Select(_ => strip && Chance(0.1) ? 0xFFFF : Next(mesh.Vertices.Count + (Chance(0.05) ? 5 : 0))).ToList();
            mesh.FaceSets.Add(new FLVER2.FaceSet(i == 0 ? FLVER2.FaceSet.FSFlags.None : Pick(flags), strip, Chance(0.5), 0, indices));
        }
    }

    private FLVER2.Mesh SpeedTreeMesh(FLVER2 flver, int material)
    {
        FLVER.LayoutMember Instance(FLVER.LayoutSemantic semantic, int index) =>
            new(FLVER.LayoutType.Float3, semantic, index) { SpecialModifier = -32768 };
        var billboard = material == 2;
        FLVER2.BufferLayout layout =
        [
            Instance(FLVER.LayoutSemantic.Position, 0), Instance(FLVER.LayoutSemantic.UV, 0), Instance(FLVER.LayoutSemantic.UV, 1),
            Member(billboard ? FLVER.LayoutType.Float4 : FLVER.LayoutType.Half4, FLVER.LayoutSemantic.UV, 2), Member(FLVER.LayoutType.Half4, FLVER.LayoutSemantic.UV, 3),
            Member(FLVER.LayoutType.Half4, FLVER.LayoutSemantic.UV, 4), Member(FLVER.LayoutType.UByte4Norm, FLVER.LayoutSemantic.UV, 5),
            Member(FLVER.LayoutType.UByte4Norm, FLVER.LayoutSemantic.UV, 6)
        ];
        var mesh = new FLVER2.Mesh { MaterialIndex = material, NodeIndex = 0, VertexBuffers = [new FLVER2.VertexBuffer(flver.BufferLayouts.Count)] };
        flver.BufferLayouts.Add(layout);
        // The bits of half floats, as whole numbers of the file's scale
        float Half(float reach) => BitConverter.HalfToInt16Bits((Half)Range(-reach, reach)) / 2048f;
        for (var count = 3 + Next(12); count > 0; count--)
        {
            var vertex = new FLVER.Vertex();
            for (var i = 0; i < 6; i++)
                vertex.UVs.Add(new Vector3(Half(i < 2 ? 10 : 2), Half(i < 2 ? 10 : 2), 0));
            for (var i = 0; i < 4; i++)
                vertex.UVs.Add(new Vector3(Next(256) / 255f, Next(256) / 255f, 0));
            mesh.Vertices.Add(vertex);
        }
        FaceSets(mesh);
        return mesh;
    }

    private void Flver0Case(int number)
    {
        var flver = new FLVER0 { Nodes = Nodes() };
        flver.Header.Version = 0x15;
        flver.Header.BigEndian = true;
        flver.Header.Unicode = true;
        var needs = new Needs[3];
        for (var i = 0; i < needs.Length; i++)
        {
            needs[i] = RandomNeeds(i + number) with { Third = -1, Fade = -1, Column = false, Laser = false, Blend = 1, Blend2 = 0, ThirdFur = false };
            if (needs[i].Layout == MeshLayoutType.LayoutDeform)
                needs[i] = needs[i] with { Layout = MeshLayoutType.LayoutUV2 };

            FLVER0.BufferLayout layout = [Member(FLVER.LayoutType.Float3, FLVER.LayoutSemantic.Position)];
            if (Chance(0.8))
                layout.Add(Member(FLVER.LayoutType.UByte4, FLVER.LayoutSemantic.BoneIndices));
            layout.Add(Member(FLVER.LayoutType.UByte4Norm, FLVER.LayoutSemantic.Normal));
            for (var t = Next(3); t > 0; t--)
                layout.Add(Member(FLVER.LayoutType.UByte4Norm, FLVER.LayoutSemantic.Tangent));
            for (var c = Next(3); c > 0; c--)
                layout.Add(Member(FLVER.LayoutType.UByte4Norm, FLVER.LayoutSemantic.VertexColor));
            for (var u = Next(5); u > 0; u--)
                layout.Add(Member(FLVER.LayoutType.Short2, FLVER.LayoutSemantic.UV));

            flver.Materials.Add(new FLVER0.Material { Name = $"m{i}", MTD = $"m{i}.mtd", Textures = [], Layouts = [layout] });
            var mesh = new FLVER0.Mesh
            {
                MaterialIndex = (byte)i, Dynamic = (byte)Next(2), CullBackfaces = Chance(0.5), TriangleStrip = Chance(0.5), NodeIndex = (short)(Next(flver.Nodes.Count + 1) - 1)
            };
            var used = 1 + Next(4);
            for (var b = 0; b < mesh.BoneIndices.Length; b++)
                mesh.BoneIndices[b] = (short)(b < used ? Next(flver.Nodes.Count + 1) : -1);
            for (var count = 3 + Next(12); count > 0; count--)
            {
                var vertex = RandomVertex(layout, used + 1, false, true);
                mesh.Vertices.Add(vertex);
            }
            var indices = Next(8) * 3;
            for (var v = 0; v < indices; v++)
                mesh.Indices.Add(mesh.TriangleStrip && Chance(0.1) ? 0xFFFF : Next(mesh.Vertices.Count));
            flver.Meshes.Add(mesh);
        }
        var file = flver.Write();
        Add(new { Game = "DES", File = Keep(file), AllFaceSets = false, SpeedTree = false, Split = false, Needs = needs.Select(Describe), FromObject = Result(FromFlver0(file, needs), []) });
    }
}
