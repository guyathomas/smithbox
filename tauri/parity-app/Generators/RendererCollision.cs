using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Text;
using System.Text.Json;
using Havok;
using Havok.Files;
using Havok.Formats.Tagfile;
using Havok.hk2019;
using Havok.Shared;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Renderer;
using Veldrid;
using Veldrid.Utilities;

namespace Smithbox.Parity;

/// <summary>
/// The vertices and indices that the collision and navmesh resources make of the files among the fixtures of sb-hkgeom and sb-nav, and
/// of nav volumes that are made here. Then the colours of hit filters, and whether collision is see-through.
/// </summary>
/// <remarks>The memory for the vertices needs a Vulkan device, which can be a software one.</remarks>
public sealed class RendererCollision : IFixtureGenerator
{
    public string Crate => "sb-render";

    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Static | BindingFlags.Instance;

    private readonly MemoryStream _data = new();
    private readonly StringBuilder _cases = new();
    private readonly Random _random = new(5);
    private Fixtures _fixtures;

    private static ViewportSettings Settings => RenderSettings.Viewport;

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        var natives = Path.Join(AppContext.BaseDirectory, "runtimes", "linux-x64", "native");
        AssemblyLoadContext.Default.ResolvingUnmanagedDll += (_, name) =>
            NativeLibrary.TryLoad(Path.Join(natives, $"lib{name}.so"), out var library) ? library : 0;
        CFG.Current = new CFG();
        Startup.Current = new Startup { SetProgramLanguage = true, Program_Language = "Test Language" };
        StudioCore.Smithbox.SbLoggerFactory = LoggerFactory.Create(_ => { });
        StudioCore.Smithbox.Orchestrator = (ProjectOrchestrator)RuntimeHelpers.GetUninitializedObject(typeof(ProjectOrchestrator));

        var device = GraphicsDevice.CreateVulkan(new GraphicsDeviceOptions(false));
        SetStatic("Device", device);
        SetStatic("GeometryBufferAllocator", new VertexIndexBufferAllocator(device, 1 << 26, 1 << 26));
        SetStatic("IsInitialized", true);

        foreach (var (file, game) in new[]
        {
            ("des_map", ProjectType.DES), ("des_round", ProjectType.DES), ("ds1_map", ProjectType.DS1), ("ds1r_map", ProjectType.DS1R),
            ("ds2s_map", ProjectType.DS2S), ("ds2s_object", ProjectType.DS2S), ("ds3_0", ProjectType.DS3), ("ds3_special", ProjectType.DS3),
            ("sdt_1", ProjectType.SDT), ("er_2", ProjectType.ER), ("ac6_0", ProjectType.AC6)
        })
            CollisionCase(file, game, Names[_random.Next(Names.Length)]);
        foreach (var name in Names) CollisionCase("des_object", ProjectType.DES, name);

        foreach (var (file, game) in new[] { ("ds3", ProjectType.DS3), ("sdt", ProjectType.SDT), ("er", ProjectType.ER), ("ac6", ProjectType.AC6) })
            NavmeshCase($"sb-hkgeom/tests/fixtures/nav/{file}.hkx", Read($"sb-hkgeom/tests/fixtures/nav/{file}.hkx"), game);
        for (var i = 0; i < 6; i++)
        {
            var volume = Volume(i);
            fixtures.Bytes($"collision/volume_{i}.hkx", volume);
            NavmeshCase($"sb-render/tests/fixtures/collision/volume_{i}.hkx", volume, ProjectType.AC6);
        }

        for (var i = 0; i < 3; i++)
        {
            NextColors();
            Open(ProjectType.DS1R);
            var nvm = new NVM { BigEndian = i == 1, Vertices = [], Triangles = [], RootBox = new NVM.Box { TriangleIndices = [] }, Entities = [] };
            for (var v = 0; v < 30; v++) nvm.Vertices.Add(new Vector3(Real(), Real(), Real()));
            for (var t = 0; t < (i == 2 ? 0 : 40); t++)
            {
                var triangle = new NVM.Triangle { VertexIndex1 = _random.Next(30), VertexIndex2 = _random.Next(30), VertexIndex3 = _random.Next(30) };
                triangle.Flags = (NVM.TriangleFlags)(_random.Next(1 << 16) & (_random.Next(2) == 0 ? 0xFFFF : 0x4000));
                nvm.Triangles.Add(triangle);
            }
            var bytes = nvm.Write();
            fixtures.Bytes($"collision/{i}.nvm", bytes);
            var resource = new NVMNavmeshResource();
            resource._Load(bytes, AccessLevel.AccessGPUOptimizedOnly, Context("n0000B0A10.nvm", "", false));
            Case("Nvm", $"sb-render/tests/fixtures/collision/{i}.nvm", ProjectType.DS1R, "n0000B0A10.nvm", "", false, resource.Bounds,
                [Mesh(resource.GeomBuffer, resource.VertexCount, resource.IndexCount, 24)]);
        }

        fixtures.Bytes("collision/cases.jsonl", Encoding.UTF8.GetBytes(_cases.ToString()));
        fixtures.Bytes("collision/data.bin", _data.ToArray());
        fixtures.Json("collision/hit_filters.json", HitFilters().ToArray());
    }

    private static readonly (string Entry, string Container, bool Connect)[] Names =
    [
        ("h0000B0A10.hkx", "map/m10_00_00_00/h10_00_00_00.hkxbhd", false), ("l0000B0A10.hkx.dcx", "map/m10_00_00_00/l10_00_00_00.hkxbhd", false),
        ("N:\\FRPG\\data\\F0000B0A10.hkx", "map/x.hkxbhd", false), ("H0000B0A10.hkx", "asset/aeg099/aeg099_001_h.GeomHkxBnd.dcx", false),
        ("h0000B0A10.hkx", "map/x.hkxbhd", true), ("w0000B0A10.hkx", "map/x.hkxbhd", false)
    ];

    private static void SetStatic(string name, object value)
    {
        if (typeof(SceneRenderer).GetField(name, Hidden) is { } field) field.SetValue(null, value);
        else typeof(SceneRenderer).GetProperty(name, Hidden).SetValue(null, value);
    }

    private static void Open(ProjectType game) => StudioCore.Smithbox.Orchestrator.SelectedProject =
        new ProjectEntry
        {
            Descriptor = new ProjectDescriptor { ProjectType = game, ProjectPath = "", DataPath = "" },
            Handler = (ProjectEditorHandler)RuntimeHelpers.GetUninitializedObject(typeof(ProjectEditorHandler))
        };

    private byte[] Read(string path) => File.ReadAllBytes(Path.Join(_fixtures.Directory, "..", "..", "..", path));

    private static ResourceLoadContext Context(string entry, string container, bool connect) => new(null, entry, container, 0, connect);

    private Vector3 Color() => new(_random.Next(256), _random.Next(256) + 0.75f, _random.Next(256));

    private void NextColors()
    {
        Settings.Viewport_Collision_Color = Color();
        Settings.Viewport_High_Collision_Color = Color();
        Settings.Viewport_FallProtection_Collision_Color = Color();
        Settings.Viewport_Connect_Collision_Color = Color();
        Settings.Viewport_Navmesh_Color = Color();
        Settings.Viewport_Navmesh_Gate_Color = Color();
    }

    private int[] Keep(nint from, int length)
    {
        var bytes = new byte[length];
        if (length > 0) Marshal.Copy(from, bytes, 0, length);
        var start = (int)_data.Position;
        _data.Write(bytes);
        return [start, length];
    }

    private object Mesh(VertexIndexBufferAllocator.VertexIndexBufferHandle buffer, int vertices, int indices, int size) => new
    {
        Vertices = Keep(vertices == 0 ? 0 : buffer.MapVBuffer(), vertices * size),
        Indices = Keep(indices == 0 ? 0 : buffer.MapIBuffer(), indices * 4),
    };

    private static float[] Numbers(BoundingBox b) => [b.Min.X, b.Min.Y, b.Min.Z, b.Max.X, b.Max.Y, b.Max.Z];

    private void Case(string kind, string file, ProjectType game, string entry, string container, bool connect, BoundingBox bounds, object[] meshes, object graph = null)
    {
        float[][] colors = new[] { Settings.Viewport_Collision_Color, Settings.Viewport_High_Collision_Color, Settings.Viewport_FallProtection_Collision_Color,
            Settings.Viewport_Connect_Collision_Color, Settings.Viewport_Navmesh_Color, Settings.Viewport_Navmesh_Gate_Color }.Select(c => new[] { c.X, c.Y, c.Z }).ToArray();
        _cases.Append(JsonSerializer.Serialize(new
        {
            Kind = kind, File = file, Game = game.ToString(), Entry = entry, Container = container, Connect = connect, Colors = colors,
            Bounds = Numbers(bounds), Meshes = meshes, Graph = graph
        })).Append('\n');
    }

    private void CollisionCase(string file, ProjectType game, (string Entry, string Container, bool Connect) name)
    {
        NextColors();
        Open(game);
        var path = $"sb-hkgeom/tests/fixtures/collision/{file}.hkx";
        var resource = new HavokCollisionResource();
        if (!resource._Load(Read(path), AccessLevel.AccessFull, Context(name.Entry, name.Container, name.Connect))) throw new InvalidDataException(path);
        Case("Collision", path, game, name.Entry, name.Container, name.Connect, resource.Bounds,
            resource.GPUMeshes.Select(m => Mesh(m.GeomBuffer, m.VertexCount, m.IndexCount, 24)).ToArray());
    }

    private void NavmeshCase(string path, byte[] data, ProjectType game)
    {
        NextColors();
        Open(game);
        var resource = new HavokNavmeshResource();
        if (!resource._Load(data, AccessLevel.AccessFull, Context("n0000B0A10.hkx", "", false))) throw new InvalidDataException(path);
        Case("Navmesh", path, game, "n0000B0A10.hkx", "", false, resource.Bounds,
            resource.GeomBuffer == null ? [] : [Mesh(resource.GeomBuffer, resource.VertexCount, resource.IndexCount, 24)],
            resource.CostGraphGeomBuffer == null ? null : Mesh(resource.CostGraphGeomBuffer, resource.GraphVertexCount, resource.GraphIndexCount, 16));
    }

    ///------------------------------------------------------------
    /// Nav volumes
    ///------------------------------------------------------------

    /// <summary>A grid cut into cells, some of them left out, with the edges between those that touch</summary>
    private byte[] Volume(int number)
    {
        var volume = new hkaiNavVolume();
        int[] size = [_random.Next(4, 12), _random.Next(4, 12), _random.Next(4, 12)];
        size.CopyTo(volume.m_res, 0);
        var boxes = new List<(int[] Min, int[] Max)>();
        Cut([0, 0, 0], size, number == 0 ? 0 : 4, boxes);
        volume.m_quantizationOffset = new Vector4(Real(), Real(), Real(), 0);
        volume.m_quantizationScale = new Vector4(Math.Abs(Real()) / 9, 1.5f, 0.3f, 0);
        volume.m_aabb.m_min = volume.m_quantizationOffset;
        volume.m_aabb.m_max = volume.m_quantizationOffset + volume.m_quantizationScale * new Vector4(size[0], size[1], size[2], 0);

        for (var i = 0; i < boxes.Count; i++)
        {
            var cell = new hkaiNavVolume.Cell { m_startEdgeIndex = volume.m_edges.Count };
            for (var a = 0; a < 3; a++) (cell.m_min[a], cell.m_max[a]) = ((ushort)boxes[i].Min[a], (ushort)boxes[i].Max[a]);
            for (var other = 0; other < boxes.Count; other++)
            {
                var touches = other != i && Enumerable.Range(0, 3).All(a => boxes[i].Min[a] <= boxes[other].Max[a] && boxes[other].Min[a] <= boxes[i].Max[a]);
                if (!touches || _random.Next(20) == 0) continue;
                var flags = _random.Next(16) switch
                {
                    0 => hkaiNavVolume.CellEdgeFlagBits.EDGE_USER,
                    1 => hkaiNavVolume.CellEdgeFlagBits.EDGE_EXTERNAL_OPPOSITE,
                    2 => hkaiNavVolume.CellEdgeFlagBits.EDGE_OWNED,
                    _ => default(hkaiNavVolume.CellEdgeFlagBits)
                };
                volume.m_edges.Add(new hkaiNavVolume.Edge { m_oppositeCell = _random.Next(30) == 0 ? (uint)boxes.Count + 3 : (uint)other, m_flags = flags });
            }
            cell.m_numEdges = (short)(volume.m_edges.Count - cell.m_startEdgeIndex);
            volume.m_cells.Add(cell);
        }

        var root = new hkRootLevelContainer();
        root.m_namedVariants.Add(new hkRootLevelContainer.NamedVariant { m_name = "hkaiNavVolume", m_className = "hkaiNavVolume", m_variant = volume });
        return new HavokTagfileSerializer(HavokFile.ClassSetFor(HavokProfile.AC6), HavokFile.DialectFor(HavokSdk.Hk2019)).Write(root);
    }

    private float Real() => (float)(_random.NextDouble() * 60 - 30);

    private void Cut(int[] min, int[] max, int depth, List<(int[], int[])> into)
    {
        var axis = _random.Next(3);
        if (depth == 0 || max[axis] - min[axis] < 2)
        {
            if (depth == 0 && into.Count > 0 && _random.Next(5) == 0) return;
            into.Add((min, max));
            return;
        }
        var at = _random.Next(min[axis] + 1, max[axis]);
        int[] middle = [.. max], next = [.. min];
        (middle[axis], next[axis]) = (at, at);
        Cut(min, middle, depth - 1, into);
        Cut(next, max, depth - 1, into);
    }

    ///------------------------------------------------------------
    /// Hit filters
    ///------------------------------------------------------------
    private IEnumerable<object> HitFilters()
    {
        for (var i = 0; i < 24; i++)
        {
            var game = Enum.GetValues<ProjectType>()[_random.Next(1, Enum.GetValues<ProjectType>().Length)];
            Open(game);
            Settings.Viewport_Collision_Color = Color();
            Settings.Viewport_Collision_Opacity = i % 4 == 0 ? 0.5f : 1;
            Settings.Viewport_Collision_Color_By_Hit_Filter = i % 3 != 0;
            Settings.Viewport_Collision_Hit_Filter_Colors.Clear();
            for (var n = 0; n < i % 5; n++)
            {
                var of = _random.Next(2) == 0 ? game : ProjectType.DS3;
                Settings.Viewport_Collision_Hit_Filter_Colors[$"{of}_{_random.Next(12)}"] =
                    new Vector4((float)_random.NextDouble(), (float)_random.NextDouble(), (float)_random.NextDouble(), _random.Next(2) == 0 ? 1 : 0.4f);
            }
            yield return new
            {
                Game = game.ToString(),
                Base = new[] { Settings.Viewport_Collision_Color.X, Settings.Viewport_Collision_Color.Y, Settings.Viewport_Collision_Color.Z },
                Opacity = Settings.Viewport_Collision_Opacity,
                ByHitFilter = Settings.Viewport_Collision_Color_By_Hit_Filter,
                Set = Settings.Viewport_Collision_Hit_Filter_Colors.ToDictionary(p => p.Key, p => new[] { p.Value.X, p.Value.Y, p.Value.Z, p.Value.W }),
                Colors = new[] { 0, 1, 2, 3, 5, 8, 9, 10, 11, 29, 100, 255, -1 }.Select(f => new { Filter = f, Color = CollisionHitFilterColors.GetTint(f) is { } c ? new[] { c.X, c.Y, c.Z, c.W } : null }).ToArray(),
                Transparent = CollisionTransparency.IsTransparent
            };
        }
    }
}
