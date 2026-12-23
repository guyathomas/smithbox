using System.Numerics;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using Andre.IO.VFS;
using Havok;
using Havok.Files;
using Havok.Shared;
using Smithbox.Parity.Nav;
using SoulsFormats;
using StudioCore.Editors.MapEditor;

static class Program
{
    // Fuzz <out> <first seed> <count> <damage 0..2> <steps>
    static int Main(string[] a)
    {
        string root = a[0];
        int first = int.Parse(a[1]), count = int.Parse(a[2]), damage = int.Parse(a[3]), steps = int.Parse(a[4]);
        Directory.CreateDirectory(root);
        var worlds = new Dictionary<int, NavWorld>();
        for (int seed = first; seed < first + count; seed++)
        {
            int k = seed % NavWorld.Kinds.Length;
            if (!worlds.TryGetValue(k, out var world))
                worlds[k] = world = new NavWorld(NavWorld.Kinds[k]);
            var fuzz = new Fuzz(seed, damage, NavWorld.Kinds[k], world, Path.Join(root, $"s{seed}"));
            File.WriteAllText(Path.Join(root, $"s{seed}", "script.jsonl"), fuzz.Run(steps));
        }
        Console.WriteLine($"{count} seeds; " + string.Join(", ", Fuzz.Stats.OrderBy(s => s.Key).Select(s => $"{s.Key} {s.Value}")));
        return 0;
    }
}

public sealed class Hash
{
    ulong _v = 0xcbf29ce484222325;
    public Hash Add(ReadOnlySpan<byte> bytes) { foreach (byte b in bytes) _v = (_v ^ b) * 0x100000001b3; return this; }
    public Hash Add(int v) => Add(BitConverter.GetBytes(v));
    // Every NaN counts as one
    public Hash F(float f) => Add(Fuzz.B(f));
    public Hash Add(Vector3 v) => F(v.X).F(v.Y).F(v.Z);
    public override string ToString() => _v.ToString("x16");
    public static string Of(ReadOnlySpan<byte> bytes) => new Hash().Add(bytes).ToString();
}

public sealed class Fuzz
{
    public static readonly Dictionary<string, int> Stats = new();
    static readonly JsonSerializerOptions Options = new() { DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull, IncludeFields = true, Converters = { new JsonStringEnumConverter() } };

    readonly Random _r; readonly int _damage; readonly NavWorldKind _kind; readonly NavWorld _world; readonly string _dir; readonly NavGameProfile _game;
    readonly string _mapId; readonly string[] _nvcNames; readonly StringBuilder _out = new();
    NavigationMap _map;

    public Fuzz(int seed, int damage, NavWorldKind kind, NavWorld world, string dir)
    {
        _r = new Random(seed * 7919 + damage); _damage = damage; _kind = kind; _world = world; _dir = dir; _game = NavGameProfile.For(kind.Profile);
        _mapId = kind.MapId;
        _nvcNames = _game.HasNvc ? [$"{_mapId}_m60_45_36_00", $"m60_43_36_00_{_mapId}", $"{_mapId}_{_mapId}", "m60_11_11_00_m60_11_12_00"] : [];
        if (_game.HasNvc) _nvcNames = _nvcNames.Where(_ => Sometimes(0.7)).ToArray();
    }

    public static int B(float f) => float.IsNaN(f) ? 0x7FC00000 : BitConverter.SingleToInt32Bits(f);
    static int[] Bits(Vector3 v) => [B(v.X), B(v.Y), B(v.Z)];
    static int[] Raw(Vector3 v) => [BitConverter.SingleToInt32Bits(v.X), BitConverter.SingleToInt32Bits(v.Y), BitConverter.SingleToInt32Bits(v.Z)];
    static int[] Matrix(Matrix4x4 m) => [.. Enumerable.Range(0, 16).Select(i => BitConverter.SingleToInt32Bits(m[i / 4, i % 4]))];
    static int[] MatrixB(Matrix4x4 m) => [.. Enumerable.Range(0, 16).Select(i => B(m[i / 4, i % 4]))];
    bool Sometimes(double p) => _r.NextDouble() < p;
    bool Damage(double p) => _damage > 0 && _r.NextDouble() < p;
    float Between(float min, float max) => min + (max - min) * _r.NextSingle();
    T Of<T>(IReadOnlyList<T> items) => items[_r.Next(items.Count)];

    float Odd() => Of([float.NaN, float.PositiveInfinity, float.NegativeInfinity, 1e30f, -1e30f, 1e18f, -0f, 0f, 1e-30f, float.MaxValue, 1e7f, 3e19f]);
    float Coord(float min, float max) => Damage(0.02) ? Odd() : Sometimes(0.3) ? MathF.Round(Between(min, max)) : Between(min, max);
    Vector3 Point() => new(Coord(-3, 40), Coord(-3, 5), Coord(-3, 40));

    #region The map

    static readonly int[] ModelPool = [1000, 1010, 1020, 1030, 1040, 1050, 1060, 1070, 1080, 1090, 443600, 443610, 900000, 7, 0];

    void Write()
    {
        var nva = _world.NewNva();
        nva.LevelConnectors.Clear();
        if (nva.Entries11 != null && Sometimes(0.3)) nva.Entries11.Clear();
        string nameBase = _kind.NameBase != null && Sometimes(0.6) ? _kind.NameBase : _mapId;
        int models = _r.Next(1, Sometimes(0.2) ? 36 : 12);
        var ns = new List<NVA.Navmesh>();
        var tiles = new List<Vector3>();
        int stride = Math.Max(1, (int)Math.Ceiling(Math.Sqrt(models)));
        var used = new HashSet<int>();
        for (int i = 0; i < models; i++)
        {
            int model = Sometimes(0.85) ? 2000 + i * 10 : Sometimes(0.15) ? Of([-1, -5, 1_000_000, 999_999]) : Of(ModelPool);
            var at = new Vector3(i % stride * 8, MathF.Round(Between(-2, 2)), i / stride * 8);
            var e = Entry(nva, at);
            e.ModelID = model;
            e.NameID = (int)(_game.ExpectedNameId(nameBase, i, model) ?? (uint)(777000 + i * 3));
            if (_game.HasQuarters && Sometimes(0.15)) e.Unk50 = Of([0x0001, 0x0101, 0x0201, 0x0301, 0x0301, 0x0501, 0xFF00, -1, 0x7FFF01]);
            if (Damage(0.08)) e.NameID = Of([-1, 0, 5, int.MaxValue, int.MinValue, 1_000_000_000, 2_000_000_000]);
            if (Damage(0.05) && i > 0) e.NameID = Of(ns).NameID;
            if (Damage(0.1) && i > 0) e.ModelID = Of(ns).ModelID;
            ns.Add(e); nva.Navmeshes.Add(e);
        }
        if (_game.HasOSet)
            foreach (var n in ns)
            {
                if (Damage(0.1)) continue;
                var o = Entry(nva, n.Position);
                (o.ModelID, o.NameID, o.Rotation, o.Scale) = (n.ModelID, (int)_game.MirrorOf((uint)n.NameID), n.Rotation, n.Scale);
                if (Damage(0.05)) o.ModelID = Of(ns).ModelID;
                if (Damage(0.05)) o.NameID = Of([-1, 0, -2]);
                nva.Navmeshes.Add(o);
            }
        if (Damage(0.1))
        {
            var shuffled = nva.Navmeshes.OrderBy(_ => _r.Next()).ToList();
            nva.Navmeshes.Clear(); nva.Navmeshes.AddRange(shuffled);
        }

        var files = new Dictionary<string, NavmeshFile>();
        foreach (var e in nva.Navmeshes)
        {
            var name = NavigationMap.FileNameFromEntry(_mapId, e, _game, [NavigationMap.MeshName(nameBase, NavmeshSet.N, 0)]);
            if (NavigationMap.IsOpenWorld(_mapId))
            {
                var q = NavigationMap.QuarterOf(e, _game);
                name = q != null ? NavigationMap.QuarterName(nameBase, e.ModelID, q.Value) : NavigationMap.MeshName(nameBase, NavigationMap.SetOf(e, _game), e.ModelID);
            }
            if (files.ContainsKey(name) || Sometimes(0.2)) { if (files.TryGetValue(name, out var f)) e.FaceCount = f.FaceCount; else e.Unk4C = 1; continue; }
            var document = Sometimes(0.12) ? NavModelEdit.EmptyCopy(_world._template) : Document();
            files[name] = NavigationReader.FromDocument(name, document);
            e.FaceCount = files[name].FaceCount;
            if (Damage(0.03)) e.FaceCount = _r.Next(-5, 50);
        }
        NavModelEdit.RecomputeFaceDataIndex(nva, _game);
        if (files.Count == 0) files[NavigationMap.MeshName(nameBase, NavmeshSet.N, 2000)] = NavigationReader.FromDocument(NavigationMap.MeshName(nameBase, NavmeshSet.N, 2000), Document());

        var map = new NavigationMap(_mapId, nva, files, [], _game);
        Connect(map);
        var nvcs = _nvcNames.Select(name => Nvc(map, name)).ToList();
        for (int i = _r.Next(4); i > 0; i--)
        {
            var bank = new NVA.NodeBank { BankID = i, EntityID = i * 3 };
            for (int k = _r.Next(12); k > 0; k--) bank.Faces.Add(new NVA.NodeBankFace { CollisionID = Of(nva.Navmeshes).NameID, FaceIndex = _r.Next(-1, 30) });
            nva.NodeBanks.Add(bank);
        }
        if (Sometimes(0.8))
            try { NavGates.Rebuild(map, nva.Navmeshes, NavigationMap.EntryToMap, Of([0.05f, 1f, 3f, 5f])); } catch (Exception) { }
        foreach (var e in nva.Navmeshes)
        {
            if (Sometimes(0.15))
                for (int i = _r.Next(1, Sometimes(0.2) ? 24 : 5); i > 0; i--)
                    e.GateNodes.Add(new NVA.GateNode { Position = Point(), ConnectedNavmeshIndex = (short)_r.Next(-1, nva.Navmeshes.Count + 1), NodeSubID = (short)_r.Next(-1, 5), NeighbourGateNodeCosts = Enumerable.Range(0, _game.GateCostsPerGate ? _r.Next(0, 9) : 16).Select(_ => (short)_r.Next(-1, 30000)).ToList() });
            foreach (var g in e.GateNodes)
            {
                if (Damage(0.03)) g.NodeSubID = (short)Of([-1, 0, 1, 2, 40, short.MinValue, short.MaxValue]);
                if (Damage(0.03)) g.ConnectedNavmeshIndex = (short)Of([-1, 0, 1, 2, 900, short.MinValue, short.MaxValue]);
                if (Damage(0.03)) g.Position = new Vector3(Odd(), g.Position.Y, g.Position.Z);
                for (int i = 0; i < g.NeighbourGateNodeCosts.Count; i++) if (Sometimes(0.02)) g.NeighbourGateNodeCosts[i] = (short)_r.Next(short.MinValue, short.MaxValue);
                if (_game.GateCostsPerGate && Damage(0.05)) g.NeighbourGateNodeCosts = Enumerable.Range(0, _r.Next(0, 25)).Select(_ => (short)_r.Next(-1, 999)).ToList();
            }
        }
        Save(NavigationReader.NvaPath(_mapId, _game), nva.Write());
        var binder = new BND4 { Version = "07D7R6" };
        int id = 10000;
        foreach (var f in files.Values)
            binder.Files.Add(new BinderFile(Binder.FileFlags.Flag1, id += _r.Next(3), $"N:/Map/{_mapId}/{f.Name}.hkx", HavokFile.Write(f.Document)));
        Save(NavigationReader.NvmPath(_mapId, _game), binder.Write());
        foreach (var n in nvcs) Save(NavigationReader.NvcPath(n.Name), n.Nvc.Write());
    }

    void Save(string path, byte[] data)
    {
        path = _dir + path; Directory.CreateDirectory(Path.GetDirectoryName(path)); File.WriteAllBytes(path, data);
    }

    NVA.Navmesh Entry(NVA nva, Vector3 at)
    {
        var e = new NVA.Navmesh { Position = at, PositionW = 1, Unk50 = _game.NewEntryUnk50, Unk3C = _r.Next(3), ConnectedNavmeshes = Enumerable.Repeat(0, nva.Navmeshes.Version == 4 && nva.Version != NVA.NVAVersion.Duskbloods ? 12 : _r.Next(4)).ToList() };
        if (Sometimes(_kind.Turned ? 0.8 : 0.25)) e.Rotation = new Vector3(Between(-0.3f, 0.3f), Between(-3, 3), Between(-0.3f, 0.3f));
        else if (Sometimes(0.1)) e.Rotation = new Vector3(0, 9e-5f, Of([0, 9e-5f]));
        if (Sometimes(0.2)) e.Scale = new Vector3(Between(0.5f, 1.5f), Between(0.5f, 1.5f), Between(-1.5f, 1.5f));
        if (Damage(0.04)) e.Scale = new Vector3(0, 1, 1);
        if (Damage(0.03)) e.Rotation = new Vector3(Odd(), 0, 0);
        if (Damage(0.03)) e.Position = new Vector3(Odd(), 0, Odd());
        if (Sometimes(0.1)) e.Position = new Vector3(-0f, e.Position.Y, -0f);
        return e;
    }

    HavokDocument Document()
    {
        var document = NavModelEdit.Clone(_world._template);
        var mesh = document.ObjectsOf<IHavokNavMeshEdit>().First();
        Fill(mesh);
        var root = (IHavokRootContainerEdit)document.Root;
        dynamic rawRoot = document.Root;
        // A second navmesh, at times before the first
        if (Sometimes(0.06))
        {
            dynamic second = _world.New("hkaiNavMesh");
            Fill((IHavokNavMeshEdit)second);
            var entry = NavWorld.Add(rawRoot.m_namedVariants);
            (entry.m_name, entry.m_className) = ("hkaiNavMesh", "hkaiNavMesh");
            entry.m_variant = second;
            if (Sometimes(0.5)) { rawRoot.m_namedVariants.RemoveAt(rawRoot.m_namedVariants.Count - 1); rawRoot.m_namedVariants.Insert(0, entry); }
        }
        if (Sometimes(0.7))
            foreach (var tree in NavigationTree.TreesOf(document, mesh))
                try { NavigationTree.Build(mesh).WriteTo(tree); } catch (Exception) { }
        if (document.ObjectsOf<IHavokDirectedGraphEdit>().FirstOrDefault() is { } graph)
            graph.Replace(Enumerable.Range(0, _r.Next(5)).Select(_ => new Vector4(Point(), Of([0f, 1f, -0f]))).ToList(), Enumerable.Range(0, _r.Next(5)).Select(_ => (IReadOnlyList<(int, float)>)Enumerable.Range(0, _r.Next(3)).Select(i => (i, Between(0, 9))).ToList()).ToList());
        if (Sometimes(0.35))
        {
            for (int n = Sometimes(0.1) ? 2 : 1; n > 0; n--)
            {
                var setups = root.AddUserEdgeSetups(NavSetups.ArrayName, NavSetups.ArrayName);
                for (int i = _r.Next(0, 4); i > 0; i--)
                {
                    HavokUserEdgeSetup setup = null;
                    try { setup = NavSetups.Make(mesh, _r.Next(Math.Max(1, mesh.m_faces.Count)), Point(), Point(), Sometimes(0.5), _game); } catch (Exception) { }
                    if (setup != null) setups.Add(setup with { WorldSpace = Sometimes(0.4), HalfExtentsB = new Vector4(Between(0, 2), 1, Between(0, 2), Of([0f, 1f])) });
                }
            }
        }
        return HavokFile.Read(HavokFile.Write(document), _kind.Profile);
    }

    void Fill(IHavokNavMeshEdit mesh)
    {
        mesh.m_faces.Clear(); mesh.m_edges.Clear(); mesh.m_vertices.Clear(); mesh.m_faceData.Clear(); mesh.m_edgeData.Clear();
        int w = _r.Next(1, Sometimes(0.15) ? 14 : 5), h = _r.Next(1, Sometimes(0.15) ? 14 : 5);
        float sx = 8f / w, sz = 8f / h;
        bool flat = Sometimes(0.25), even = Sometimes(0.5);
        for (int z = 0; z <= h; z++)
            for (int x = 0; x <= w; x++)
                mesh.m_vertices.Add(new Vector4(x * sx + (even || x == 0 || x == w ? 0 : Between(-0.4f, 0.4f) * sx), flat ? 0 : even ? MathF.Round(Between(-1, 1) * 4) / 4 : Between(-1, 1), z * sz + (even || z == 0 || z == h ? 0 : Between(-0.4f, 0.4f) * sz), 1));
        for (int i = 0; i < mesh.m_vertices.Count; i++)
            if (Damage(0.004)) mesh.m_vertices[i] = new Vector4(Odd(), mesh.m_vertices[i].Y, Odd(), 1);
        int V(int x, int z) => z * (w + 1) + x;
        var faces = new List<int[]>();
        for (int z = 0; z < h; z++)
            for (int x = 0; x < w; x++)
            {
                if (Sometimes(0.08)) continue;
                int[] quad = [V(x, z), V(x, z + 1), V(x + 1, z + 1), V(x + 1, z)];
                if (Sometimes(0.5)) faces.Add(quad);
                else { faces.Add([quad[0], quad[1], quad[2]]); faces.Add([quad[0], quad[2], quad[3]]); }
            }
        if (Damage(0.1)) faces.Add([V(0, 0), V(0, 0), V(1, 1)]);
        if (Damage(0.05)) faces.Add([V(0, 0), V(1, 1)]);
        if (Damage(0.05)) faces.Add([]);
        var ends = new Dictionary<(int, int), (int Edge, int Face)>();
        foreach (var f in faces)
        {
            int start = mesh.m_edges.Count;
            for (int i = 0; i < f.Length; i++)
            {
                int a = f[i], b = f[(i + 1) % f.Length];
                uint oe = uint.MaxValue, of = uint.MaxValue;
                if (ends.TryGetValue((b, a), out var other) && Sometimes(0.97))
                {
                    (oe, of) = ((uint)other.Edge, (uint)other.Face);
                    (mesh.m_edges[other.Edge].m_oppositeEdge, mesh.m_edges[other.Edge].m_oppositeFace) = ((uint)mesh.m_edges.Count, (uint)mesh.m_faces.Count);
                }
                ends[(a, b)] = (mesh.m_edges.Count, mesh.m_faces.Count);
                mesh.m_edges.Add(mesh.NewEdge(a, b, oe, of, HavokNavEdgeFlags.EDGE_ORIGINAL, 0));
            }
            mesh.m_faces.Add(mesh.NewFace(start, (short)f.Length, -1, 0, (short)_r.Next(3), 0));
        }
        int inner = mesh.m_edges.Count;
        foreach (var e in mesh.m_edges)
        {
            if (Sometimes(0.05)) e.m_flags |= HavokNavEdgeFlags.EDGE_BLOCKED;
            if (e.m_oppositeFace != uint.MaxValue && Sometimes(0.05)) e.m_oppositeFace |= 0xFFC00000;
            if (Damage(0.01)) e.m_oppositeFace = Of([0u, 5u << 22, 0x3FFFFFu, 0xFFFFFFFEu, 0xFFC00001u, 1u]);
        }
        if ((_game.HasMeshUserEdges || Sometimes(0.1)) && inner > 0)
            for (int f = 0; f < mesh.m_faces.Count; f++)
            {
                if (!Sometimes(0.12)) continue;
                int n = _r.Next(1, 4);
                (mesh.m_faces[f].m_startUserEdgeIndex, mesh.m_faces[f].m_numUserEdges) = (mesh.m_edges.Count, (short)n);
                for (int i = 0; i < n; i++)
                    mesh.m_edges.Add(mesh.NewEdge(_r.Next(mesh.m_vertices.Count), _r.Next(mesh.m_vertices.Count), (uint)_r.Next(inner), Sometimes(0.1) ? Of([uint.MaxValue, 5u << 22, 0x3FFFFFu]) : (uint)_r.Next(mesh.m_faces.Count) | (Sometimes(0.2) ? 0xFFC00000 : 0), HavokNavEdgeFlags.EDGE_USER | (Sometimes(0.2) ? HavokNavEdgeFlags.EDGE_BLOCKED : 0), Between(0, 4)));
            }
        if (_damage > 1)
        {
            if (Damage(0.03) && mesh.m_edges.Count > 0) mesh.m_edges[_r.Next(mesh.m_edges.Count)].m_a = Of([-1, 100000, int.MaxValue, int.MinValue]);
            if (Damage(0.03) && mesh.m_faces.Count > 0) mesh.m_faces[_r.Next(mesh.m_faces.Count)].m_startEdgeIndex = Of([-1, 100000, mesh.m_edges.Count - 1, int.MaxValue - 2]);
            if (Damage(0.03) && mesh.m_faces.Count > 0) mesh.m_faces[_r.Next(mesh.m_faces.Count)].m_numEdges = Of(new short[] { -1, 0, 1, 2, 100, short.MaxValue, short.MinValue });
            if (Damage(0.03) && mesh.m_faces.Count > 0) { var face = mesh.m_faces[_r.Next(mesh.m_faces.Count)]; (face.m_startUserEdgeIndex, face.m_numUserEdges) = (Of([-1, 0, 99999]), Of(new short[] { -1, 1, 3 })); }
        }
        int striding = Sometimes(0.8) ? 1 : Of([0, 2, 3, -1]);
        mesh.m_faceDataStriding = striding;
        for (int i = mesh.m_faces.Count * Math.Max(1, striding) - (Sometimes(0.05) ? 1 : 0); i > 0; i--) mesh.m_faceData.Add(Of([0, 0, 0, 1, 0x4008, int.MinValue, -1]));
        mesh.m_edgeDataStriding = 1;
        for (int i = mesh.m_edges.Count; i > 0; i--) mesh.m_edgeData.Add(_r.Next(3));
        mesh.m_aabb.Set(new Vector4(0, -1, 0, 0), new Vector4(8, 1, 8, Of([0f, -0f, 1f])));
    }

    void Connect(NavigationMap map)
    {
        var list = map.Nva.Navmeshes;
        if (list.Count == 0) return;
        for (int c = _r.Next(1, 3 * list.Count + 2); c > 0; c--)
        {
            int ia = _r.Next(list.Count), ib = _r.Next(list.Count);
            var (a, b) = (list[ia], list[ib]);
            var (ma, mb) = (map.FileOf(a)?.Mesh, map.FileOf(b)?.Mesh);
            if (a == b && !Damage(0.5)) continue;
            var k = new NVA.Connector { MainNameID = a.NameID, TargetNameID = b.NameID, Unk14 = _r.Next(3) };
            if (Damage(0.03)) k.TargetNameID = 12345;
            if (ma != null && mb != null && ma.m_edges.Count > 0 && mb.m_edges.Count > 0)
            {
                var (wa, wb) = (NavigationMap.EntryToMap(a), NavigationMap.EntryToMap(b));
                Vector3 P(IHavokNavMeshEdit m, int v, Matrix4x4 w) => v >= 0 && v < m.m_vertices.Count ? Vector3.Transform(new Vector3(m.m_vertices[v].X, m.m_vertices[v].Y, m.m_vertices[v].Z), w) : default;
                var open = Enumerable.Range(0, ma.m_edges.Count).Where(i => ma.m_edges[i].m_oppositeFace == uint.MaxValue).ToList();
                var other = Enumerable.Range(0, mb.m_edges.Count).Where(i => mb.m_edges[i].m_oppositeFace == uint.MaxValue).ToList();
                if (open.Count > 0 && other.Count > 0)
                    for (int n = _r.Next(0, Sometimes(0.15) ? 40 : 7); n > 0; n--)
                    {
                        int ea = Of(open), eb = Of(other);
                        if (Sometimes(0.6))
                        {
                            var middle = (P(ma, ma.m_edges[ea].m_a, wa) + P(ma, ma.m_edges[ea].m_b, wa)) / 2;
                            eb = other.OrderBy(i => Vector3.Distance(middle, (P(mb, mb.m_edges[i].m_a, wb) + P(mb, mb.m_edges[i].m_b, wb)) / 2)).First();
                        }
                        if (Damage(0.03)) ea = Of([-1, 99999, int.MinValue]);
                        if (Damage(0.03)) eb = Of([-1, 99999, int.MinValue]);
                        k.NavMeshConnections.Add(new NVA.NavMeshConnection { FaceIndex = _r.Next(-1, 20), EdgeIndex = ea, OppositeFaceIndex = _r.Next(-1, 20), OppositeEdgeIndex = eb });
                    }
            }
            map.Nva.Connectors.Add(k);
            if (Sometimes(0.75))
                map.Nva.Connectors.Add(new NVA.Connector { MainNameID = k.TargetNameID, TargetNameID = k.MainNameID, NavMeshConnections = k.NavMeshConnections.Select(n => new NVA.NavMeshConnection { FaceIndex = n.OppositeFaceIndex, EdgeIndex = n.OppositeEdgeIndex, OppositeFaceIndex = n.FaceIndex, OppositeEdgeIndex = n.EdgeIndex }).ToList() });
        }
    }

    NvcFile Nvc(NavigationMap map, string name)
    {
        var nvc = new NVC { MapUID = 1, OppositeMapUID = 2 };
        for (int c = _r.Next(6); c > 0; c--)
        {
            int A() => Sometimes(0.7) ? Of(map.Nva.Navmeshes).NameID : 99;
            var k = new NVC.Connector { MainNameID = A(), TargetNameID = A() };
            for (int n = _r.Next(6); n > 0; n--) k.NavMeshConnections.Add(new NVA.NavMeshConnection { FaceIndex = _r.Next(-1, 20), EdgeIndex = _r.Next(-1, 60), OppositeFaceIndex = _r.Next(-1, 20), OppositeEdgeIndex = _r.Next(-1, 60) });
            nvc.Connectors.Add(k);
        }
        return new NvcFile { Name = name, Nvc = nvc };
    }

    #endregion

    #region The script

    List<NVA.Navmesh> List => _map.Nva.Navmeshes;
    int Index(NVA.Navmesh e) => e == null ? -1 : List.FindIndex(x => ReferenceEquals(x, e));

    NavigationMap Read() => NavigationReader.Read(new RealVirtualFileSystem(_dir, true), _mapId, _kind.Profile, _nvcNames);

    string State()
    {
        // The bytes differ in the bits of a NaN only
        foreach (var e in List) foreach (var g in e.GateNodes) g.Position = Canon(g.Position);
        var hash = new Hash().Add(_map.Nva.Write(DCX.Type.None));
        foreach (var n in _map.Nvcs) hash.Add(n.Nvc.Write(DCX.Type.None));
        return hash.ToString();
    }

    static Vector3 Canon(Vector3 v) => new(BitConverter.Int32BitsToSingle(B(v.X)), BitConverter.Int32BitsToSingle(B(v.Y)), BitConverter.Int32BitsToSingle(B(v.Z)));

    static string DocOf(HavokDocument d) => d == null ? null : Hash.Of(HavokFile.Write(d));

    void Line(object o) => _out.Append(JsonSerializer.Serialize(o, Options)).Append('\n');

    void Reset() { _map = Read(); }

    public string Run(int steps)
    {
        if (Directory.Exists(_dir)) Directory.Delete(_dir, true);
        Write();
        Reset();
        Line(new { MapId = _mapId, Game = _kind.Profile.Game, Nvcs = _nvcNames, _map.NameBase, _map.MapUid, State = State(), Info = Info() });
        for (int i = 0; i < steps; i++)
        {
            if (i > 0 && i % 12 == 0) { Reset(); Line(new { Op = "Reset", State = State() }); }
            Step();
        }
        return _out.ToString();
    }

    object Try(Func<object> f) { try { return f(); } catch (Exception e) when (e is ArgumentOutOfRangeException or IndexOutOfRangeException or InvalidOperationException) { return "THREW"; } }

    object Info() => new
    {
        Files = _map.Files.Values.Select(f => new
        {
            f.Name, f.BinderId, f.HasMediator, f.FaceCount,
            Trees = f.Mesh == null ? -1 : NavigationTree.TreesOf(f.Document, f.Mesh).Count,
            Tree = Try(() => TreeOf(f.Mesh)),
            Written = DocOf(f.Document), Setups = NavSetups.Of(f.Document)?.Setups.Count ?? 0,
            Empty = DocOf(NavModelEdit.EmptyCopy(f.Document)),
        }),
        Entries = List.Select(e => new
        {
            Set = NavigationMap.SetOf(e, _game), Quarter = NavigationMap.QuarterOf(e, _game) ?? -1, File = _map.FileNameOf(e),
            FileFromEntry = NavigationMap.FileNameFromEntry(_map.MapId, e, _game, _map.Files.Keys),
            InSets = new[] { NavmeshSet.N, NavmeshSet.O }.Select(set => Index(NavigationMap.EntryInSet(_map.Nva, e, set, _game))),
            ToMap = MatrixB(NavigationMap.EntryToMap(e)), IsPlaced = NavigationMap.EntryPlacement(e) != null, Find = Index(_map.FindNavmesh(e.NameID)),
        }),
        Views = NavigationRemap.Connections(_map).Aggregate(new Hash(), (h, c) => h.Add(c.MainNameID).Add(c.TargetNameID).Add(c.Nvc == null ? -1 : _map.Nvcs.ToList().IndexOf(c.Nvc)).Add(c.Connection.EdgeIndex).Add(c.Connection.OppositeFaceIndex)).ToString(),
        Uid = (int?)_map.MapUid,
    };

    static string TreeOf(IHavokNavMeshEdit mesh)
    {
        var tree = NavigationTree.Build(mesh);
        var hash = new Hash().F(tree.DomainMin.X).F(tree.DomainMin.Y).F(tree.DomainMin.Z).F(tree.DomainMin.W).F(tree.DomainMax.X).F(tree.DomainMax.Y).F(tree.DomainMax.Z);
        foreach (var n in tree.Nodes) hash.Add([n.X, n.Y, n.Z, n.HiData]).Add(n.LoData);
        return hash.ToString();
    }

    void Apply(IReadOnlyList<NavFileChange> changes)
    {
        var files = _map.Files.ToDictionary();
        foreach (var c in changes)
            if (c.After == null) files.Remove(c.Name); else files[c.Name] = NavigationReader.FromDocument(c.Name, c.After);
        _map = new NavigationMap(_map.MapId, _map.Nva, files, _map.Nvcs, _game);
    }

    static object Changes(IEnumerable<NavFileChange> files) => files.Select(f => new { f.Name, Before = DocOf(f.Before), After = DocOf(f.After) }).ToList();

    object Gates(NavGateEditResult r) => new { r.Added, r.Removed, Touched = r.Touched.Select(Index).Order(), r.Error };

    object Model(NavModelEditResult r) => new { r.Error, Nvcs = r.Changes.NvcsChanged.Select(n => _map.Nvcs.ToList().IndexOf(n)).Order(), Added = r.Added is { } a ? new[] { Index(a.N), Index(a.O) } : null, Files = Changes(r.Files) };

    static object Overlay(NavOverlay o) => new
    {
        Without = o.UserEdgesWithoutTarget,
        Batches = o.Batches.Values.Select(b =>
        {
            var hash = new Hash();
            b.Lines.ForEach(l => hash.Add(l.A).Add(l.B));
            b.Triangles.ForEach(t => hash.Add(t.A).Add(t.B).Add(t.C));
            return new { Layer = (int)b.Layer, b.Key, Lines = b.Lines.Count, Triangles = b.Triangles.Count, b.FaceCount, Hash = hash.ToString() };
        }).ToList(),
    };

    void Do(string op, object args, Func<object> run)
    {
        object result; bool threw = false;
        Line(new { Op = "Begin", Name = op });
        try { result = run(); }
        catch (Exception e) when (e is ArgumentOutOfRangeException or IndexOutOfRangeException or InvalidOperationException or KeyNotFoundException) { result = null; threw = true; }
        string state = null;
        if (threw) { Reset(); }
        state = State();
        Line(new { Op = op, Args = args, Result = result, Threw = threw ? true : (bool?)null, State = state });
        string key = op + (threw ? " threw" : "");
        Stats[key] = Stats.GetValueOrDefault(key) + 1;
    }

    Matrix4x4 World()
    {
        if (Sometimes(0.3)) return Matrix4x4.Identity;
        if (Damage(0.05)) return new Matrix4x4();
        if (Damage(0.05)) { var m = Matrix4x4.Identity; m.M41 = Odd(); return m; }
        return Matrix4x4.CreateScale(Between(0.5f, 2)) * Matrix4x4.CreateRotationY(Between(-3, 3)) * Matrix4x4.CreateRotationX(Between(-1, 1)) * Matrix4x4.CreateTranslation(new Vector3(Between(-9, 9), Between(-9, 9), Between(-9, 9)));
    }

    void Step()
    {
        var world = World();
        bool own = Sometimes(0.6);
        Func<NVA.Navmesh, Matrix4x4> toMap = own ? NavigationMap.EntryToMap : e => NavigationMap.EntryToMap(e) * world;
        var W = own ? null : Matrix(world);
        var set = Sometimes(0.5) ? NavmeshSet.O : NavmeshSet.N;
        var withGates = List.Where(e => e.GateNodes.Count > 0).ToList();
        var files = _map.Files.Values.ToList();
        if (List.Count == 0) return;
        int kind = _r.Next(30);
        switch (kind)
        {
            case 0:
                Do("Status", null, () => List.Select(e => new
                {
                    Gates = e.GateNodes.Select((_, g) => (int)NavGates.Status(_map, e, g)).ToList(),
                    Partners = e.GateNodes.Select((_, g) => NavGates.Partner(_map, e, g) is { } p ? new[] { Index(p.Entry), p.Gate } : new[] { -1, -1 }).ToList(),
                    Neighbours = NavGates.Neighbours(_map, e).Select(Index).ToList(),
                }).ToList());
                break;
            case 1: case 2: case 3:
            {
                var owners = Sometimes(0.3) ? List.ToList() : Enumerable.Range(0, _r.Next(1, 8)).Select(_ => Of(List)).ToList();
                float join = Of([0.01f, 0.5f, 1, 3, 5, 0, -1, float.PositiveInfinity, float.NaN]);
                Do("Rebuild", new { W, Owners = owners.Select(Index).ToList(), Join = BitConverter.SingleToInt32Bits(join) }, () => Gates(NavGates.Rebuild(_map, owners, toMap, join)));
                break;
            }
            case 4:
            {
                var pairs = Enumerable.Range(0, _r.Next(1, 7)).Select(_ => (Of(List), Of(List))).ToList();
                if (Sometimes(0.5)) pairs.AddRange(pairs.Select(p => (p.Item2, p.Item1)).ToList());
                Do("RebuildPairs", new { W, Pairs = pairs.Select(p => new[] { Index(p.Item1), Index(p.Item2) }).ToList() }, () => Gates(NavGates.RebuildPairs(_map, pairs, toMap)));
                break;
            }
            case 5: case 6: case 7:
            {
                var owner = Of(List);
                if (NavGates.Neighbours(_map, owner).Count == 0) owner = Of(List);
                var near = NavGates.Neighbours(_map, owner);
                var target = near.Count > 0 && Sometimes(0.95) ? Of(near) : Of(List);
                if (ReferenceEquals(owner, target) && Environment.GetEnvironmentVariable("SELF") == null) { Stats["AddGate self"] = Stats.GetValueOrDefault("AddGate self") + 1; break; }
                Vector3? at = Sometimes(0.7) ? Point() : null;
                if (at == null) { bool none = true; try { none = NavGates.Sites(_map, owner, target, toMap).Count == 0; } catch (Exception) { none = false; } if (none) break; }
                Do("AddGate", new { W, Owner = Index(owner), Target = Index(target), Near = at == null ? null : Raw(at.Value) }, () => Gates(NavGates.Add(_map, owner, target, at, toMap)));
                break;
            }
            case 8 when withGates.Count > 0:
            {
                var owner = Of(withGates); int gate = _r.Next(owner.GateNodes.Count + 1);
                Do("RemoveGate", new { Owner = Index(owner), Gate = gate }, () => Gates(NavGates.Remove(_map, owner, gate)));
                break;
            }
            case 9 when withGates.Count > 0: case 10 when withGates.Count > 0:
            {
                var owner = Of(withGates); int gate = _r.Next(owner.GateNodes.Count); var to = Point();
                var args = new { W, Owner = Index(owner), Gate = gate, To = Raw(to) };
                if (kind == 9) Do("MoveGate", args, () => Gates(NavGates.Move(_map, owner, gate, to, toMap)));
                else Do("DragGate", args, () => NavGates.DragTo(_map, owner, gate, to, toMap) is { } p ? Bits(p) : null);
                break;
            }
            case 11 when withGates.Count > 0:
            {
                var owner = Of(withGates); int n = owner.GateNodes.Count;
                int a = _r.Next(n + 1), b = _r.Next(n + 1), cost = _r.Next(-1, 9000);
                Do("SetCost", new { Owner = Index(owner), A = a, B = b, Cost = cost }, () => { NavGates.SetCost(owner, a, b, (short)cost, _game); return null; });
                break;
            }
            case 12: case 13:
            {
                var owner = withGates.Count > 0 ? Of(withGates) : Of(List);
                Do("RecomputeCosts", new { W, Owner = Index(owner) }, () => { NavGates.RecomputeCosts(_map, owner, toMap); return null; });
                break;
            }
            case 14:
            {
                int from = Of([-5, 0, 1000, 2000, 443600, int.MaxValue - 1]);
                Do("Models", new { From = from }, () => new
                {
                    All = _map.Models.Select(m => new { Id = m.ModelID, N = Index(m.NEntry), O = Index(m.OEntry), Quarters = m.Quarters.Select(q => Index(q.Entry)).ToList(), m.IsPlaceholder }).ToList(),
                    Removable = NavModelEdit.Removable(_map).Select(m => Index(m.NEntry)).ToList(), Free = NavModelEdit.FreeSlots(_map).Select(m => Index(m.NEntry)).ToList(),
                    CanAdd = NavModelEdit.CanAdd(_map), NextId = NavModelEdit.NextFreeModelId(_map, from),
                });
                break;
            }
            case 15 when _map.Models.Count > 0: case 16 when _map.Models.Count > 0:
            {
                var removable = NavModelEdit.Removable(_map).ToList();
                var model = removable.Count > 0 && Sometimes(0.7) ? Of(removable) : Of(_map.Models);
                NavModelEditResult r = null;
                Do("RemoveModel", new { Model = Index(model.NEntry) }, () => { r = NavModelEdit.Remove(_map, model); var x = Model(r); Apply(r.Files); return x; });
                break;
            }
            case 17 when _map.Models.Count > 0: case 18 when _map.Models.Count > 0:
            {
                var free = NavModelEdit.FreeSlots(_map).ToList();
                var source = Of(_map.Models); var slot = free.Count > 0 && Sometimes(0.9) ? Of(free) : Of(_map.Models);
                var offset = Sometimes(0.2) ? new Vector3(0, -0f, 0) : Point();
                Do("Duplicate", new { Source = Index(source.NEntry), Slot = Index(slot.NEntry), Offset = Raw(offset) }, () => { var r = NavModelEdit.Duplicate(_map, source, slot, offset); var x = Model(r); Apply(r.Files); return x; });
                break;
            }
            case 19 when _map.Models.Count > 0:
            {
                var free = NavModelEdit.FreeSlots(_map).Concat(NavModelEdit.Removable(_map)).ToList();
                var target = free.Count > 0 && Sometimes(0.9) ? Of(free) : Of(_map.Models);
                var (n, o) = (Of(files), Sometimes(0.9) ? Of(files) : null);
                int? id = Sometimes(0.5) ? Of([target.ModelID, Of(List).ModelID, 555_000 + _r.Next(100), -7]) : null;
                Do("Generate", new { Target = Index(target.NEntry), N = n.Name, O = o?.Name, ModelId = id }, () => { var r = NavModelEdit.Generate(_map, target, n.Document, o?.Document, id); var x = Model(r); Apply(r.Files); return x; });
                break;
            }
            case 20: case 21:
            {
                var (n, o) = (Of(files), Sometimes(0.9) ? Of(files) : null);
                var placedAs = Sometimes(0.5) ? Of(List) : null;
                int id = Sometimes(0.7) ? NavModelEdit.NextFreeModelId(_map, _r.Next(5000)) : Of([-1, 0, 999_999, 1_000_000, 2000]);
                Do("AddModel", new { ModelId = id, N = n.Name, O = o?.Name, PlacedAs = placedAs == null ? (int?)null : Index(placedAs) }, () => { var r = NavModelEdit.Add(_map, id, n.Document, o?.Document, placedAs); var x = Model(r); Apply(r.Files); return x; });
                break;
            }
            case 22:
            {
                var file = Of(files); if (file.Mesh == null) break;
                var (from, to) = (Point(), Point()); int face = _r.Next(file.FaceCount + 1); bool both = Sometimes(0.5);
                Do("AddSetup", new { File = file.Name, Face = face, From = Raw(from), To = Raw(to), BothWays = both }, () =>
                {
                    var s = NavSetups.Make(file.Mesh, face, from, to, both, _game);
                    var r = NavSetups.Add(file, s);
                    var x = new { r.Error, Files = Changes(r.File == null ? [] : [r.File]), Made = s == null ? null : MatrixB(s.TransformA), MadeB = s == null ? null : MatrixB(s.TransformB) };
                    if (r.File != null) Apply([r.File]);
                    return x;
                });
                break;
            }
            case 23:
            {
                var file = files.Where(f => NavSetups.Of(f.Document) != null).OrderBy(_ => _r.Next()).FirstOrDefault() ?? Of(files);
                int at = _r.Next(3);
                Do("RemoveSetup", new { File = file.Name, Index = at }, () =>
                {
                    var r = NavSetups.Remove(file, at);
                    var x = new { r.Error, Files = Changes(r.File == null ? [] : [r.File]) };
                    if (r.File != null) Apply([r.File]);
                    return x;
                });
                break;
            }
            case 24:
            {
                var entry = Of(List); int mode = _r.Next(4), p = _r.Next(1, 40), q = _r.Next(1, 40);
                int Map(int i, int k) => mode switch { 0 => i == k ? -1 : i > k ? i - 1 : i, 1 => i % 3 == 0 ? -1 : i, 2 => i ^ k, _ => i };
                Do("Remap", new { Entry = Index(entry), Mode = mode, P = p, Q = q }, () =>
                {
                    var r = NavigationRemap.RemapNavmesh(_map, entry.NameID, f => Map(f, p), e => Map(e, q));
                    return new { r.Changed, r.Dropped, r.NvaChanged, Nvcs = r.NvcsChanged.Select(n => _map.Nvcs.ToList().IndexOf(n)).Order().ToList() };
                });
                break;
            }
            case 25: case 26:
            {
                var layers = Enum.GetValues<NavOverlayLayer>().Where(_ => Sometimes(0.8)).ToHashSet();
                int? only = Sometimes(0.2) ? _r.Next(List.Count) : null;
                Do("Overlay", new { W, World = Matrix(world), Set = set, Layers = layers.Select(l => (int)l).Order(), Only = only }, () => Overlay(NavigationOverlayBuilder.Build(_map, set, toMap, world, layers, only is int i ? e => Index(e) == i : null)));
                break;
            }
            case 27: case 28:
            {
                // At a face, mostly
                var e = Of(List); var mesh = _map.FileOf(e)?.Mesh;
                var target = Point();
                if (mesh != null && mesh.m_faces.Count > 0 && Sometimes(0.85)) { try { target = Vector3.Transform(NavigationOverlayBuilder.FaceCentre(mesh, _r.Next(mesh.m_faces.Count)), toMap(e)); } catch (Exception) { } }
                else if (withGates.Count > 0) target = Vector3.Transform(Of(Of(withGates).GateNodes).Position, world) + new Vector3(Between(-0.5f, 0.5f), 0, Between(-0.5f, 0.5f));
                var from = target + new Vector3(Between(-9, 9), Between(2, 30), Between(-9, 9));
                var direction = (target - from) * (Sometimes(0.3) ? 1 : Between(0.01f, 5));
                if (Sometimes(0.1)) { from = target + new Vector3(0, 20, 0); direction = -Vector3.UnitY; }
                Do("Pick", new { W, World = Matrix(world), Set = set, From = Raw(from), Direction = Raw(direction) }, () =>
                {
                    var hit = NavigationOverlayBuilder.Pick(_map, set, from, direction, toMap);
                    var gate = NavigationOverlayBuilder.PickGate(_map, set, from, direction, world);
                    if (hit != null) Stats["Pick hit"] = Stats.GetValueOrDefault("Pick hit") + 1;
                    if (gate != null) Stats["Pick gate"] = Stats.GetValueOrDefault("Pick gate") + 1;
                    return new
                    {
                        Hit = hit == null ? null : new { Entry = Index(hit.Entry), hit.Face, Distance = B(hit.Distance), Point = Bits(hit.Point) },
                        Gate = gate is { } g ? new[] { Index(g.Entry), g.Gate } : null,
                        Highlight = hit == null ? null : Overlay(NavigationOverlayBuilder.Highlight(_map, set, hit, toMap(hit.Entry))),
                    };
                });
                break;
            }
            case 29 when withGates.Count > 0:
            {
                var owner = Of(withGates); int gate = _r.Next(-1, owner.GateNodes.Count + 1); bool costs = Sometimes(0.8);
                Do("HighlightGates", new { World = Matrix(world), Owner = Index(owner), Gate = gate, Costs = costs }, () => Overlay(NavigationOverlayBuilder.GateHighlight(_map, owner, gate, world, costs)));
                break;
            }
        }
    }

    #endregion
}
