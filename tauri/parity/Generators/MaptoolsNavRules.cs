using System.Numerics;
using System.Text;
using System.Text.Json;
using Andre.IO.VFS;
using Havok;
using Havok.Files;
using Havok.Shared;
using Smithbox.Parity.Nav;
using SoulsFormats;
using StudioCore.Editors.MapEditor;

namespace Smithbox.Parity.Generators;

/// <summary>
/// What the Navigation tool's checks, user edges, cost graphs, clearances, vertex edits and stitching make of the maps
/// of <see cref="NavWorld"/>. Each line of a script is a step with a hash of the state after it.
/// </summary>
public sealed class MaptoolsNavRules : IFixtureGenerator
{
    public string Crate => "sb-navmesh";

    public void Generate(Fixtures fixtures)
    {
        fixtures.Bytes("nav_rules/shapes.json", JsonSerializer.SerializeToUtf8Bytes(new Shapes().Run(), Script.Options));
        foreach (var kind in NavWorld.Kinds)
        {
            var fs = new RealVirtualFileSystem(NavWorld.Write(fixtures, kind), true);
            NavigationMap Read() => NavigationReader.Read(fs, kind.MapId, kind.Profile, kind.Neighbours);
            fixtures.Bytes($"nav_rules/{kind.Name}.issues.jsonl", new Checks(Read, kind).Run());
            fixtures.Bytes($"nav_stitch/{kind.Name}.jsonl", new Stitching(Read, kind).Run());

            var file = Cached(Read(), kind);
            fixtures.Bytes($"nav_rules/{kind.Name}.hkx", file);
            fixtures.Bytes($"nav_rules/{kind.Name}.meshes.jsonl", new Meshes(file, Read, kind).Run());
        }
    }

    /// <summary>The smallest navmesh of a map, with clearance caches as the game's have, which the made maps lack.</summary>
    private static byte[] Cached(NavigationMap map, NavWorldKind kind)
    {
        var document = map.Files.Values.Where(f => f.FaceCount > 0).MinBy(f => f.FaceCount).Document;
        var mesh = document.ObjectsOf<IHavokNavMeshEdit>().Single();
        if (kind.Profile.Sdk != HavokSdk.Hk2014)
        {
            var set = HavokFile.ClassSetFor(kind.Profile);
            dynamic New(string name) => set.Instantiate(set.Registry.GetType(name)).Object;
            dynamic seeding = New("hkaiNavMeshClearanceCacheSeeding::CacheDataSet");
            ((dynamic)mesh).m_clearanceCacheSeedingDataSet = seeding;
            foreach (float ceiling in new[] { 1.5f, 3 })
            {
                dynamic cache = New("hkaiNavMeshClearanceCache");
                (cache.m_clearanceCeiling, cache.m_clearanceIntToRealMultiplier, cache.m_clearanceRealToIntMultiplier) = (ceiling, ceiling / 254, 254 / ceiling);
                for (int f = 0; f < mesh.m_faces.Count; f++)
                {
                    int linked = NavUserEdges.LinkedEdges(mesh, f).Count;
                    cache.m_faceOffsets.Add((uint)cache.m_edgePairClearances.Count);
                    for (int i = linked * (linked - 1) / 2; i > 0; i--)
                        cache.m_edgePairClearances.Add((byte)0);
                    cache.m_edgePairClearances.Add((byte)0xFF);
                }
                for (int i = 0; i < mesh.m_edges.Count; i++)
                    cache.m_mcpData.Add((dynamic)Activator.CreateInstance(cache.m_mcpData.GetType().GetGenericArguments()[0]));
                for (int i = 0; i < mesh.m_vertices.Count; i++)
                    cache.m_vertexClearances.Add((byte)0);
                // As in the games' files, where all faces are worked out
                if (ceiling > 2)
                    cache.m_uncalculatedFacesLowerBound = mesh.m_faces.Count;
                dynamic data = Activator.CreateInstance(seeding.m_cacheDatas.GetType().GetGenericArguments()[0]);
                data.m_initialCache = cache;
                seeding.m_cacheDatas.Add(data);
            }
            NavClearance.Recalculate(mesh, Positions(mesh), Enumerable.Range(0, mesh.m_vertices.Count).ToHashSet());
        }
        return HavokFile.Write(document);
    }

    private static List<Vector3> Positions(IHavokNavMeshEdit mesh) => mesh.m_vertices.Select(v => new Vector3(v.X, v.Y, v.Z)).ToList();

    private sealed record Change(string What, int I, int J, int K, int Value, string Name = null);

    /// <summary>Makes a map wrong in one place.</summary>
    private static NavigationMap Spoil(NavigationMap map, Change change)
    {
        var (what, i, j, k, value, name) = change;
        var entries = map.Nva.Navmeshes;
        var files = map.Files;
        var nvcs = map.Nvcs;
        switch (what)
        {
            case "ModelId": entries[i].ModelID = value; break;
            case "NameId": entries[i].NameID = value; break;
            case "FaceCount": entries[i].FaceCount = value; break;
            case "FaceDataIndex": entries[i].FaceDataIndex = value; break;
            case "Unk4C": entries[i].Unk4C = (short)value; break;
            case "Unk50": entries[i].Unk50 = (short)value; break;
            case "Move": entries[i].Position += new Vector3(j / 16f, k / 16f, value / 16f); break;
            case "Version": map.Nva.Navmeshes.Version = value; break;
            case "Uid": map.Nva.Entries11?.Clear(); break;
            case "GateTarget": entries[i].GateNodes[j].ConnectedNavmeshIndex = (short)value; break;
            case "GateSub": entries[i].GateNodes[j].NodeSubID = (short)value; break;
            case "GateCost": entries[i].GateNodes[j].NeighbourGateNodeCosts[k] = (short)value; break;
            case "GateCosts": entries[i].GateNodes[j].NeighbourGateNodeCosts.RemoveAt(0); break;
            case "CopyGate":
                var gate = entries[i].GateNodes[0];
                for (int n = 1; n <= value; n++)
                {
                    var copy = new NVA.GateNode { ConnectedNavmeshIndex = gate.ConnectedNavmeshIndex, NodeSubID = gate.NodeSubID, Position = gate.Position + new Vector3(n, 0, n), Unk14 = gate.Unk14, Unk18 = gate.Unk18 };
                    copy.NeighbourGateNodeCosts.Clear();
                    copy.NeighbourGateNodeCosts.AddRange(gate.NeighbourGateNodeCosts);
                    entries[i].GateNodes.Add(copy);
                }
                break;
            case "BankFace": map.Nva.NodeBanks[i].Faces[j].FaceIndex = value; break;
            case "BankName": map.Nva.NodeBanks[i].Faces[j].CollisionID = value; break;
            case "Main": map.Nva.Connectors[i].MainNameID = value; break;
            case "Target": map.Nva.Connectors[i].TargetNameID = value; break;
            case "NvcMain": nvcs[i].Nvc.Connectors[j].MainNameID = value; break;
            case "NvcTarget": nvcs[i].Nvc.Connectors[j].TargetNameID = value; break;
            case "NvcUid": nvcs[i].Nvc.MapUID = (uint)value; break;
            case "NvcOtherUid": nvcs[i].Nvc.OppositeMapUID = (uint)value; break;
            case "Connection": Set(map.Nva.Connectors[i].NavMeshConnections[j]); break;
            case "NvcConnection": Set(nvcs[i].Nvc.Connectors[j].NavMeshConnections[0]); break;
            case "RemoveConnection": map.Nva.Connectors[i].NavMeshConnections.RemoveAt(j); break;
            case "NvcName":
                nvcs = nvcs.Select((n, at) => at == i ? new NvcFile { Name = name, Nvc = n.Nvc } : n).ToList();
                break;
            case "BinderId": files[name].BinderId = value; break;
            case "NoMediator":
                var file = files[name];
                files = files.ToDictionary(p => p.Key, p => p.Key != name ? p.Value : new NavmeshFile { Name = p.Value.Name, Mesh = p.Value.Mesh, Document = p.Value.Document, BinderId = p.Value.BinderId });
                break;
            case "NoFile":
                files = files.Where(p => p.Key != name).ToDictionary();
                break;
            case "Graph": SpoilGraph(NavCostGraph.Of(files[name].Document), i, j); break;
        }
        return new NavigationMap(map.MapId, map.Nva, files, nvcs, map.Profile);

        void Set(NVA.NavMeshConnection c)
        {
            switch (k)
            {
                case 0: c.FaceIndex = value; break;
                case 1: c.EdgeIndex = value; break;
                case 2: c.OppositeFaceIndex = value; break;
                default: c.OppositeEdgeIndex = value; break;
            }
        }
    }

    /// <summary>Changes the last edge of a graph, or takes nodes away.</summary>
    private static void SpoilGraph(IHavokDirectedGraphEdit graph, int what, int value)
    {
        dynamic raw = graph;
        switch (what)
        {
            case 0: raw.m_nodes.RemoveAt(raw.m_nodes.Count - 1); break;
            case 1: raw.m_positions.RemoveAt(raw.m_positions.Count - 1); break;
            case 2: raw.m_edges[raw.m_edges.Count - 1].m_target = (uint)value; break;
            case 3: raw.m_nodes[raw.m_nodes.Count - 1].m_startEdgeIndex = value; break;
            case 4: raw.m_edges[0].m_target = raw.m_edges[1].m_target; break;
        }
    }

    #region Checks

    private sealed class Checks(Func<NavigationMap> read, NavWorldKind kind) : Script(kind.Name)
    {
        public byte[] Run()
        {
            Validate(read(), [], false);
            for (int round = 0; round < 30;)
            {
                var map = read();
                var changes = new List<Change>();
                foreach (int _ in Enumerable.Range(0, Random.Next(1, 7)))
                {
                    var change = Make(map);
                    if (change != null && Try(() => map = Spoil(map, change)))
                        changes.Add(change);
                }
                if (changes.Count > 0 && Try(() => Validate(map, changes, Sometimes(0.5))))
                    round++;
            }
            return Lines;
        }

        private void Validate(NavigationMap map, List<Change> changes, bool hasNeighbours)
        {
            NavigationMap Neighbour(string id)
            {
                if (!hasNeighbours)
                    return null;
                var other = read();
                if (other.Nva.Entries11?.Count > 0)
                    other.Nva.Entries11[0].Unk00 += 7;
                return new NavigationMap(id, other.Nva, other.Files, [], other.Profile);
            }
            var issues = NavigationValidator.Validate(map, Neighbour);
            var texts = issues.Select(i => $"{i.Severity} {i.Code} {i.File} {string.Join(',', i.Args)} {i.MapId} {i.NameID} {i.Face} {i.Gate} {i.Room}").ToList();
            Line(new
            {
                Changes = changes, HasNeighbours = hasNeighbours,
                Codes = issues.GroupBy(i => i.Code).OrderBy(g => g.Key.ToString(), StringComparer.Ordinal).ToDictionary(g => g.Key.ToString(), g => g.Count()),
                Some = texts.TakeLast(3), Hash = Hash.Of(string.Join('\n', texts)),
            });
        }

        private Change Make(NavigationMap map)
        {
            var entries = map.Nva.Navmeshes;
            int entry = Random.Next(entries.Count);
            int gated = entries.FindIndex(entry, e => e.GateNodes.Count > 1);
            int gates = gated < 0 ? 0 : entries[gated].GateNodes.Count;
            var file = Of(map.Files.Values.ToList());
            var connectors = map.Nva.Connectors;
            int connector = Random.Next(connectors.Count);
            int nvc = map.Nvcs.Count == 0 ? -1 : Random.Next(map.Nvcs.Count);
            int any = Of([-1, 0, 1, 5, 40, 1_000_000]);
            switch (Random.Next(31))
            {
                case 0: return new("ModelId", entry, 0, 0, Of([-1, 1_000_000, Of(entries).ModelID]));
                case 1: return new("NameId", entry, 0, 0, Of([-1, 0, 5, Of(entries).NameID]));
                case 2: return new("FaceCount", entry, 0, 0, Of([0, 1, 700]));
                case 3: return new("FaceDataIndex", entry, 0, 0, any);
                case 4: return new("Unk4C", entry, 0, 0, Of([0, 1, 2, 3]));
                case 5: return new("Unk50", entry, 0, 0, Of([0, 1, 0x101, 0x201]));
                case 6: return new("Version", 0, 0, 0, Of([2, 3, 4]));
                case 7: return new("Uid", 0, 0, 0, 0);
                case 8 when gates > 0: return new("GateTarget", gated, Random.Next(gates), 0, Of([-1, 900, entry]));
                case 9 when gates > 0: return new("GateSub", gated, Random.Next(gates), 0, Of([-1, 0, 1, 40]));
                case 10 when gates > 0: return new("GateCost", gated, Random.Next(gates), Random.Next(gates), Of([0, 7, -1, -2]));
                case 11 when gates > 0: return new("GateCosts", gated, Random.Next(gates), 0, 0);
                case 12 when gates > 0: return new("CopyGate", gated, 0, 0, Of([1, 14, 15, 16, 40]));
                case 13: return new("BankFace", Random.Next(4), 0, 0, any);
                case 14: return new("BankName", Random.Next(4), 0, 0, Of([-1, 5, Of(entries).NameID]));
                case 15: return new("Main", connector, 0, 0, Of([5, Of(entries).NameID]));
                case 16: return new("Target", connector, 0, 0, Of([5, Of(entries).NameID]));
                case 17 or 18 or 19 when connectors[connector].NavMeshConnections.Count > 0:
                    return new("Connection", connector, Random.Next(connectors[connector].NavMeshConnections.Count), Random.Next(4), any);
                case 20 when nvc >= 0: return new("NvcMain", nvc, 0, 0, Of([5, Of(entries).NameID]));
                case 21 when nvc >= 0: return new("NvcTarget", nvc, 0, 0, Of([5, Of(entries).NameID]));
                case 22 when nvc >= 0: return new("NvcUid", nvc, 0, 0, any);
                case 23 when nvc >= 0: return new("NvcOtherUid", nvc, 0, 0, any);
                case 24 when nvc >= 0: return new("NvcConnection", nvc, 0, Random.Next(4), any);
                case 25 when nvc >= 0:
                    string[] names = [$"{kind.MapId}_m60_44_37_00", $"m60_44_35_00_{kind.MapId}", $"{kind.MapId}_m60_40_36_00", $"{kind.MapId}_m61_45_36_00", $"{kind.MapId}_m60_43_35_00", $"{kind.MapId}_m60_44_36_00", $"{kind.MapId}_m10_00_00_00"];
                    return new("NvcName", nvc, 0, 0, 0, Of(names));
                case 26: return new("BinderId", 0, 0, 0, Of([0, 10005, 20005, 41003, 43999, 44000]), file.Name);
                case 27: return new("NoMediator", 0, 0, 0, 0, file.Name);
                case 28: return new("NoFile", 0, 0, 0, 0, file.Name);
                case 29 or 30 when NavCostGraph.Of(file.Document) != null: return new("Graph", Random.Next(5), Of([-1, 0, 1, 2, 5000]), 0, 0, file.Name);
                default: return null;
            }
        }
    }

    #endregion

    #region One mesh

    private sealed class Meshes(byte[] data, Func<NavigationMap> read, NavWorldKind kind) : Script(kind.Name)
    {
        private HavokDocument _document;
        private IHavokNavMeshEdit Mesh => _document.ObjectsOf<IHavokNavMeshEdit>().Single();
        private List<IHavokNavClearanceCache> Caches => NavUserEdges.CachesOf(Mesh);

        private void Reset() => _document = HavokFile.Read(data, kind.Profile);

        private string State() => new Hash().Add(HavokFile.Write(_document)).ToString();

        private void Done(string op, object args, object result, string error = null) => Line(new { Op = op, Args = args, Result = result, Error = error, State = State() });

        private static string Map(Func<int, int> map, int count)
        {
            var hash = new Hash();
            for (int e = 0; e < count; e++)
                hash.Add(map(e));
            return hash.ToString();
        }

        public byte[] Run()
        {
            for (int session = 0; session < 5; session++)
            {
                Reset();
                Done("Reset", null, null);
                if (session == 4)
                    Again(() => SpoilCache());
                for (int i = 0; i < 12; i++)
                    Again(Random.Next(3) == 0 ? Remove : Add);
            }
            Strip();
            for (int i = 0; i < 6; i++)
                Again(Build);
            if (NavCostGraph.Of(HavokFile.Read(data, kind.Profile)) != null)
                Graph();
            Vertices();
            Clearances();
            Faces();
            return Lines;
        }

        /// <summary>A step that throws is taken back, with the file it left.</summary>
        private void Again(Action step)
        {
            byte[] before = HavokFile.Write(_document);
            if (!Try(step))
                _document = HavokFile.Read(before, kind.Profile);
        }

        private void SpoilCache()
        {
            var caches = Caches;
            if (caches.Count == 0)
                return;
            int what = Random.Next(6), cache = Random.Next(2), face = Random.Next(Mesh.m_faces.Count);
            Spoil(caches[cache], what, face);
            Done("SpoilCache", new { What = what, Cache = cache, Face = face }, null);
        }

        private static void Spoil(IHavokNavClearanceCache cache, int what, int face)
        {
            switch (what)
            {
                case 0: cache.m_mcpData.RemoveAt(cache.m_mcpData.Count - 1); break;
                case 1: cache.m_vertexClearances.RemoveAt(cache.m_vertexClearances.Count - 1); break;
                case 2: cache.m_faceOffsets[face] = uint.MaxValue; break;
                case 3: cache.m_clearanceCeiling = 0; break;
                case 4: for (int v = 0; v < cache.m_vertexClearances.Count; v += 2) cache.m_vertexClearances[v] = 0xFF; break;
                default: cache.m_edgePairClearances.AddRange([3, 4]); break;
            }
        }

        private (object Args, NavUserEdgeLink Link) Link()
        {
            var mesh = Mesh;
            int count = mesh.m_faces.Count;
            int from = Random.Next(count), to = Sometimes(0.05) ? count + 3 : Random.Next(count);
            Vector3 Near(int face) => face >= count ? Vector3.One : NavigationOverlayBuilder.FaceCentre(mesh, face) + (Sometimes(0.5) ? Between3(0.5f) : Vector3.Zero);
            Vector3 a = Near(from), b = Sometimes(0.1) ? a + new Vector3(0, 1, 0) : Near(to);
            var link = new NavUserEdgeLink(from, a, to, b, Sometimes(0.5), Of([2, 0, 77]), Of<byte>([0xFE, 0, 90]));
            return (new { From = from, A = Floats(a), To = to, B = Floats(b), Both = link.Bidirectional, Data = link.EdgeData, link.Clearance }, link);
        }

        private void Add()
        {
            var (args, link) = Link();
            int count = Mesh.m_edges.Count;
            var result = NavUserEdges.Add(Mesh, Caches, link);
            Done("Add", args, result.Ok ? new { result.Edges, Map = Map(result.EdgeMap, count) } : null, result.Error);
        }

        private void Remove()
        {
            var mesh = Mesh;
            int count = mesh.m_edges.Count;
            int original = NavUserEdges.OriginalEdgeCount(mesh);
            int edge = original < count && Sometimes(0.9) ? Random.Next(original, count) : Random.Next(-1, count + 1);
            int owner = NavUserEdges.OwnerOfUserEdge(mesh, edge);
            var result = NavUserEdges.Remove(mesh, Caches, edge);
            Done("Remove", new { Edge = edge }, result.Ok ? new { Owner = owner, Map = Map(result.EdgeMap, count) } : null, result.Error);
        }

        /// <summary>Takes all links and caches away.</summary>
        private void Strip()
        {
            Reset();
            var mesh = Mesh;
            while (mesh.m_edges.Count > NavUserEdges.OriginalEdgeCount(mesh))
                if (!NavUserEdges.Remove(mesh, Caches, mesh.m_edges.Count - 1).Ok)
                    break;
            mesh.DropClearanceSeeding();
            _document = HavokFile.Read(HavokFile.Write(_document), kind.Profile);
            Done("Strip", null, null);
        }

        private void Build()
        {
            byte[] stripped = HavokFile.Write(_document);
            var links = Enumerable.Range(0, Random.Next(0, 9)).Select(_ => Link()).ToList();
            var result = NavUserEdges.AddAll(Mesh, links.Select(l => l.Link).ToList());
            Done("AddAll", new { Links = links.Select(l => l.Args) }, result.Ok ? new { result.Edges } : null, result.Error);
            // Now and then on one that has links already
            if (Sometimes(0.8))
            {
                _document = HavokFile.Read(stripped, kind.Profile);
                Done("Unlink", null, null);
            }
        }

        private void Graph()
        {
            Reset();
            Done("Reset", null, null);
            foreach (int size in new[] { 16, 5, 1, 1000 })
            {
                NavCostGraph.Rebuild(NavCostGraph.Of(_document), Mesh, size);
                Done("Rebuild", new { Size = size }, GraphOf());
                for (int i = 0; i < 2; i++)
                {
                    var before = Positions(Mesh);
                    var moves = Moves(Mesh.m_vertices.Count, 0.7f);
                    foreach (var (vertex, by) in moves)
                        Mesh.m_vertices[vertex] += new Vector4(by, 0);
                    NavCostGraph.FollowMovedVertices(NavCostGraph.Of(_document), Mesh, before);
                    Done("Follow", new { Moves = moves.Select(Move) }, GraphOf());
                }
            }
        }

        private object GraphOf() => new
        {
            Faces = NavCostGraph.NodeFaces(NavCostGraph.Of(_document), Mesh).Aggregate(new Hash(), (hash, f) => hash.Add(f)).ToString(),
            Problem = NavCostGraph.Check(NavCostGraph.Of(_document), Mesh),
        };

        private static object Move((int Vertex, Vector3 By) move) => new { move.Vertex, By = Floats(move.By) };

        private List<(int Vertex, Vector3 By)> Moves(int count, float size) =>
            Enumerable.Range(0, Random.Next(1, 6)).Select(_ => Random.Next(count)).Distinct().Select(v => (v, Between3(size))).ToList();

        private void Vertices()
        {
            foreach (int turn in new[] { 0, 1, 2 })
            {
                Reset();
                Done("Reset", null, null);
                var map = read();
                var entry = map.Nva.Navmeshes.First(e => map.FileOf(e)?.FaceCount > 0);
                var world = turn == 0 ? NavigationMap.EntryToMap(entry) : Matrix4x4.CreateScale(turn == 2 ? new Vector3(1, 2, -1) : Vector3.One) * Matrix4x4.CreateFromYawPitchRoll(0.7f, 0.2f, 0) * Matrix4x4.CreateTranslation(3, 4, 5);
                var file = new NavVertexFile(entry, NavigationReader.FromDocument("n", _document), world);
                Done("Edit", new { World = Matrix(world) }, Edited(file));
                for (int i = 0; i < 12; i++)
                    Again(() => Step(file));
            }
        }

        private static object Edited(NavVertexFile file) => new
        {
            file.Revision, file.MovedCount, file.IsEdited,
            Hash = file.Vertices.Aggregate(new Hash(), (hash, v) => hash.Add(v)).Add(file.WorldBounds().Min).Add(file.WorldBounds().Max).ToString(),
        };

        private void Step(NavVertexFile file)
        {
            var (low, high) = file.WorldBounds();
            int face = Random.Next(file.Mesh.m_faces.Count);
            var corners = file.FaceCorners(face).ToList();
            var at = corners.Aggregate(Vector3.Zero, (sum, c) => sum + file.WorldVertex(c)) / corners.Count + (Sometimes(0.5) ? Between3(1) : Vector3.Zero);
            switch (Random.Next(7))
            {
                case 0:
                {
                    float inner = Of([0, 0.5f, -1, 2]), radius = Of([0, 1, 4, -1]);
                    var near = file.Falloff(at, inner, radius);
                    var by = Between3(1);
                    file.MoveWorld(near, by);
                    Done("MoveWorld", new { At = Floats(at), Inner = inner, Radius = radius, By = Floats(by) }, new
                    {
                        Near = near.Aggregate(new Hash().Add(near.Count), (hash, n) => hash.Add(n.Vertex).Add(n.Weight)).ToString(), File = Edited(file),
                    });
                    break;
                }
                case 1:
                {
                    var moves = Moves(file.Vertices.Length, 1);
                    file.OffsetWorld(moves);
                    Done("OffsetWorld", new { Moves = moves.Select(Move) }, Edited(file));
                    break;
                }
                case 2 or 3:
                {
                    var origin = Sometimes(0.7) ? at + new Vector3(Between(-3, 3), Of([9, -9]), Between(-3, 3)) : high + Between3(3);
                    var direction = Sometimes(0.8) ? Vector3.Normalize(at - origin) : Of([Vector3.UnitX, -Vector3.UnitY, Vector3.Zero]);
                    bool hit = file.RayCast(origin, direction, out int on, out float distance, out var point);
                    int nearest = hit ? file.NearestCorner(on, point) : -1;
                    Done("RayCast", new { Origin = Floats(origin), Direction = Floats(direction) }, hit ? new { Face = on, Corner = nearest, Hash = new Hash().Add(distance).Add(point).ToString() } : null);
                    break;
                }
                case 4 when Sometimes(0.3):
                    file.Reset();
                    Done("ResetVertices", null, Edited(file));
                    break;
                default:
                {
                    var built = NavVertexEdit.Build(_document, file.Vertices, out var changed);
                    Done("Build", null, new { changed.Caches, changed.Vertices, changed.Edges, changed.Pairs, changed.Skipped, File = new Hash().Add(HavokFile.Write(built)).ToString() });
                    break;
                }
            }
        }

        /// <summary>Adds and removes faces, with and without links and caches.</summary>
        private void Faces()
        {
            for (int session = 0; session < 5; session++)
            {
                if (session == 3)
                    Strip();
                else
                {
                    Reset();
                    Done("Reset", null, null);
                }
                if (session == 2)
                    Again(() => SpoilCache());
                // Until one is left, in the last
                int steps = session == 4 ? Mesh.m_faces.Count : 14;
                for (int i = 0; i < steps; i++)
                    Again(session == 4 ? () => RemoveFace(Random.Next(Mesh.m_faces.Count)) : Random.Next(5) switch { 0 => Add, 1 or 2 => () => RemoveFace(Random.Next(-1, Mesh.m_faces.Count + 1)), _ => AddFace });
            }
        }

        private void AddFace()
        {
            var mesh = Mesh;
            int original = NavUserEdges.OriginalEdgeCount(mesh);
            Vector3 At(int vertex) => new(mesh.m_vertices[vertex].X, mesh.m_vertices[vertex].Y, mesh.m_vertices[vertex].Z);
            var open = mesh.m_edges.Take(original).Where(e => e.m_oppositeFace == uint.MaxValue).ToList();
            var edge = open.Count > 0 && Sometimes(0.9) ? Of(open) : mesh.m_edges[Random.Next(mesh.m_edges.Count)];
            var next = open.Where(e => e.m_a == edge.m_b).ToList();
            var corners = new List<NavFaceCorner> { NavFaceCorner.Existing(edge.m_b, At(edge.m_b)), NavFaceCorner.Existing(edge.m_a, At(edge.m_a)) };
            if (next.Count > 0 && Sometimes(0.4))
                corners.Add(NavFaceCorner.Existing(next[0].m_b, At(next[0].m_b)));
            else if (Sometimes(0.15))
            {
                int any = Of([edge.m_a, Random.Next(mesh.m_vertices.Count), mesh.m_vertices.Count]);
                corners.Add(NavFaceCorner.Existing(any, Vector3.Zero));
            }
            else
                corners.Add(NavFaceCorner.New((At(edge.m_a) + At(edge.m_b)) / 2 + Between3(Of([0.001f, 1, 3, 20]))));
            if (Sometimes(0.1))
                corners[0] = NavFaceCorner.New(Sometimes(0.3) ? corners[2].Point : corners[0].Point + Between3(2));
            for (int turn = Random.Next(3); turn > 0; turn--)
                corners = [corners[2], corners[0], corners[1]];
            if (Sometimes(0.5))
                corners.Reverse();
            int connected = Sometimes(0.1) ? mesh.m_edges.IndexOf(edge) : -1;
            int count = mesh.m_edges.Count;
            var args = new { Corners = corners.Select(c => c.IsNew ? new { V = -1, P = Floats(c.Point) } : new { V = c.Vertex, P = (float[])null }), Connected = connected };
            var r = NavFaceAdd.Build(_document, corners, e => e == connected);
            _document = r.Document ?? _document;
            Done("AddFace", args, r.Ok ? new { r.Face, r.Joined, r.NewVertices, r.DataFrom, r.GraphRebuilt, r.FirstEdge, Map = Map(r.EdgeMap, count), Clearance = Changed(r.Clearance) } : null, r.Error);
        }

        private void RemoveFace(int face)
        {
            int count = Mesh.m_edges.Count, faces = Mesh.m_faces.Count;
            var r = NavFaceRemove.Build(_document, face);
            _document = r.Document ?? _document;
            Done("RemoveFace", new { Face = face }, r.Ok ? new { r.LinksRemoved, r.VerticesRemoved, r.Opened, r.GraphRebuilt, Map = Map(r.EdgeMap, count), Faces = Map(r.FaceMap, faces), Clearance = Changed(r.Clearance) } : null, r.Error);
        }

        private static object Changed(NavClearanceResult r) => new { r.Caches, r.Vertices, r.Edges, r.Pairs, r.Skipped };

        private void Clearances()
        {
            if (kind.Profile.Sdk == HavokSdk.Hk2014)
                return;
            for (int i = 0; i < 14; i++)
            {
                Reset();
                Done("Reset", null, null);
                if (i > 8)
                    SpoilCache();
                for (int k = 0; k < 2; k++)
                {
                    var before = Positions(Mesh);
                    var moves = Moves(Mesh.m_vertices.Count, Of([0.1f, 1, 5]));
                    foreach (var (vertex, by) in moves)
                        Mesh.m_vertices[vertex] += new Vector4(by, 0);
                    var r = NavClearance.Recalculate(Mesh, before, moves.Select(m => m.Vertex).ToHashSet());
                    Done("Recalculate", new { Moves = moves.Select(Move) }, Changed(r));
                }
            }
        }
    }

    #endregion

    #region Stitching

    private sealed class Stitching(Func<NavigationMap> read, NavWorldKind kind) : Script(kind.Name)
    {
        private NavigationMap _map;
        private readonly Dictionary<string, NavigationMap> _others = [];

        /// <summary>A copy of the map as one next to it, whose navmeshes begin where the map's end.</summary>
        private NavigationMap Other(string id)
        {
            if (_others.TryGetValue(id, out var known))
                return known;
            var other = read();
            var offset = NavStitchPlanner.TileOffset(kind.MapId, id) ?? Vector3.Zero;
            var side = offset.Z != 0 && offset.X == 0 ? new Vector3(0, 0, 24 * Math.Sign(offset.Z)) : new Vector3(offset.X < 0 ? -24 : 24, 0, 0);
            foreach (var entry in other.Nva.Navmeshes)
                entry.Position += side - offset;
            if (other.Nva.Entries11?.Count > 0)
                other.Nva.Entries11[0].Unk00 += 7;
            // The files carry the name of their map: n10_01_00_00_001000
            var files = other.Files.Values.ToDictionary(f => f.Name[0] + id[1..] + f.Name[12..]);
            return _others[id] = new NavigationMap(id, other.Nva, files, [], other.Profile);
        }

        private string State()
        {
            var hash = new Hash().Add(_map.Nva.Write(DCX.Type.None));
            foreach (var nvc in _map.Nvcs)
                hash.Add(Encoding.UTF8.GetBytes(nvc.Name)).Add(nvc.Nvc.Write(DCX.Type.None));
            return hash.ToString();
        }

        public byte[] Run()
        {
            string[] ids = ["m60_44_36_00", "m60_44_36_10", "m60_44_37_00", "m60_22_18_01", "m60_11_09_02", "m61_44_36_00", "m10_00_00_00", "m60_00_99_00"];
            Line(new
            {
                Ids = ids,
                Offsets = ids.SelectMany(a => ids.Select(b => NavStitchPlanner.TileOffset(a, b) is { } o ? Floats(o) : [])),
                Neighbours = ids.Select(id => NavStitchPlanner.GridNeighbours(id)),
                Names = ids.SelectMany(a => ids.Select(b => NavStitchPlanner.NvcName(a, b))),
            });
            for (int session = 0; session < 9; session++)
            {
                _map = read();
                Line(new { Op = "Reset", State = State() });
                for (int i = 0; i < 3; i++)
                    if (!Try(Step))
                        throw new InvalidOperationException("A step of the stitching failed");
            }
            return Lines;
        }

        private void Step()
        {
            var entries = _map.Nva.Navmeshes;
            var changes = new List<Change>();
            for (int i = Random.Next(5); i > 0; i--)
            {
                int connector = Random.Next(_map.Nva.Connectors.Count);
                int count = _map.Nva.Connectors[connector].NavMeshConnections.Count;
                Change change = Random.Next(5) switch
                {
                    0 or 1 => new("Move", Random.Next(entries.Count), Random.Next(-9, 10), Random.Next(-90, 91), Random.Next(-9, 10)),
                    2 when count > 0 => new("RemoveConnection", connector, Random.Next(count), 0, 0),
                    3 when count > 0 => new("Connection", connector, Random.Next(count), Random.Next(4), Of([-1, 0, 5, 1_000_000])),
                    _ => new("Unk4C", Random.Next(entries.Count), 0, 0, Of([0, 1, 3])),
                };
                _map = Spoil(_map, change);
                changes.Add(change);
            }

            var parameters = new NavStitchParameters
            {
                MaxSeparation = Of([0.1f, 0.1f, 0, 1]), MaxStepHeight = Of([0.5f, 1, 20]), MinOverlap = Of([0.02f, 0.5f, 0]), MinAlignment = Of([0.98f, 0.5f, 1]),
            };
            // Loose enough to join the maps next to it, whose ground is at another height
            if (Sometimes(0.4))
                parameters = new() { MaxSeparation = 1.5f, MaxStepHeight = 20, MinAlignment = 0.9f };
            var set = Of(_map.Profile.Sets);
            int? only = Sometimes(0.3) ? Of(entries).NameID : null;
            bool open = Sometimes(0.7), creates = Sometimes(0.5), hasOthers = Sometimes(0.8);
            var known = NavStitchPlanner.GridNeighbours(kind.MapId).Concat(_map.Nvcs.Select(n => n.MapA == kind.MapId ? n.MapB : n.MapA)).Where(_ => hasOthers && Sometimes(0.7)).Distinct().ToList();
            var plan = NavStitchPlanner.Plan(_map, set, id => known.Contains(id) ? Other(id) : null, parameters, only, open, creates);

            var text = new StringBuilder();
            foreach (var b in plan.Broken)
                text.Append($"{(b.Nvc == null ? -1 : _map.Nvcs.ToList().IndexOf(b.Nvc))} {b.MapA} {b.MainNameID} {b.MapB} {b.TargetNameID} {b.Connection.FaceIndex} {b.Connection.EdgeIndex} {b.Connection.OppositeFaceIndex} {b.Connection.OppositeEdgeIndex} {BitConverter.SingleToInt32Bits(plan.BrokenGaps[b.Connection])}\n");
            var added = new StringBuilder();
            foreach (var p in plan.Added)
                added.Append($"{p.MapA} {p.NameA} {p.FaceA} {p.EdgeA} {p.MapB} {p.NameB} {p.FaceB} {p.EdgeB}\n");

            foreach (string name in plan.NewNvcs)
            {
                var other = Other(name.StartsWith(kind.MapId) ? name[(kind.MapId.Length + 1)..] : name[..^(kind.MapId.Length + 1)]);
                _map = new NavigationMap(_map.MapId, _map.Nva, _map.Files, [.. _map.Nvcs, NavStitchPlanner.NewNvc(name, _map, other, DCX.Type.None)], _map.Profile);
            }
            bool removes = Sometimes(0.8), adds = Sometimes(0.8);
            var result = NavStitchPlanner.Apply(_map, plan, removes, adds);
            Line(new
            {
                Op = "Stitch",
                Changes = changes,
                Set = set, parameters.MaxSeparation, parameters.MaxStepHeight, parameters.MinOverlap, parameters.MinAlignment,
                Only = only, Open = open, Creates = creates, Known = known, Removes = removes, Adds = adds,
                Plan = new
                {
                    plan.Checked, Broken = plan.Broken.Count, BrokenHash = Hash.Of(text.ToString()), Added = plan.Added.Count, AddedHash = Hash.Of(added.ToString()),
                    plan.AddedInMap, plan.AddedCrossMap, plan.MissingReverse, plan.Neighbours, plan.NewNvcs, plan.IsEmpty,
                },
                Result = new { result.Dropped, result.Changed, Nva = result.NvaChanged, Nvcs = result.NvcsChanged.Select(n => _map.Nvcs.ToList().IndexOf(n)).Order() },
                State = State(),
            });
        }
    }

    #endregion

    #region Shapes

    private sealed class Shapes() : Script("shapes")
    {
        public object Run()
        {
            return new
            {
                NavCostGraph.ClusterFaces,
                Blockers = Enumerable.Range(0, 60).Select(_ => Blocker()).ToList(),
                Volumes = Enumerable.Range(0, 24).Select(_ => Volume()).ToList(),
                Edges = Enumerable.Range(0, 300).Select(_ => Edges()).ToList(),
            };
        }

        private static string Hashed(IEnumerable<Vector3> points) => points.Aggregate(new Hash(), (hash, p) => hash.Add(p)).ToString();

        private object Blocker()
        {
            Vector3 origin = Between3(3), x = Between3(3), y = Sometimes(0.5) ? new Vector3(0, 2, 0) : Between3(3), z = Between3(3);
            if (Sometimes(0.1))
                z = Vector3.Zero;
            Vector3[] corners = [origin, origin + x, origin + y, origin + x + y, origin + z, origin + x + z, origin + y + z, origin + x + y + z];
            float margin = Of([0, 0.3f, -0.2f]), below = Of([0, 1.5f]);
            var polygon = Enumerable.Range(0, Random.Next(3, 7)).Select(i => origin + new Vector3(MathF.Round(MathF.Sin(i) * 3, 2), Between(-1, 1), MathF.Round(MathF.Cos(i) * 3, 2))).ToList();
            var box = NavBlocker.FromCorners(corners);
            var wide = box.Widened(margin, below);
            var outside = wide.Outside(polygon);
            return new
            {
                Corners = corners.Select(Floats), Margin = margin, Below = below, Polygon = polygon.Select(Floats),
                Triangles = Hashed(box.Triangles()), Wide = Hashed(wide.Corners()),
                Outside = outside.Select(p => p.Count), OutsideHash = Hashed(outside.SelectMany(p => p)),
            };
        }

        private object Volume()
        {
            var volume = new Havok.hk2019.hkaiNavVolume();
            int[] size = [Of([0, 1, 7, 40, 130, 300]), Random.Next(1, 9), Of([1, 7, 40, 130, 300])];
            for (int i = 0; i < 3; i++)
                volume.m_res[i] = size[i];
            volume.m_quantizationScale = new Vector4(Of([1, 0.5f]), Of([1, 0.25f]), 1, 0);
            volume.m_quantizationOffset = new Vector4(Between3(20), 0);
            // Boxes that don't overlap: each in its own column of a grid
            for (int x = 0; x < 4 && size[0] >= 4; x++)
            for (int z = 0; z < 4 && size[2] >= 4; z++)
            {
                if (Sometimes(0.25))
                    continue;
                int w = size[0] / 4, d = size[2] / 4, low = Random.Next(size[1]);
                var cell = new Havok.hk2019.hkaiNavVolume.Cell();
                int[] min = [x * w + Random.Next(0, w / 2 + 1), low, z * d + Random.Next(0, d / 2 + 1)];
                int[] max = [(x + 1) * w, Random.Next(low + 1, size[1] + 1), (z + 1) * d];
                for (int i = 0; i < 3; i++)
                    (cell.m_min[i], cell.m_max[i]) = ((ushort)min[i], (ushort)max[i]);
                volume.m_cells.Add(cell);
            }
            int tiles = Of([NavVolumeEnvelope.MaxTiles, 10, 1]);
            var lines = NavVolumeEnvelope.Build(volume, tiles);
            return new
            {
                Size = size, Scale = Floats(new(volume.m_quantizationScale.X, volume.m_quantizationScale.Y, volume.m_quantizationScale.Z)),
                Offset = Floats(new(volume.m_quantizationOffset.X, volume.m_quantizationOffset.Y, volume.m_quantizationOffset.Z)),
                Cells = volume.m_cells.Select(c => new { Min = c.m_min.Select(v => (int)v), Max = c.m_max.Select(v => (int)v) }),
                Tiles = tiles, Lines = lines.Count, Hash = Hashed(lines.SelectMany(l => new[] { l.A, l.B })),
            };
        }

        private object Edges()
        {
            Vector3 a0 = Between3(3), a1 = Sometimes(0.05) ? a0 : a0 + Between3(3);
            Vector3 b0 = Sometimes(0.7) ? a1 + Between3(0.2f) : Between3(3), b1 = Sometimes(0.05) ? b0 : Sometimes(0.7) ? a0 + Between3(0.2f) : Between3(3);
            var fit = NavigationStitch.Fit(a0, a1, b0, b1);
            return new
            {
                Points = new[] { a0, a1, b0, b1 }.Select(Floats),
                Hash = new Hash().Add(fit.Alignment).Add(fit.Separation).Add(fit.Overlap).Add(fit.Step).Add(NavigationStitch.SegmentDistance(a0, a1, b0, b1)).ToString(),
            };
        }
    }

    #endregion
}
