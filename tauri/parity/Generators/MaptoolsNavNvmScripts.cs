using System.Numerics;
using System.Text.Json;
using Smithbox.Parity.Nav;
using Smithbox.Parity.Nav.Scripts;
using SoulsFormats;
using StudioCore.Editors.MapEditor;

namespace Smithbox.Parity.Generators;

/// <summary>
/// What the Navigation tool makes of the NVM, MCP and MCG files of three made maps, one for each game. Each line of a
/// script is a step with a hash of the files after it.
/// </summary>
public sealed class MaptoolsNavNvmScripts : IFixtureGenerator
{
    public string Crate => "sb-navmesh";

    private sealed record World(string Name, string MapId, NvmGameProfile Profile);

    public void Generate(Fixtures fixtures)
    {
        World[] worlds = [new("des", "m02_00_00_00", NvmGameProfile.DES), new("ds1", "m10_01_00_00", NvmGameProfile.DS1), new("ds1r", "m18_00_00_00", NvmGameProfile.DS1R)];
        foreach (var world in worlds)
        {
            var maker = new Maker(world);
            fixtures.Bytes($"nav_nvm/{world.Name}.jsonl", maker.Run());
            fixtures.Bytes($"nav_nvm/{world.Name}.nvmbnd", maker.Binder);
            fixtures.Bytes($"nav_nvm/{world.Name}.mcp", maker.Mcp);
            fixtures.Bytes($"nav_nvm/{world.Name}.mcg", maker.Mcg);
        }
    }

    private sealed class Maker(World world) : Script(world.Name)
    {
        public byte[] Binder, Mcp, Mcg;
        private List<NvmReader.PartInfo> _parts;
        private NvmMap _map;

        private void Done(string op, object args = null, object result = null, string error = null) =>
            Line(new { Op = op, Args = args, Result = result, Error = error, State = State() });

        private string State()
        {
            var hash = new Hash();
            foreach (var (name, nvm) in _map.Files)
                hash.Add(System.Text.Encoding.UTF8.GetBytes(name)).Add(nvm.Write());
            if (_map.Mcp != null)
                hash.Add(_map.Mcp.Write());
            if (_map.Mcg != null)
                hash.Add(_map.Mcg.Write());
            return hash.ToString();
        }

        private static string Of(IEnumerable<Vector3> points) => points.Aggregate(new Hash(), (hash, p) => hash.Add(p)).ToString();

        private NvmMap Build(IEnumerable<(string Name, NVM Nvm)> files, MCP mcp, MCG mcg) =>
            NvmReader.Build(world.MapId, world.Profile, files.ToList(), _parts.Select(p => (p, NvmPlacement.PartWorld(p.Position, p.Rotation, p.Scale))).ToList(), mcp, mcg);

        /// <summary>The map with other files: null keeps those of a kind.</summary>
        private void Set(IReadOnlyDictionary<string, NVM> files = null, MCP mcp = null, MCG mcg = null) =>
            _map = Build(_map.Files.Select(f => (f.Key, files != null && files.TryGetValue(f.Key, out var nvm) ? nvm : f.Value)), mcp ?? _map.Mcp, mcg ?? _map.Mcg);

        private void SetFile(NvmRoom room, NVM nvm, MCG mcg = null) => Set(new Dictionary<string, NVM> { [room.FileName] = nvm }, null, mcg);

        private void Read()
        {
            _map = Build(NvmReader.ReadBinder(Binder), MCP.Read(Mcp), MCG.Read(Mcg));
        }

        #region The map

        /// <summary>A square of ground with a hole, whose borders are flat so that others fit beside it.</summary>
        private List<List<Vector3>> Ground(int size, float cell)
        {
            var heights = new Dictionary<(int, int), float>();
            Vector3 At(int x, int z)
            {
                if (!heights.TryGetValue((x, z), out float y))
                    heights[(x, z)] = y = x == 0 || z == 0 || x == size || z == size ? 0 : Between(-1, 1);
                return new Vector3(x * cell, y, z * cell);
            }
            var polygons = new List<List<Vector3>>();
            for (int x = 0; x < size; x++)
                for (int z = 0; z < size; z++)
                {
                    if (Sometimes(0.1))
                        continue;
                    List<Vector3> polygon = [At(x, z), At(x, z + 1), At(x + 1, z + 1), At(x + 1, z)];
                    if (Sometimes(0.3))
                        polygon.Reverse();
                    if (Sometimes(0.1))
                        polygon.Insert(1, polygon[0]);
                    polygons.Add(polygon);
                }
            polygons.Add([Vector3.Zero, Vector3.One]);
            polygons.Add([new(-0f, 0, 0), new(cell, -0f, 0), new(2 * cell, 0, 0)]);
            return polygons;
        }

        private NVM Make(int size, float cell)
        {
            var polygons = Ground(size, cell);
            float padding = Of([0.5f, 0]);
            var nvm = NvmModelEdit.FromPolygons(polygons, world.Profile.BigEndian, padding);
            Line(new { Op = "FromPolygons", Args = new { Polygons = polygons.Select(p => p.Select(Floats)), Padding = padding }, Result = new Hash().Add(nvm.Write()).ToString() });
            for (int e = 0; e < 3; e++)
                nvm.Entities.Add(new NVM.Entity { EntityID = 1000 + e, TriangleIndices = Enumerable.Range(0, nvm.Triangles.Count).Where(_ => Sometimes(0.2)).ToList() });
            foreach (var triangle in nvm.Triangles)
            {
                triangle.ObstacleCount = Of([0, 0, 3]);
                triangle.Flags = (NVM.TriangleFlags)Of([0, 0, 0, 0x20, 0x201]);
            }
            return nvm;
        }

        private void Create()
        {
            string suffix = world.Profile.BigEndian ? "" : "A" + world.MapId.Substring(1, 2);
            string folder = world.Profile.BinderFolder(world.MapId);
            var files = new List<(string, NVM)>();
            foreach (var (name, size, cell) in new[] { ("n0000B0", 4, 2f), ("n0001B0", 3, 2.5f), ("N0004b0", 2, 4f), ("n0002B0", 1, 3f) })
                files.Add((name + suffix, Make(size, cell)));
            // Not the file of n0009B0
            files.Add(("n0009B0X10", Make(1, 1)));
            _parts =
            [
                new("n0000B0_0000", "n0000B0", Vector3.Zero, Vector3.Zero, Vector3.One, null),
                new("n0001B0_0000", "n0001B0", new(8, 0, 0), Vector3.Zero, default, null),
                new("n0000B0_0001", "N0000B0", new(0, 0, 8), Vector3.Zero, Vector3.One, null),
                new("n0004B0_0000", "n0004B0", new(16, 0.01f, 8), new(0, -90, 0), Vector3.One, null),
                new("n0009B0_0000", "n0009B0", new(1, 2, 3), new(10, 20, 30), Vector3.One, null),
                new("n0001B0_0001", "n0001B0", new(30, 5, 3), new(10, 20, 30), new(1, 2, 1.5f), null),
            ];
            var mcp = new MCP { BigEndian = world.Profile.BigEndian, Rooms = [] };
            _map = Build(files, mcp, null);
            // Another map's rooms are after this one's
            foreach (var room in _map.Rooms)
            {
                var (min, max) = room.Nvm == null ? (Vector3.Zero, Vector3.One) : NvmGeometry.RoomBox(room.Nvm, room.World, room.Index == 1 ? 1.5f : 1);
                mcp.Rooms.Add(new MCP.Room { MapID = _map.MapUid, LocalIndex = room.Index, BoundingBoxMin = min, BoundingBoxMax = max, ConnectedRoomIndices = [] });
            }
            for (int i = 0; i < 2; i++)
                mcp.Rooms.Add(new MCP.Room { MapID = _map.MapUid + 1, LocalIndex = i, BoundingBoxMin = new(i), BoundingBoxMax = new(i + 5), ConnectedRoomIndices = [7 - i] });
            var mcg = new MCG { BigEndian = world.Profile.BigEndian, Nodes = [], Edges = [] };
            Set(null, mcp, mcg);
            foreach (int room in new[] { 0, 2 })
                Set(NvmModelEdit.MarkGates(_map, _map.Rooms[room], 0.05f, out _));
            foreach (var position in new Vector3[] { new(8, 0, 1), new(8, 0, 6), new(3, 0, 8), new(7, 0, 8.5f), new(12, 0, 8), new(20, 0, 20), new(60, 0, 60), new(61, 0, 60) })
                mcg = NvmModelEdit.WithNode(mcg, position);
            Set(null, null, mcg);
            foreach (int room in new[] { 0, 1, 2, 3 })
            {
                var linked = NvmModelEdit.WithRoomLinked(_map, _map.Rooms[room], 2);
                Set(null, linked.Mcp, linked.Mcg);
            }
            Set(null, null, NvmEdit.WithEdge(_map, _map.Mcg, 7, 6, 6, 3.5f));
            (_map.Mcg.Nodes[1].Unk18, _map.Mcg.Nodes[2].Unk18) = (5, 0);
            // Connected one way
            _map.Mcp.Rooms[2].ConnectedRoomIndices.Clear();

            // BND3 defaults to a timestamp. Keep the version of the original reference files.
            var binder = new BND3 { Version = "26M27X0" };
            int id = 40;
            foreach (var (name, nvm) in _map.Files.OrderBy(f => f.Key, StringComparer.OrdinalIgnoreCase))
                binder.Files.Add(new BinderFile(SoulsFormats.Binder.FileFlags.Flag1, id++, folder + name + ".nvm", nvm.Write()));
            Binder = binder.Write();
            Mcp = _map.Mcp.Write();
            Mcg = _map.Mcg.Write();
        }

        #endregion

        public byte[] Run()
        {
            Create();
            Read();
            Done("Read", new { world.MapId, world.Profile.Game, Parts = _parts.Select(p => new { p.Name, p.Model, Position = Floats(p.Position), Rotation = Floats(p.Rotation), Scale = Floats(p.Scale) }) },
                _map.Rooms.Select(r => new { File = r.FileName, World = Matrix(r.World) }));
            Validate();
            for (int session = 0; session < 24; session++)
            {
                Read();
                Done("Reset");
                for (int i = 0; i < 12; i++)
                    Again(Edit);
            }
            for (int i = 0; i < 60; i++)
            {
                Read();
                Done("Reset");
                for (int k = Random.Next(1, 4); k > 0; k--)
                    Again(Spoil);
                Again(Validate);
                for (int k = 0; k < 2; k++)
                    Again(Edit);
            }
            Facing();
            return Lines;
        }

        /// <summary>A step that throws is taken back.</summary>
        private void Again(Action step)
        {
            var before = _map;
            if (!Try(step))
                _map = before;
        }

        private void Edit()
        {
            Action[] steps =
            [
                Move, Move, Move, Entity, MoveNode, RemoveEdge, AddEdge, Gate, AddNode, RemoveNode, AddFace, AddFace, AddFace, AddFace, RemoveFace, RemoveFace, RemoveFace,
                MarkGates, FindGates, NodesOnGates, Link, Link, AddRoom, RemoveRoom, Validate, Overlay, Overlay, Pick, Pick, PickNode, UpdateBinder, NewNames, Vertices,
            ];
            Of(steps)();
        }

        private NvmRoom Room() => _map.Rooms[Random.Next(_map.Rooms.Count)];

        private NvmRoom Mesh() => Of(_map.Rooms.Where(r => r.Nvm != null).ToList());

        private Vector3 Near(NvmRoom room, float size)
        {
            var gates = Enumerable.Range(0, room.Nvm.Triangles.Count).Where(t => (room.Nvm.Triangles[t].Flags & NVM.TriangleFlags.GATE) != 0).ToList();
            int triangle = gates.Count > 0 && Sometimes(0.5) ? Of(gates) : Random.Next(room.Nvm.Triangles.Count);
            return Vector3.Transform(NvmGeometry.Centre(room.Nvm, triangle), room.World) + Between3(size);
        }

        #region Edits

        /// <summary>Moves vertices, with the boxes and nodes that follow them.</summary>
        private void Move()
        {
            var room = Mesh();
            var vertices = room.Nvm.Vertices.ToList();
            var moves = new List<object>();
            int count = Random.Next(1, 8);
            for (int i = 0; i < count; i++)
            {
                int vertex = Random.Next(vertices.Count);
                var by = Between3(Of([0.2f, 2]));
                vertices[vertex] += by;
                moves.Add(new { Vertex = vertex, By = Floats(by) });
            }
            var after = NvmEdit.WithVertices(room.Nvm, vertices);
            var rooms = _map.Rooms.Where(r => r.FileName == room.FileName).ToList();
            var mcp = NvmEdit.WithRoomBoxes(_map, _map.Mcp, rooms.Select(r => (r, r.Nvm, after)));
            var mcg = NvmEdit.WithNodesFollowing(_map, _map.Mcg, rooms.ToDictionary(r => r, _ => after), out int moved);
            bool isChanged = !ReferenceEquals(mcp, _map.Mcp);
            Set(new Dictionary<string, NVM> { [room.FileName] = after }, mcp, mcg);
            Done("Move", new { Room = room.Index, Moves = moves }, new { Nodes = moved, Boxes = isChanged });
        }

        private void Entity()
        {
            var room = Mesh();
            int entity = Random.Next(-1, room.Nvm.Entities.Count + 1), id = Random.Next(5000);
            var triangles = Enumerable.Range(0, Random.Next(9)).Select(_ => Random.Next(room.Nvm.Triangles.Count)).ToList();
            SetFile(room, NvmEdit.WithEntity(room.Nvm, entity, id, triangles));
            Done("Entity", new { Room = room.Index, Entity = entity, Id = id, Triangles = triangles });
        }

        private void MoveNode()
        {
            int node = Random.Next(_map.Mcg.Nodes.Count);
            var to = _map.Mcg.Nodes[node].Position + Between3(Of([1, 6]));
            Set(null, null, NvmEdit.WithNodePosition(_map.Mcg, node, to));
            Done("MoveNode", new { Node = node, To = Floats(to) });
        }

        private void RemoveEdge()
        {
            int edge = Random.Next(_map.Mcg.Edges.Count);
            Set(null, null, NvmEdit.WithoutEdge(_map.Mcg, edge));
            Done("RemoveEdge", new { Edge = edge });
        }

        private void AddEdge()
        {
            int a = Random.Next(_map.Mcg.Nodes.Count), b = Random.Next(_map.Mcg.Nodes.Count), room = Random.Next(_map.Mcp.Rooms.Count);
            float cost = Between(1, 30);
            Set(null, null, NvmEdit.WithEdge(_map, _map.Mcg, a, b, room, cost));
            Done("AddEdge", new { A = a, B = b, Room = room, Cost = cost });
        }

        private void Gate()
        {
            var room = Room();
            var at = room.Nvm == null ? Vector3.Zero : Near(room, 2);
            int node = Random.Next(_map.Mcg.Nodes.Count);
            Done("Gate", new { Room = room.Index, At = Floats(at), Node = node }, new
            {
                Near = NvmEdit.GateTrianglesNear(room, at, 2), Node = NvmEdit.NodeTriangles(_map, node).Select(t => new[] { t.Room.Index, t.Triangle }),
            });
        }

        private void AddNode()
        {
            var at = Near(Mesh(), 1);
            Set(null, null, NvmModelEdit.WithNode(_map.Mcg, at));
            Done("AddNode", new { At = Floats(at) });
        }

        private void RemoveNode()
        {
            int node = Random.Next(_map.Mcg.Nodes.Count);
            Set(null, null, NvmModelEdit.WithoutNode(_map.Mcg, node));
            Done("RemoveNode", new { Node = node });
        }

        private void AddFace()
        {
            var room = Mesh();
            var nvm = room.Nvm;
            var open = new List<(int A, int B)>();
            foreach (var triangle in nvm.Triangles)
                for (int k = 0; k < 3; k++)
                    if (NvmGeometry.Neighbours(triangle)[k] < 0 || Sometimes(0.02))
                        open.Add(NvmGeometry.Edges(triangle)[k]);
            var (a, b) = Of(open);
            var next = open.Where(e => (e.A == b || e.B == b) && e != (a, b)).Select(e => e.A == b ? e.B : e.A).ToList();
            NavFaceCorner Existing(int vertex) => NavFaceCorner.Existing(vertex, vertex < nvm.Vertices.Count ? nvm.Vertices[vertex] : default);
            List<NavFaceCorner> corners = [Existing(a), Existing(b)];
            if (next.Count > 0 && Sometimes(0.5))
                corners.Add(Existing(Of(next)));
            else if (Sometimes(0.2))
                corners.Add(Existing(Of([a, Random.Next(nvm.Vertices.Count), nvm.Vertices.Count])));
            else
                corners.Add(NavFaceCorner.New((nvm.Vertices[a] + nvm.Vertices[b]) / 2 + Between3(Of([0.001f, 1, 3]))));
            if (Sometimes(0.1))
                corners[0] = NavFaceCorner.New(nvm.Vertices[a] + Between3(2));
            for (int turn = Random.Next(3); turn > 0; turn--)
                corners = [corners[2], corners[0], corners[1]];
            var r = NvmFaceAdd.Build(nvm, corners);
            if (r.Ok)
                SetFile(room, r.Nvm);
            Done("AddFace", new { Room = room.Index, Corners = corners.Select(c => c.IsNew ? new { V = -1, P = Floats(c.Point) } : new { V = c.Vertex, P = (float[])null }) },
                r.Ok ? new { r.Face, r.Joined, r.NewVertices, r.DataFrom } : null, r.Error);
        }

        private void RemoveFace()
        {
            var room = Sometimes(0.95) ? Mesh() : Room();
            int count = room.Nvm?.Triangles.Count ?? 1;
            int triangle = Sometimes(0.03) ? count : Random.Next(count);
            var r = NvmFaceRemove.Build(_map, room, triangle);
            if (r.Ok)
                SetFile(room, r.Nvm, r.Mcg);
            Done("RemoveFace", new { Room = room.Index, Face = triangle }, r.Ok ? new { r.VerticesRemoved, r.Opened } : null, r.Error);
        }

        private void MarkGates()
        {
            var room = Room();
            float tolerance = Of([0.005f, 0.05f, 1]);
            Set(NvmModelEdit.MarkGates(_map, room, tolerance, out int marked));
            Done("MarkGates", new { Room = room.Index, Tolerance = tolerance }, marked);
        }

        private void FindGates()
        {
            var room = Room();
            Set(null, null, NvmModelEdit.WithEdgeGatesFound(_map, _map.Mcg, room));
            Done("FindGates", new { Room = room.Index });
        }

        private void NodesOnGates()
        {
            var room = Room();
            float within = Between(0.2f, 5);
            Done("NodesOnGates", new { Room = room.Index, Within = within }, NvmModelEdit.NodesOnGates(_map, room, within));
        }

        private void Link()
        {
            var room = Room();
            float within = Of([0.5f, 2, 20]);
            var (mcp, mcg, added) = NvmModelEdit.WithRoomLinked(_map, room, within);
            Set(null, mcp, mcg);
            Done("Link", new { Room = room.Index, Within = within }, added);
        }

        private void AddRoom()
        {
            var room = Mesh();
            Vector3 position = Between3(30), rotation = Between3(180);
            var (mcp, mcg) = NvmModelEdit.WithRoomAdded(_map, room.Nvm, NvmPlacement.PartWorld(position, rotation, Vector3.One));
            Set(null, mcp, mcg);
            Done("AddRoom", new { Room = room.Index, Position = Floats(position), Rotation = Floats(rotation) });
        }

        private void RemoveRoom()
        {
            int room = Random.Next(_map.Rooms.Count + 1);
            var (mcp, mcg) = NvmModelEdit.WithRoomRemoved(_map, room);
            Set(null, mcp, mcg);
            Done("RemoveRoom", new { Room = room });
        }

        private void UpdateBinder()
        {
            var names = _map.Files.Keys.ToList();
            List<string> Some(double chance) => names.Where(_ => Sometimes(chance)).ToList();
            List<string> edited = Some(0.5), removed = Some(0.2), added = Some(0.1);
            var binder = BND3.Read(Binder);
            string order = Of(["Sorted", "Reversed", "Empty"]);
            if (order == "Reversed")
                binder.Files.Reverse();
            else if (order == "Empty")
                binder.Files.Clear();
            // Files that the binder doesn't have yet
            var fresh = Sometimes(0.5) ? names.Where(n => binder.Files.RemoveAll(f => f.Name.EndsWith($"\\{n}.nvm") && Sometimes(0.3)) > 0).ToList() : [];
            added.AddRange(fresh);
            if (Sometimes(0.1))
                added.Add("n7777B0");
            NvmModelEdit.UpdateBinder(binder, world.MapId, world.Profile, n => _map.Files.GetValueOrDefault(n), edited, added, removed);
            Done("UpdateBinder", new { Order = order, Fresh = fresh, Edited = edited, Added = added, Removed = removed }, new
            {
                Files = binder.Files.Select(f => $"{f.ID} {f.Name}"), Hash = binder.Files.Aggregate(new Hash(), (hash, f) => hash.Add(f.Bytes.ToArray())).ToString(),
            });
        }

        private void NewNames()
        {
            var taken = Of([new string[0], ["n0011B0", "x9000"], ["N0008b0"], ["n9999B0"], ["n9999B0", "n0000B0", "n0001B0"], ["n12"]]);
            var (model, file) = NvmModelEdit.NewNames(_map, taken);
            Done("NewNames", new { Taken = taken }, new[] { model, file });
        }

        /// <summary>The vertices of a room while they are being moved.</summary>
        private void Vertices()
        {
            var copy = new NvmVertexCopy(Mesh());
            var near = Near(copy.Room, 1);
            var weights = copy.Falloff(near, 1, 3);
            var by = Between3(1);
            copy.MoveWorld(weights, by);
            var origin = near + new Vector3(Between(-1, 1), 8, Between(-1, 1));
            bool hit = copy.RayCast(origin, near - origin, out int on, out float distance, out var point);
            Done("Vertices", new { Room = copy.Room.Index, Near = Floats(near), By = Floats(by), Origin = Floats(origin), Direction = Floats(near - origin) }, new
            {
                copy.MovedCount, Hash = Of(copy.Vertices), Hit = hit ? new { Face = on, Corner = copy.NearestCorner(on, point), Hash = new Hash().Add(distance).Add(point).ToString() } : null,
            });
        }

        #endregion

        #region Looking

        private void Validate()
        {
            var issues = NvmValidator.Validate(_map);
            var texts = issues.Select(i => $"{i.Severity} {i.Code} {i.File} {string.Join('|', i.Args)} {i.MapId} {i.Face} {i.Room}").ToList();
            Done("Validate", null, new
            {
                Codes = issues.GroupBy(i => i.Code).OrderBy(g => g.Key.ToString(), StringComparer.Ordinal).ToDictionary(g => g.Key.ToString(), g => g.Count()),
                Some = texts.TakeLast(3), Hash = Hash.Of(string.Join('\n', texts)),
            });
        }

        private static object Batches(NavOverlay overlay) => overlay.Batches.Values.Select(b => new
        {
            Layer = b.Layer, b.Key, b.FaceCount, Lines = b.Lines.Count,
            Hash = b.Triangles.Aggregate(b.Lines.Aggregate(new Hash(), (hash, l) => hash.Add(l.Item1).Add(l.Item2)), (hash, t) => hash.Add(t.Item1).Add(t.Item2).Add(t.Item3)).ToString(),
        });

        private (List<int> Hidden, int Moved, Func<NvmRoom, IReadOnlyList<Vector3>> Vertices, Func<NvmRoom, bool> Include) Shown()
        {
            var hidden = Sometimes(0.5) ? [] : _map.Rooms.Where(_ => Sometimes(0.3)).Select(r => r.Index).ToList();
            int moved = Sometimes(0.5) ? -1 : Room().Index;
            return (hidden, moved, room => room.Index == moved ? room.Nvm.Vertices.Select(v => v + new Vector3(0.5f, 1, 0)).ToList() : null, hidden.Count == 0 ? null : room => !hidden.Contains(room.Index));
        }

        private void Overlay()
        {
            var all = Enum.GetValues<NavOverlayLayer>();
            var layers = all.Where(_ => Sometimes(0.8)).ToHashSet();
            var (hidden, moved, vertices, include) = Shown();
            int room = Random.Next(_map.Rooms.Count), entity = Random.Next(-1, 3), node = Random.Next(-1, 9), edge = Random.Next(-1, 9);
            var overlay = NvmOverlayBuilder.Build(_map, layers, vertices, include, new NvmOverlayBuilder.Selection(_map.Rooms[room], entity, node, edge));
            Done("Overlay", new { Layers = layers, Hidden = hidden, Moved = moved, Room = room, Entity = entity, Node = node, Edge = edge }, Batches(overlay));
        }

        private void Pick()
        {
            var (hidden, moved, vertices, include) = Shown();
            var near = Near(Mesh(), 2);
            var origin = near + new Vector3(Between(-5, 5), Of([9, -9]), Between(-5, 5));
            var direction = Sometimes(0.8) ? near - origin : Between3(1);
            var hit = NvmOverlayBuilder.Pick(_map, origin, direction, vertices, include);
            Done("Pick", new { Hidden = hidden, Moved = moved, Origin = Floats(origin), Direction = Floats(direction) }, hit == null ? null : new
            {
                Room = hit.Room.Index, hit.Triangle, Hash = new Hash().Add(hit.Distance).Add(hit.Point).ToString(), Outline = Batches(NvmOverlayBuilder.Highlight(_map, hit, vertices(hit.Room))),
            });
        }

        private void PickNode()
        {
            var at = Of(_map.Mcg.Nodes).Position + Between3(1);
            var origin = at + Between3(20);
            float within = Between(0, 4);
            var direction = (at - origin) * Of([1, 1, -0.5f]);
            Done("PickNode", new { Origin = Floats(origin), Direction = Floats(direction), Within = within }, NvmOverlayBuilder.PickNode(_map, origin, direction, within));
        }

        #endregion

        /// <summary>Makes the map wrong in one place.</summary>
        private void Spoil()
        {
            int value = Of([-1, 0, 1, 2, 5, 900]), kind = Random.Next(16);
            var room = Mesh();
            var nvm = NvmEdit.Copy(room.Nvm);
            var mcp = NvmEdit.Copy(_map.Mcp);
            var mcg = NvmEdit.Copy(_map.Mcg);
            int i = kind switch { < 2 => Random.Next(nvm.Triangles.Count), 2 => Random.Next(3), 3 or 4 => 0, < 9 => Random.Next(mcp.Rooms.Count), < 13 => Random.Next(mcg.Edges.Count), _ => Random.Next(mcg.Nodes.Count) };
            switch (kind)
            {
                case 0: nvm.Triangles[i].VertexIndex2 = value; break;
                case 1: nvm.Triangles[i].EdgeIndex3 = value; break;
                case 2: nvm.Entities[i].TriangleIndices.Add(value); break;
                case 3: nvm.RootBox.ChildBox2.ChildBox3.ChildBox1.TriangleIndices.Add(value); break;
                case 4: nvm.RootBox.MaxValueCorner -= new Vector3(value); break;
                case 5: mcp.Rooms[i].ConnectedRoomIndices.Add(value); break;
                case 6: mcp.Rooms[i].LocalIndex = value; break;
                case 7: mcp.Rooms[i].MapID += (uint)value; break;
                case 8: mcp.Rooms[i].BoundingBoxMin -= new Vector3(0, value, 0); break;
                case 9: mcg.Edges[i].NodeIndexB = value; break;
                case 10: mcg.Edges[i].MCPRoomIndex = value; break;
                case 11: mcg.Edges[i].UnkIndicesA.Add(value); break;
                case 12: mcg.Edges[i].MapID = _map.MapUid + (uint)value; break;
                case 13: mcg.Nodes[i].Position += new Vector3(value * 1.37f, 0, 0); break;
                case 14: mcg.Nodes[i].ConnectedEdgeIndices[0] = value; break;
                default: mcg.Nodes[i].ConnectedNodeIndices[0] = value; break;
            }
            Set(new Dictionary<string, NVM> { [room.FileName] = nvm }, mcp, mcg);
            // Only files that can be written, whose hash shows that both sides did the same
            Done("Spoil", new { Kind = kind, Room = room.Index, I = i, Value = value });
        }

        private void Facing()
        {
            for (int i = 0; i < 6; i++)
            {
                var triangles = Enumerable.Range(0, 3 * Random.Next(1, 6)).Select(_ => Between3(5)).ToList();
                var result = NvmModelEdit.FacingUp(triangles);
                Line(new { Op = "Facing", Args = triangles.Select(Floats), Result = Of(result) });
            }
        }
    }
}
