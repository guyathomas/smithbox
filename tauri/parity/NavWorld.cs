using System.Numerics;
using System.Text;
using Havok;
using Havok.Files;
using Havok.Formats;
using Havok.Formats.Packfile;
using Havok.Formats.Tagfile;
using Havok.Reflection;
using Havok.Shared;
using SoulsFormats;
using StudioCore.Editors.MapEditor;
using NVAVersion = SoulsFormats.NVA.NVAVersion;

namespace Smithbox.Parity.Nav;

/// <summary>
/// A small map for the generators of the navigation packages: a grid of navmeshes over one terrain, made, joined and
/// given gates by the Navigation tool's own code, as files in the game's folders.
/// </summary>
public sealed class NavWorld
{
    private const float TileSize = 12;

    private readonly NavWorldKind _kind;
    private readonly NavGameProfile _game;
    private readonly Random _random;
    private readonly IHavokClassSet _set;
    private readonly HavokDocument _template;
    private readonly float[] _phases;

    /// <summary>The world's maps. A world has some of each game's peculiarities.</summary>
    public static readonly NavWorldKind[] Kinds =
    [
        new("er", HavokProfile.ER, "m10_01_00_00", 3, 2),
        // A version of a tile, whose files are named after the tile, with neighbours and a mesh in quarters
        new("er_tile", HavokProfile.ER, "m60_44_36_10", 2, 2) { NameBase = "m60_44_36_00", Neighbours = ["m60_44_36_10_m60_44_37_00", "m60_43_36_00_m60_44_36_10"], Quarters = true },
        new("nr", HavokProfile.NR, "m60_44_36_20", 2, 2) { Neighbours = ["m60_44_36_20_m60_45_36_00"] },
        new("db_nt", HavokProfile.DB_NT, "m12_00_00_00", 2, 2),
        new("ac6", HavokProfile.AC6, "m01_10_00_00", 2, 2),
        new("ds3", HavokProfile.DS3, "m31_00_00_00", 3, 2) { Turned = true },
        new("bb", HavokProfile.BB, "m24_01_00_00", 2, 2) { Turned = true },
        new("sdt", HavokProfile.SDT, "m11_02_00_00", 3, 2),
    ];

    /// <summary>Writes a world's files into the fixtures, under maps/ and its name, and returns the folder.</summary>
    public static string Write(Fixtures fixtures, NavWorldKind kind)
    {
        foreach (var (path, data) in new NavWorld(kind).Files())
            fixtures.Bytes($"maps/{kind.Name}{path}", data);
        return Path.Join(fixtures.Directory, "maps", kind.Name);
    }

    /// <summary>Makes a copy of a map into one next to it, whose navmeshes begin where the map's end, or are in the same place.</summary>
    public static NavigationMap Beside(NavigationMap map, string id, bool isOver = false)
    {
        var offset = NavStitchPlanner.TileOffset(map.MapId, id) ?? Vector3.Zero;
        var side = offset.Z != 0 && offset.X == 0 ? new Vector3(0, 0, 24 * Math.Sign(offset.Z)) : new Vector3(offset.X < 0 ? -24 : 24, 0, 0);
        foreach (var entry in map.Nva.Navmeshes)
            entry.Position += (isOver ? Vector3.Zero : side) - offset;
        if (map.Nva.Entries11?.Count > 0)
            map.Nva.Entries11[0].Unk00 += 7;
        // The files carry the name of their map: n10_01_00_00_001000
        var files = map.Files.Values.ToDictionary(f => f.Name[0] + id[1..] + f.Name[12..]);
        return new NavigationMap(id, map.Nva, files, [], map.Profile);
    }

    /// <summary>A hash of the files that hold a map's navmesh list and connections.</summary>
    public static string State(NavigationMap map)
    {
        var hash = new Scripts.Hash().Add(map.Nva.Write(DCX.Type.None));
        foreach (var nvc in map.Nvcs)
            hash.Add(Encoding.UTF8.GetBytes(nvc.Name)).Add(nvc.Nvc.Write(DCX.Type.None));
        return hash.ToString();
    }

    private NavWorld(NavWorldKind kind)
    {
        _kind = kind;
        _game = NavGameProfile.For(kind.Profile);
        _random = new Random(kind.Name.Aggregate(7, (hash, c) => hash * 31 + c));
        _set = HavokFile.ClassSetFor(kind.Profile);
        _phases = Enumerable.Range(0, 4).Select(_ => _random.NextSingle() * 6).ToArray();
        _template = Template();
    }

    private float Between(float min, float max) => min + (max - min) * _random.NextSingle();
    private bool Sometimes(double chance) => _random.NextDouble() < chance;

    #region Files

    private Dictionary<string, byte[]> Files()
    {
        var map = Map();
        var files = new Dictionary<string, byte[]> { [NavigationReader.NvaPath(_kind.MapId, _game)] = Pack(map.Nva.Write()) };

        var binder = new BND4 { Version = "07D7R6" };
        var ids = new Dictionary<int, int>();
        foreach (var file in map.Files.Values)
        {
            int first = NavBinderIds.RangeOf(file.Name).Value.First;
            int id = ids[first] = ids.GetValueOrDefault(first, first - 1) + 1;
            var data = HavokFile.Write(file.Document);
            // Some in a container of their own. The games have backslashes in the paths, which .NET only splits on Windows
            binder.Files.Add(new BinderFile(Binder.FileFlags.Flag1, id, $"N:/Map/{_kind.MapId}/Navimesh/{file.Name}.hkx", Sometimes(0.2) ? Pack(data) : data));
        }
        files[NavigationReader.NvmPath(_kind.MapId, _game)] = Pack(binder.Write());

        foreach (var nvc in map.Nvcs)
            files[NavigationReader.NvcPath(nvc.Name)] = Pack(nvc.Nvc.Write());
        return files;
    }

    private static byte[] Pack(byte[] data) => DCX.Compress(data, DCX.Type.DCX_DFLT_10000_44_9);

    #endregion

    #region The map

    private NavigationMap Map()
    {
        var nva = NewNva();
        var files = new Dictionary<string, NavmeshFile>();
        string nameBase = _kind.NameBase ?? _kind.MapId;

        var tiles = Enumerable.Range(0, _kind.Width * _kind.Depth).Select(i => (X: i % _kind.Width, Z: i / _kind.Width)).ToList();
        NVA.Navmesh Entry(int modelId, Vector2 corner)
        {
            var entry = new NVA.Navmesh
            {
                ModelID = modelId,
                NameID = (int)(_game.ExpectedNameId(nameBase, nva.Navmeshes.Count, modelId) ?? (uint)(777000 + nva.Navmeshes.Count * 3)),
                Position = new Vector3(corner.X, MathF.Round(Between(-3, 3), 1), corner.Y),
                PositionW = 1,
                Unk50 = _game.NewEntryUnk50,
                Unk3C = _random.Next(5),
                ConnectedNavmeshes = Enumerable.Repeat(0, nva.Navmeshes.Version == 4 && nva.Version != NVAVersion.Duskbloods ? 12 : _random.Next(4)).ToList(),
            };
            if (_kind.Turned)
            {
                entry.Rotation = new Vector3(0, Between(-3, 3), 0);
                if (Sometimes(0.3)) entry.Rotation += new Vector3(Between(-0.1f, 0.1f), 0, Between(-0.1f, 0.1f));
                if (Sometimes(0.3)) entry.Scale = new Vector3(Between(0.8f, 1.3f));
            }
            nva.Navmeshes.Add(entry);
            return entry;
        }

        int firstModel = NavigationMap.IsOpenWorld(_kind.MapId) ? 443600 : 1000;
        var entries = tiles.Select((tile, i) => Entry(firstModel + i * 10, new Vector2(tile.X, tile.Z) * TileSize)).ToList();
        // Placeholders: with an empty file, without one, and two that share their name
        foreach (int modelId in new[] { firstModel + 100, firstModel + 101, firstModel + 102, firstModel + 102 })
            Entry(modelId, default).Unk4C = 1;
        var quarters = _kind.Quarters ? Enumerable.Range(0, 4).Select(q => Entry(entries[^1].ModelID, new Vector2(tiles[^1].X, tiles[^1].Z) * TileSize)).ToList() : [];
        for (int q = 0; q < quarters.Count; q++)
            quarters[q].Unk50 = q << 8 | 1;

        if (_game.HasOSet)
        {
            foreach (var n in nva.Navmeshes.Take(entries.Count + 4).ToList())
            {
                var o = Entry(n.ModelID, new Vector2(n.Position.X, n.Position.Z));
                (o.NameID, o.Position, o.Unk4C) = ((int)_game.MirrorOf((uint)n.NameID), n.Position, n.Unk4C);
            }
        }

        foreach (var entry in nva.Navmeshes)
        {
            string name = NavigationMap.FileNameFromEntry(_kind.MapId, entry, _game, [NavigationMap.MeshName(nameBase, NavmeshSet.N, 0)]);
            bool isSplit = quarters.Count > 0 && entry.ModelID == entries[^1].ModelID && NavigationMap.SetOf(entry, _game) == NavmeshSet.N;
            HavokDocument document;
            if (entry.Unk4C == 1 || isSplit && !quarters.Contains(entry))
            {
                if (entry.ModelID != firstModel + 100 && !isSplit)
                    continue;
                document = NavModelEdit.EmptyCopy(_template);
            }
            else
            {
                document = Document(entry, isSplit ? quarters.IndexOf(entry) : null);
                entry.FaceCount = document.ObjectsOf<IHavokNavMeshEdit>().Single().m_faces.Count;
            }
            files[name] = NavigationReader.FromDocument(name, document);
        }
        NavModelEdit.RecomputeFaceDataIndex(nva, _game);

        var map = new NavigationMap(_kind.MapId, nva, files, _kind.Neighbours.Select(name => Neighbour(name, nva, files)).ToList(), _game);
        Connect(map);
        NavGates.Rebuild(map, nva.Navmeshes, NavigationMap.EntryToMap, 3);
        Spoil(map);
        return map;
    }

    private NVA NewNva()
    {
        var version = _kind.Profile.Game switch
        {
            "DS3" or "BB" => NVAVersion.DarkSouls3,
            "SDT" => NVAVersion.Sekiro,
            "AC6" => NVAVersion.ArmoredCore6,
            "DB_NT" => NVAVersion.Duskbloods,
            _ => NVAVersion.EldenRing,
        };
        var nva = new NVA { Version = version, Navmeshes = new NVA.NavmeshSection(version <= NVAVersion.Sekiro ? 2 : 4) };
        if (version != NVAVersion.EldenRing)
            nva.HasSection12 = false;
        if (version != NVAVersion.EldenRing)
            nva.Entries13 = null;
        if (version is not (NVAVersion.EldenRing or NVAVersion.ArmoredCore6))
            nva.Entries11 = null;
        else
            nva.Entries11.Add(new NVA.Entry11 { Unk00 = 0x3C2C2400 });
        nva.LevelConnectors.Add(new NVA.LevelConnector { Position = new Vector3(3, 1, 3), NavmeshID = 5 });
        return nva;
    }

    /// <summary>Joins the navmeshes of each set where their edges meet, with connections both ways.</summary>
    private void Connect(NavigationMap map)
    {
        var connectors = new Dictionary<(int, int), NVA.Connector>();
        foreach (var set in _game.Sets)
        {
            var meshes = map.Nva.Navmeshes.Where(e => NavigationMap.SetOf(e, _game) == set && map.FileOf(e)?.FaceCount > 0)
                .Select(e => new NavStitchMesh(e.NameID, map.FileOf(e).Mesh, Vector3.Zero, _kind.MapId, NavigationMap.EntryToMap(e))).ToList();
            foreach (var pair in NavigationStitch.Find(meshes, new NavStitchParameters { MaxSeparation = 0.3f, MaxStepHeight = 1 }))
            {
                if (!connectors.TryGetValue((pair.NameA, pair.NameB), out var connector))
                {
                    connector = connectors[(pair.NameA, pair.NameB)] = new NVA.Connector { MainNameID = pair.NameA, TargetNameID = pair.NameB, Unk14 = _random.Next(3) };
                    if (Sometimes(0.2))
                        connector.GraphConnections.Add(new NVA.GraphConnection { NodeIndex = _random.Next(9), OppositeNodeIndex = _random.Next(9) });
                }
                connector.NavMeshConnections.Add(new NVA.NavMeshConnection { FaceIndex = pair.FaceA, EdgeIndex = pair.EdgeA, OppositeFaceIndex = pair.FaceB, OppositeEdgeIndex = pair.EdgeB });
            }
        }
        map.Nva.Connectors.AddRange(connectors.Values);

        // Node banks name faces of the n set
        var filled = map.Nva.Navmeshes.Where(e => NavigationMap.SetOf(e, _game) == NavmeshSet.N && e.FaceCount > 0).ToList();
        for (int i = 0; i < 4; i++)
        {
            var bank = new NVA.NodeBank { BankID = i + 1, EntityID = 10010000 + i };
            for (int k = _random.Next(1, 7); k > 0; k--)
            {
                var entry = filled[_random.Next(filled.Count)];
                bank.Faces.Add(new NVA.NodeBankFace { CollisionID = entry.NameID, FaceIndex = _random.Next(entry.FaceCount) });
            }
            map.Nva.NodeBanks.Add(bank);
        }
    }

    /// <summary>A file with connections over a border, whose other side isn't there.</summary>
    private NvcFile Neighbour(string name, NVA nva, IReadOnlyDictionary<string, NavmeshFile> files)
    {
        var nvc = new NVC { MapUID = 1, OppositeMapUID = 2 };
        bool isA = name.StartsWith(_kind.MapId);
        foreach (var (entry, i) in nva.Navmeshes.Where(e => e.FaceCount > 0).Select((e, i) => (e, i)).Where(_ => Sometimes(0.7)))
        {
            int other = 1_444_437_000 + i;
            var connector = new NVC.Connector { MainNameID = isA ? entry.NameID : other, TargetNameID = isA ? other : entry.NameID, NavMeshConnections = [], GraphConnections = [] };
            string file = NavigationMap.FileNameFromEntry(_kind.MapId, entry, _game, files.Keys);
            var edges = files[file].Mesh.m_edges;
            for (int e = 0; e < edges.Count; e++)
            {
                if (edges[e].m_oppositeFace != uint.MaxValue || !Sometimes(0.2))
                    continue;
                int face = files[file].Mesh.m_faces.ToList().FindIndex(f => e < f.m_startEdgeIndex + f.m_numEdges);
                var (own, foreign) = ((face, e), (_random.Next(50), _random.Next(200)));
                var (a, b) = isA ? (own, foreign) : (foreign, own);
                connector.NavMeshConnections.Add(new NVA.NavMeshConnection { FaceIndex = a.Item1, EdgeIndex = a.Item2, OppositeFaceIndex = b.Item1, OppositeEdgeIndex = b.Item2 });
            }
            nvc.Connectors.Add(connector);
        }
        return new NvcFile { Name = name, Nvc = nvc };
    }

    /// <summary>Gates as damaged files have them.</summary>
    private void Spoil(NavigationMap map)
    {
        var gates = map.Nva.Navmeshes.SelectMany(e => e.GateNodes).ToList();
        void Change(Action<NVA.GateNode> change) => change(gates[_random.Next(gates.Count)]);
        Change(g => g.NodeSubID = -1);
        Change(g => g.NodeSubID = 40);
        Change(g => g.ConnectedNavmeshIndex = 900);
        Change(g => g.ConnectedNavmeshIndex = -1);
        Change(g => g.Position += Vector3.UnitX);
    }

    #endregion

    #region Navmesh files

    /// <summary>A file for an entry, or for one of its quarters, in the space the entry places it from.</summary>
    private HavokDocument Document(NVA.Navmesh entry, int? quarter)
    {
        var toMap = NavigationMap.EntryToMap(entry);
        Matrix4x4.Invert(toMap, out var toMesh);

        float size = quarter == null ? TileSize : TileSize / 2;
        var min = new Vector2(entry.Position.X, entry.Position.Z);
        if (quarter is int q)
            min += new Vector2(q % 2, q / 2) * size;
        var max = min + new Vector2(size);
        bool isLarge = NavigationMap.SetOf(entry, _game) == NavmeshSet.O;

        var triangles = Terrain(min, max).Select(p => Vector3.Transform(p, toMesh)).ToList();
        Vector3[] corners = [Ground(min.X, min.Y), Ground(max.X, min.Y), Ground(max.X, max.Y), Ground(min.X, max.Y)];
        var parameters = (isLarge ? NavGenParameters.DefaultO : NavGenParameters.DefaultN) with
        {
            FaceSize = isLarge ? 6 : 3,
            ContourError = 0.5f,
            Links = _game.HasMeshUserEdges,
            Borders = Enumerable.Range(0, 4).Select(i => (Vector3.Transform(corners[i], toMesh), Vector3.Transform(corners[(i + 1) % 4], toMesh))).ToList(),
        };
        var template = _template.ObjectsOf<IHavokNavMeshEdit>().Single();
        var generated = NavigationGenerator.Generate(triangles, parameters, template);
        if (!generated.Ok)
            throw new InvalidOperationException($"{_kind.Name} {entry.ModelID}: {generated.Error}");

        var document = NavGenFile.Build(_template, generated.Mesh);
        Decorate(document);
        return HavokFile.Read(HavokFile.Write(document), _kind.Profile);
    }

    /// <summary>What generated meshes don't have, but those of the games do.</summary>
    private void Decorate(HavokDocument document)
    {
        var mesh = document.ObjectsOf<IHavokNavMeshEdit>().Single();
        for (int f = 0; f < mesh.m_faceData.Count; f++)
            mesh.m_faceData[f] = _random.Next(8) switch { 0 => 1, 1 => 0x4008, 2 => unchecked((int)0x80000000), _ => 0 };
        foreach (var edge in mesh.m_edges.Where(e => e.m_oppositeFace != uint.MaxValue))
        {
            // Of the streaming section that the mesh is in
            if (Sometimes(0.1)) edge.m_oppositeFace |= 0xFFC00000;
            if (Sometimes(0.05)) edge.m_flags |= HavokNavEdgeFlags.EDGE_BLOCKED;
        }

        if (_game.HasMeshUserEdges)
        {
            if (Sometimes(0.5) && mesh.m_faces.FirstOrDefault(f => f.m_numUserEdges > 0) is { } face)
                mesh.m_edges[face.m_startUserEdgeIndex].m_oppositeFace = Sometimes(0.5) ? uint.MaxValue : 5u << 22;
        }
        if ((!_game.HasMeshUserEdges || Sometimes(0.3)) && Sometimes(0.7))
        {
            var setups = ((IHavokRootContainerEdit)document.Root).AddUserEdgeSetups(NavSetups.ArrayName, NavSetups.ArrayName);
            for (int i = _random.Next(1, 4); i > 0; i--)
            {
                int face2 = _random.Next(mesh.m_faces.Count);
                var target = NavigationOverlayBuilder.FaceCentre(mesh, _random.Next(mesh.m_faces.Count));
                if (NavSetups.Make(mesh, face2, target, target, Sometimes(0.5), _game) is { } setup)
                    setups.Add(setup with { WorldSpace = Sometimes(0.3) });
            }
        }
    }

    private float Height(float x, float z) =>
        MathF.Round((MathF.Sin(x * 0.4f + _phases[0]) + MathF.Sin(z * 0.3f + _phases[1]) + MathF.Sin((x + z) * 0.15f + _phases[2])) * 8) / 8;

    private Vector3 Ground(float x, float z) => new(x, Height(x, z), z);

    /// <summary>A part of the ground, with holes, steps and pillars.</summary>
    private List<Vector3> Terrain(Vector2 min, Vector2 max)
    {
        const float step = 1.5f;
        var triangles = new List<Vector3>();
        void Quad(Vector3 a, Vector3 b, Vector3 c, Vector3 d) => triangles.AddRange([a, b, c, a, c, d]);
        for (float x = min.X; x < max.X - 0.01f; x += step)
        for (float z = min.Y; z < max.Y - 0.01f; z += step)
        {
            // The same for both sets
            int cell = (int)(x / step) * 73856093 ^ (int)(z / step) * 19349663 ^ (int)(_phases[3] * 1000);
            var (a, b, c, d) = (Ground(x, z), Ground(x, z + step), Ground(x + step, z + step), Ground(x + step, z));
            switch ((uint)cell % 17)
            {
                case 0:
                    break;
                case 1:
                    // A block to stand on or walk around
                    var up = new Vector3(0, cell % 2 == 0 ? 1.5f : 4, 0);
                    Quad(a + up, b + up, c + up, d + up);
                    Quad(a, a + up, d + up, d);
                    Quad(b, c, c + up, b + up);
                    Quad(a, b, b + up, a + up);
                    Quad(d, d + up, c + up, c);
                    break;
                default:
                    Quad(a, b, c, d);
                    break;
            }
        }
        return triangles;
    }

    #endregion

    #region The template

    private dynamic New(string identity) => _set.Instantiate(_set.Registry.GetType(identity)).Object;

    private static dynamic Add(dynamic list)
    {
        dynamic item = Activator.CreateInstance(((object)list).GetType().GetGenericArguments()[0]);
        list.Add(item);
        return item;
    }

    private dynamic Tree()
    {
        var tree = New("hkcdStaticAabbTree");
        bool isFlat = _kind.Profile.Sdk == HavokSdk.Hk2014;
        tree.m_treePtr = New(isFlat ? "hkcdStaticTreeDefaultTreeStorage6" : "hkcdStaticAabbTree::Impl");
        // One node, as only trees with nodes count
        Add(isFlat ? tree.m_treePtr.m_nodes : tree.m_treePtr.m_tree.m_nodes);
        return tree;
    }

    /// <summary>A file of one triangle with the objects that the game's navmesh files have.</summary>
    private HavokDocument Template()
    {
        var mesh = New("hkaiNavMesh");
        var edit = (IHavokNavMeshEdit)mesh;
        edit.m_vertices.AddRange([new(0, 0, 0, 1), new(0, 0, 1, 1), new(1, 0, 1, 1)]);
        edit.m_faces.Add(edit.NewFace(0, 3, -1, 0, 2, 0));
        for (int i = 0; i < 3; i++)
            edit.m_edges.Add(edit.NewEdge(i, (i + 1) % 3, uint.MaxValue, uint.MaxValue, HavokNavEdgeFlags.EDGE_ORIGINAL, 0));
        edit.m_faceData.Add(0);
        edit.m_edgeData.AddRange([0, 0, 0]);
        (edit.m_faceDataStriding, edit.m_edgeDataStriding) = (1, 1);

        var variants = new List<object> { mesh };
        switch (_kind.Profile.Sdk)
        {
            case HavokSdk.Hk2014:
                variants.Add(Tree());
                break;
            case HavokSdk.Hk2018:
                var mediator = New("hkaiStaticTreeNavMeshQueryMediator");
                mediator.m_navMesh = mesh;
                mediator.m_tree = Tree();
                variants.Add(mediator);
                break;
            case HavokSdk.Hk2019:
                var iterator = New("hkaiNavMeshStaticTreeFaceIterator");
                iterator.m_tree = Tree();
                mesh.m_cachedFaceIterator = iterator;
                break;
        }
        if (_game.Game is "DS3" or "BB" or "SDT")
        {
            var graph = New("hkaiDirectedGraphExplicitCost");
            variants.Add(graph);
        }

        var root = New("hkRootLevelContainer");
        foreach (dynamic variant in variants)
        {
            var entry = Add(root.m_namedVariants);
            entry.m_name = ((object)variant).GetType().Name;
            entry.m_className = entry.m_name;
            entry.m_variant = variant;
        }
        byte[] data = _kind.Profile.Sdk == HavokSdk.Hk2014
            ? new HavokPackfileSerializer(_set).Write((object)root)
            : new HavokTagfileSerializer(_set, HavokFile.DialectFor(_kind.Profile.Sdk)).Write((object)root);
        return HavokFile.Read(data, _kind.Profile);
    }

    #endregion
}

/// <summary>What a <see cref="NavWorld"/> is like. Its navmeshes lie in a grid of Width by Depth.</summary>
public sealed record NavWorldKind(string Name, HavokProfile Profile, string MapId, int Width, int Depth)
{
    /// <summary>The map that the files are named after, if it is another.</summary>
    public string NameBase { get; init; }

    /// <summary>The NVC files.</summary>
    public string[] Neighbours { get; init; } = [];

    /// <summary>Whether entries have a rotation and a scale.</summary>
    public bool Turned { get; init; }

    /// <summary>Whether the last navmesh is split into quarters.</summary>
    public bool Quarters { get; init; }
}

/// <summary>Compact reference data for the linked Navigation tool generators, usable with -p:Only.</summary>
public static class NavOracle
{
    public static HavokDocument WithInitialCaches(HavokDocument document)
    {
        var copy = NavModelEdit.Clone(document);
        var mesh = copy.ObjectsOf<IHavokNavMeshEdit>().First();
        var concrete = (Havok.hk2018.hkaiNavMesh)mesh;
        concrete.m_clearanceCacheSeedingDataSet = new();
        foreach (float ceiling in new[] { 1f, 3.25f, 9f })
        {
            var cache = new Havok.hk2018.hkaiNavMeshClearanceCache { m_clearanceCeiling = ceiling, m_clearanceRealToIntMultiplier = 254f / ceiling };
            concrete.m_clearanceCacheSeedingDataSet.m_cacheDatas.Add(new() { m_initialCache = cache });
            for (int k = 0; k < mesh.m_edges.Count; k++)
                cache.m_mcpData.Add(new() { m_interpolant = (byte)(k % 127), m_clearance = (byte)(k % 245) });
            cache.m_vertexClearances.AddRange(Enumerable.Repeat((byte)89, mesh.m_vertices.Count));
            for (int f = 0; f < mesh.m_faces.Count; f++)
            {
                cache.m_faceOffsets.Add((uint)cache.m_edgePairClearances.Count);
                int n = NavUserEdges.LinkedEdges(mesh, f).Count;
                cache.m_edgePairClearances.AddRange(Enumerable.Repeat((byte)23, n * (n - 1) / 2));
                cache.m_edgePairClearances.Add(255);
            }
        }
        return copy;
    }

    public static string Hash(ReadOnlySpan<byte> bytes)
    {
        ulong value = 0xcbf29ce484222325;
        foreach (byte b in bytes) value = (value ^ b) * 0x100000001b3;
        return value.ToString("x16");
    }

    public static string Hash(HavokDocument document) => Hash(HavokFile.Write(document));

    public static string Points(IEnumerable<Vector3> points)
    {
        using var stream = new MemoryStream();
        using var writer = new BinaryWriter(stream);
        foreach (var p in points) { writer.Write(p.X); writer.Write(p.Y); writer.Write(p.Z); }
        return Hash(stream.ToArray());
    }

    public static NavigationMap Read(Fixtures fixtures, NavWorldKind kind)
    {
        var path = Path.Join(fixtures.Directory, "maps", kind.Name);
        if (!Directory.Exists(path)) path = NavWorld.Write(fixtures, kind);
        var fs = new Andre.IO.VFS.RealVirtualFileSystem(path, true);
        return NavigationReader.Read(fs, kind.MapId, kind.Profile, kind.Neighbours);
    }

    public static string Issues(IEnumerable<NavIssue> issues) => Hash(Encoding.UTF8.GetBytes(string.Join("\n", issues.Select(i =>
        $"{i.Severity}|{i.Key}|{i.MapId}|{i.NameID}|{i.Face}|{i.Gate}|{i.Room}"))));

    public static void Save(Fixtures fixtures, string name, object value) =>
        fixtures.Bytes(name, System.Text.Json.JsonSerializer.SerializeToUtf8Bytes(value));
}

/// <summary>A pair of adjoining rooms, an external room and a mesh with awkward quadtree boundaries.</summary>
public static class LegacyNavWorld
{
    public static NVM Mesh(bool big, float padding = 0.5f)
    {
        var polygons = new List<IReadOnlyList<Vector3>>();
        Vector3 V(int x, int z) => new(x * 1.375f - 0.3f, z * 0.17f, z * 1.1f - 0.6f);
        for (int x = 0; x < 5; x++)
        for (int z = 0; z < 4; z++)
            polygons.Add([V(x,z), V(x+1,z), V(x+1,z), V(x+1,z+1), V(x,z+1)]);
        return NvmModelEdit.FromPolygons(polygons, big, padding);
    }

    public static NvmMap Map(bool big)
    {
        const string id = "m12_03_00_00";
        var profile = big ? NvmGameProfile.DES : NvmGameProfile.DS1R;
        uint uid = NvmMap.UidOf(id);
        var a = Mesh(big);
        var b = Mesh(big, 0);
        var world = Matrix4x4.CreateTranslation(6.875f, 0, 0);
        var mcp = new MCP { BigEndian = big, Unk04 = 77 };
        var (lo, hi) = NvmGeometry.RoomBox(a, Matrix4x4.Identity, 0.25f, 2);
        mcp.Rooms.Add(new() { MapID = uid, LocalIndex = 0, BoundingBoxMin = lo, BoundingBoxMax = hi, ConnectedRoomIndices = [2] });
        (lo, hi) = NvmGeometry.RoomBox(b, world);
        mcp.Rooms.Add(new() { MapID = uid, LocalIndex = 1, BoundingBoxMin = lo, BoundingBoxMax = hi, ConnectedRoomIndices = [] });
        mcp.Rooms.Add(new() { MapID = uid+1, LocalIndex = 0, BoundingBoxMin = lo, BoundingBoxMax = hi, ConnectedRoomIndices = [0] });
        var mcg = new MCG { BigEndian = big, Unk04 = 123 };
        for (int i = 0; i < 4; i++)
            mcg = NvmModelEdit.WithNode(mcg, new Vector3(6.56f, 0.18f*i, 1.12f*i));
        mcg = NvmModelEdit.WithNode(mcg, new Vector3(46, 3, -20));
        string suffix = big ? "" : "A12";
        NvmMap Build() => NvmReader.Build(id, profile, [("n0001B3" + suffix, a), ("n0002B3" + suffix, b)],
            [(new("first", "n0001B3", default, default, default, null), Matrix4x4.Identity),
             (new("second", "N0002b3", default, default, default, null), world)], mcp, mcg);
        var map = Build();
        var flags = NvmModelEdit.MarkGates(map, map.Rooms[0], 0.02f, out _);
        a = NvmEdit.WithEntity(flags["n0001B3" + suffix], -1, 3914, [9, 10, 2, 9, 3]);
        b = flags["n0002B3" + suffix];
        map = Build();
        mcg = NvmEdit.WithEdge(map, mcg, 1, 0, 0, 9);
        mcg = NvmEdit.WithEdge(map, mcg, 0, 3, 1, 11);
        mcg = NvmEdit.WithEdge(map, mcg, 4, 2, 2, 50);
        return Build();
    }

    public static object Overlay(NavOverlay overlay) => overlay.Batches.Values.Select(b => new {
        Layer = b.Layer.ToString(), b.Key, b.FaceCount,
        Lines = NavOracle.Points(b.Lines.SelectMany(l => new[] { l.A, l.B })),
        Triangles = NavOracle.Points(b.Triangles.SelectMany(t => new[] { t.A, t.B, t.C })),
    });
}
