using System.Numerics;
using Smithbox.Parity.Nav;
using Smithbox.Parity.Nav.Scripts;
using SoulsFormats;
using StudioCore.Editors.MapEditor;

namespace Smithbox.Parity.Generators;

/// <summary>
/// What the Navigation tool makes of the NGP of two made maps, one for each version of Dark Souls II. Each line of a script
/// is a step with a hash of the file after it.
/// </summary>
public sealed class MaptoolsNavNgpScripts : IFixtureGenerator
{
    public string Crate => "sb-navmesh";

    public void Generate(Fixtures fixtures)
    {
        foreach (var (name, profile) in new[] { ("ds2", NgpGameProfile.DS2), ("ds2s", NgpGameProfile.DS2S) })
        {
            var maker = new Maker(name, profile);
            fixtures.Bytes($"nav_ngp/{name}.jsonl", maker.Run());
            fixtures.Bytes($"nav_ngp/{name}.script.ngp", maker.File);
        }
    }

    private sealed class Maker(string name, NgpGameProfile profile) : Script(name)
    {
        private const string MapId = "m10_02_00_00";
        private static readonly Vector3 Offset = new(10, 1, -5);
        private static readonly List<NgpReader.PartInfo> AllParts =
            new[] { "n01_0000", "n01_0001", "N01_0302", "n02_0400", "o01_0500" }.Select(m => new NgpReader.PartInfo($"{m}_0000", m, null)).ToList();

        public byte[] File;
        private int _parts = AllParts.Count;
        private NgpMap _map;
        private NGP Ngp => _map.Ngp;

        private void Set(NGP ngp) => _map = NgpReader.Build(MapId, profile, ngp, AllParts.Take(_parts).ToList(), Matrix4x4.CreateTranslation(Offset));

        private void Done(string op, object args = null, object result = null, string error = null) =>
            Line(new { Op = op, Args = args, Result = result, Error = error, State = IsWhole ? new Hash().Add(Ngp.Write()).ToString() : null });

        /// <summary>Whether each face has flags. C# writes a file even if not, but can't read it.</summary>
        private bool IsWhole => Ngp.Meshes.All(m => m.FaceFlags.Count == m.Faces.Count);

        private static string HashOf(IEnumerable<Vector3> points) => points.Aggregate(new Hash(), (hash, p) => hash.Add(p)).ToString();

        #region The map

        /// <summary>Ground with holes at a height, whose borders are flat.</summary>
        private List<List<Vector3>> Ground(int width, int depth, float cell, Vector3 at)
        {
            var heights = new Dictionary<(int, int), float>();
            Vector3 At(int x, int z)
            {
                if (!heights.TryGetValue((x, z), out float y))
                    heights[(x, z)] = y = x == 0 || z == 0 || x == width || z == depth ? 0 : Between(-0.2f, 0.2f);
                return at + new Vector3(x * cell, y, z * cell);
            }
            var polygons = new List<List<Vector3>>();
            for (int x = 0; x < width; x++)
                for (int z = 0; z < depth; z++)
                {
                    if (Sometimes(0.08))
                        continue;
                    List<Vector3> polygon = [At(x, z), At(x, z + 1), At(x + 1, z + 1), At(x + 1, z)];
                    if (Sometimes(0.3))
                        polygon.Reverse();
                    polygons.Add(polygon);
                }
            return polygons;
        }

        private void Create()
        {
            var ngp = new NGP { Version = profile.Version, MapId = NGP.Ids.Map(10) };
            void Add(int slot, params List<Vector3>[] polygons) => ngp = NgpModelEdit.WithMeshAdded(ngp, NgpModelEdit.FromPolygons(polygons, slot));
            Add(3, [.. Ground(8, 6, 2, Vector3.Zero)]);
            Add(4, [.. Ground(5, 6, 2, new(16, 0, 0))]);
            // Over the first one, and the last over both
            Add(5, [.. Ground(4, 3, 1.5f, new(4, 5, 3))]);
            Add(9, [.. Ground(5, 2, 2, new(0, -9, 12)), .. Ground(3, 2, 2, new(2, -4, 12.3f))]);
            Add(0, [.. Ground(3, 3, 3, new(12, 11.3f, 2))]);
            // One mesh is the other way up
            var turned = NgpModelEdit.Moved(ngp.Meshes[1], Vector3.Zero);
            foreach (var face in turned.Faces)
                (face.V2, face.V3) = (face.V3, face.V2);
            ngp = NgpModelEdit.WithMeshReplaced(ngp, 1, turned);
            foreach (var mesh in ngp.Meshes)
                for (int f = 0; f < mesh.FaceFlags.Count; f++)
                    if (Sometimes(0.2))
                        mesh.FaceFlags[f] = Of<uint>([0x3, 0x7 | 0x10, 0x5 | 0x80, 0x6 | 0x400]);
            File = ngp.Write();
        }

        #endregion

        public byte[] Run()
        {
            Create();
            Read();
            Done("Read", new { MapId, profile.Game, Offset = Floats(Offset), Parts = AllParts.Select(p => new[] { p.Name, p.ModelName }) }, _map.Meshes.Select(m => m.Label));
            Again(Validate);
            for (int session = 0; session < 30; session++)
            {
                Read();
                Done("Reset");
                for (int i = 0; i < 12; i++)
                    Again(Edit);
                Again(Validate);
            }
            for (int session = 0; session < 40; session++)
            {
                Read();
                Done("Reset");
                for (int i = 0; i < 4; i++)
                    Again(Sometimes(0.5) ? Ladder : Drop);
                Again(Validate);
            }
            for (int i = 0; i < 90; i++)
            {
                Read();
                Done("Reset");
                for (int k = Random.Next(1, 3); k > 0; k--)
                    Again(Spoil);
                Again(Validate);
                if (!IsWhole)
                {
                    Again(Overlay);
                    continue;
                }
                Again(Of(new Action[] { Overlay, Pick, Edges, Ladder, Drop, Boxes }));
                Again(Edit);
            }
            Groups();
            return Lines;
        }

        private void Read()
        {
            _parts = AllParts.Count;
            Set(NGP.Read(File));
        }

        /// <summary>A step that throws is taken back.</summary>
        private void Again(Action step)
        {
            var (before, parts) = (NgpEdit.Copy(Ngp), _parts);
            if (Try(step))
                return;
            _parts = parts;
            Set(before);
        }

        private void Edit()
        {
            Action[] steps =
            [
                Ladder, Ladder, Ladder, Ladder, Ladder, Drop, Drop, Drop, Drop, Drop, Move, Move, AddMesh, ReplaceMesh, RemoveMesh, Overlay, Overlay, Pick, Pick, PickGate, Edges, Boxes, Steep, NewNames,
                Vertices, Rebuild,
            ];
            Of(steps)();
        }

        private int Mesh() => Random.Next(Ngp.Meshes.Count);

        private static List<NGP.Edge> Open(NGP.Mesh mesh) => mesh.Edges.Where(e => e.Face1 == NGP.Ids.None).ToList();

        /// <summary>A place on a mesh, in the file.</summary>
        private Vector3 On(int mesh)
        {
            var (a, b, c) = NgpGeometry.Corners(Ngp.Meshes[mesh], Random.Next(Ngp.Meshes[mesh].Faces.Count));
            return Vector3.Lerp(Vector3.Lerp(a, b, Between(0, 1)), c, Between(0, 1));
        }

        #region Edits

        private void Move()
        {
            var moves = new List<object>();
            var changed = new Dictionary<int, IReadOnlyList<Vector3>>();
            foreach (int mesh in new[] { Mesh(), Mesh() }.Distinct())
            {
                var vertices = Ngp.Meshes[mesh].Vertices.ToList();
                for (int i = Random.Next(1, 8); i > 0; i--)
                {
                    int vertex = Random.Next(vertices.Count);
                    var by = Between3(Of([0.02f, 0.2f, 2]));
                    vertices[vertex] += by;
                    moves.Add(new { Mesh = mesh, Vertex = vertex, By = Floats(by) });
                }
                changed[mesh] = vertices;
            }
            Set(NgpEdit.WithVertices(Ngp, changed));
            Done("Move", new { Moves = moves });
        }

        private (object Args, NGP.Mesh Mesh) Make()
        {
            if (Sometimes(0.5))
            {
                int from = Mesh();
                var by = Of([new Vector3(26, 0, 0), new Vector3(0, 0, -12), Between3(10)]);
                return (new { From = from, By = Floats(by) }, NgpModelEdit.Moved(Ngp.Meshes[from], by));
            }
            var polygons = Sometimes(0.1) ? [] : Ground(Random.Next(1, 4), Random.Next(1, 4), 2, Of([new Vector3(26, 0, 0), new Vector3(0, 0, -4), Between3(10)]));
            polygons.Add([Vector3.Zero, Vector3.One]);
            polygons.Add([new(-0f, 0, 0), new(0, -0f, 0), new(2, 0, 0)]);
            int slot = Random.Next(20);
            return (new { Polygons = polygons.Select(p => p.Select(Floats)), Slot = slot }, NgpModelEdit.FromPolygons(polygons, slot));
        }

        private void AddMesh()
        {
            var (args, mesh) = Make();
            if (mesh != null)
                Set(NgpModelEdit.WithMeshAdded(Ngp, mesh));
            Done("AddMesh", args, mesh != null);
        }

        private void ReplaceMesh()
        {
            int index = Mesh();
            var (args, mesh) = Make();
            if (mesh != null)
                Set(NgpModelEdit.WithMeshReplaced(Ngp, index, mesh));
            Done("ReplaceMesh", new { Mesh = index, With = args }, mesh != null);
        }

        private void RemoveMesh()
        {
            int index = Mesh();
            Set(NgpModelEdit.WithMeshRemoved(Ngp, index));
            Done("RemoveMesh", new { Mesh = index });
        }

        private void Rebuild()
        {
            var meshes = Enumerable.Range(0, Ngp.Meshes.Count).Where(_ => Sometimes(0.5)).ToList();
            bool keeps = Sometimes(0.5);
            Set(NgpRebuild.Rebuild(Ngp, meshes, keeps));
            Done("Rebuild", new { Meshes = meshes, Keeps = keeps });
        }

        private void Strip(string op, object args, NgpStripResult r)
        {
            if (r.Problem == null)
                Set(r.Ngp);
            Done(op, args, r.Problem != null ? null : new
            {
                r.Mesh, r.Changed, Joined = new[] { r.BottomJoined, r.TopJoined }, Meshes = new[] { r.BottomMesh, r.TopMesh },
                r.StripFaces, r.LandingFaces, r.Facing, r.BottomPoints, r.Notes, Heights = new Hash().Add(r.Bottom).Add(r.Top).Add(r.MinSlope).ToString(),
            }, r.Problem == null ? null : "MAP_Navigation_Ngp_Strip_Problem_" + r.Problem);
        }

        /// <summary>A ladder up to an edge of a floor, mostly from about the height of one below it.</summary>
        private void Ladder()
        {
            int mesh = Mesh();
            var data = Ngp.Meshes[mesh];
            var edge = Of(Open(data));
            Vector3 a = data.Vertices[edge.VertexA], b = data.Vertices[edge.VertexB];
            var forward = new Vector3(b.Z - a.Z, 0, a.X - b.X);
            var (c, d, e) = NgpGeometry.Corners(data, edge.Face0);
            if (Vector3.Dot(forward, (c + d + e) / 3 - a) < 0)
                forward = -forward;
            if (Sometimes(0.2))
                forward = -forward;
            if (Sometimes(0.3))
                forward += Between3(1);
            if (Sometimes(0.02))
                forward = new(0, 1, 0);
            var foot = Vector3.Lerp(a, b, Between(0, 1));
            float top = foot.Y;
            if (forward != Vector3.Zero && Sometimes(0.6))
                foot += Vector3.Normalize(forward) * Between(-1, 0.3f);
            foot.Y = Of([0f, 0, 0, -9, -4, 5, top]) + Of([0f, 0, 0.3f, -0.3f, 1.5f]);
            top += Of([0f, 0, 0.5f, -0.5f, 2]);
            if (top < foot.Y && Sometimes(0.9))
                (top, foot.Y) = (foot.Y, top);
            int fallback = Sometimes(0.8) ? Mesh() : -1;
            Strip("Ladder", new { Foot = Floats(foot), Forward = Floats(forward), Top = top, Fallback = fallback }, NgpStripEdit.WithLadder(Ngp, foot, forward, top, fallback));
        }

        private void Drop()
        {
            // Mostly from a floor with another one below it
            int mesh = Sometimes(0.8) ? Of([2, 2, 3, 4]) : Mesh();
            var data = Ngp.Meshes[mesh];
            var edge = Of(Sometimes(0.95) ? Open(data) : data.Edges);
            int a = edge.VertexA, b = edge.VertexB;
            if (Sometimes(0.5))
                (a, b) = (b, a);
            if (Sometimes(0.03))
                b = Of([a, data.Vertices.Count, Random.Next(data.Vertices.Count)]);
            float run = Of([0.5f, 0.5f, 0.5f, 1, 2]), min = Of([0.5f, 0.5f, 3]), max = Of([30f, 30, 5]), snap = Of([1.5f, 1.5f, 0]);
            Strip("Drop", new { Mesh = mesh, A = a, B = b, Run = run, Min = min, Max = max, Snap = snap }, NgpStripEdit.WithDrop(Ngp, mesh, a, b, run, min, max, snap));
        }

        /// <summary>The nearest open edges to places.</summary>
        private void Edges()
        {
            var tries = Enumerable.Range(0, 8).Select(_ => (Mesh: Mesh(), Point: On(Mesh()) + Between3(1), Within: Of([3f, 0.5f]))).ToList();
            Done("Edges", tries.Select(t => new { t.Mesh, Point = Floats(t.Point), t.Within }),
                tries.Select(t => NgpStripEdit.NearestOpenEdge(Ngp, t.Mesh, t.Point, t.Within) is (int a, int b) ? new[] { a, b } : null));
        }

        private void NewNames()
        {
            var taken = Of([new string[0], ["n01_0400_0000"], ["n01_0400_0000", "N01_0401_0000", "n01_0402_0000"]]);
            var before = _parts;
            _parts = Random.Next(AllParts.Count + 1);
            Set(Ngp);
            var (model, part) = NgpModelEdit.NewNames(_map, taken);
            Done("NewNames", new { Taken = taken, Parts = _parts }, new[] { model, part });
            _parts = before;
            Set(Ngp);
        }

        /// <summary>The vertices of a mesh while they are being moved.</summary>
        private void Vertices()
        {
            int mesh = Mesh();
            var copy = new NgpVertexCopy(_map.Meshes[mesh], _map.World);
            var near = _map.Place(On(mesh)) + Between3(0.5f);
            var by = Between3(1);
            copy.MoveWorld(copy.Falloff(near, 1, 3), by);
            var origin = near + new Vector3(Between(-1, 1), 8, Between(-1, 1));
            bool hit = copy.RayCast(origin, near - origin, out int on, out float distance, out var point);
            Done("Vertices", new { Mesh = mesh, Near = Floats(near), By = Floats(by), Origin = Floats(origin), Direction = Floats(near - origin) }, new
            {
                copy.MovedCount, Hash = HashOf(copy.Vertices), Hit = hit ? new { Face = on, Corner = copy.NearestCorner(on, point), Hash = new Hash().Add(distance).Add(point).ToString() } : null,
            });
        }

        #endregion

        #region Looking

        private void Validate()
        {
            var issues = NgpValidator.Validate(_map);
            var texts = issues.Select(i => $"{i.Severity} {i.Code} {i.File} {string.Join('|', i.Args)} {i.MapId} {i.Face} {i.Room}").ToList();
            Done("Validate", new { Parts = _parts }, new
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

        private (List<int> Hidden, int Moved, Func<NgpMesh, IReadOnlyList<Vector3>> Vertices, Func<NgpMesh, bool> Include) Shown()
        {
            var hidden = Sometimes(0.5) ? [] : _map.Meshes.Where(_ => Sometimes(0.4)).Select(m => m.Index).ToList();
            int moved = Sometimes(0.5) ? -1 : Mesh();
            return (hidden, moved, mesh => mesh.Index == moved ? mesh.Mesh.Vertices.Select(v => v + new Vector3(0.5f, 1, 0)).ToList() : null, hidden.Count == 0 ? null : mesh => !hidden.Contains(mesh.Index));
        }

        private void Overlay()
        {
            var layers = Enum.GetValues<NavOverlayLayer>().Where(_ => Sometimes(0.8)).ToHashSet();
            var (hidden, moved, vertices, include) = Shown();
            var colorBy = Of(Enum.GetValues<NgpColorBy>());
            int gate = Random.Next(-1, Ngp.Gates.Count);
            Done("Overlay", new { Layers = layers, Hidden = hidden, Moved = moved, ColorBy = colorBy, Gate = gate }, Batches(NgpOverlayBuilder.Build(_map, layers, colorBy, include, gate, vertices)));
        }

        private void Pick()
        {
            var (hidden, moved, vertices, include) = Shown();
            var near = _map.Place(On(Mesh())) + Between3(0.5f);
            var origin = near + new Vector3(Between(-5, 5), Of([9, -9]), Between(-5, 5));
            var direction = Sometimes(0.8) ? near - origin : Between3(1);
            var hit = NgpOverlayBuilder.Pick(_map, origin, direction, include, vertices);
            Done("Pick", new { Hidden = hidden, Moved = moved, Origin = Floats(origin), Direction = Floats(direction) }, hit == null ? null : new
            {
                Mesh = hit.Mesh.Index, hit.Face, Hash = new Hash().Add(hit.Distance).Add(hit.Point).ToString(), Outline = Batches(NgpOverlayBuilder.Highlight(_map, hit, vertices(hit.Mesh))),
            });
        }

        private void PickGate()
        {
            var at = _map.Place(Of(Ngp.Gates).Position) + Between3(1);
            var origin = at + Between3(20);
            float within = Between(0, 4);
            if (Sometimes(0.5))
            {
                // Past more than one gate
                origin = _map.Place(Of(Ngp.Gates).Position);
                within = 6;
            }
            var direction = (at - origin) * Of([1, 1, -0.5f]);
            Done("PickGate", new { Origin = Floats(origin), Direction = Floats(direction), Within = within }, NgpOverlayBuilder.PickGate(_map, origin, direction, within));
        }

        private static string Faces(IEnumerable<(int Mesh, int Face)> faces) => faces.Aggregate(new Hash(), (hash, f) => hash.Add(f.Mesh).Add(f.Face)).ToString();

        private void Boxes()
        {
            var boxes = Enumerable.Range(0, 3).Select(_ => (Position: _map.Place(On(Mesh())), Rotation: Between3(3), Scale: Sometimes(0.1) ? new Vector3(1, 0, 1) : new Vector3(Between(0.2f, 2), 1, Between(0.2f, 2)))).ToList();
            float margin = Of([0, 0.5f]);
            var placed = boxes.Select(b => (Matrix4x4.CreateScale(b.Scale) * Matrix4x4.CreateFromYawPitchRoll(b.Rotation.X, b.Rotation.Y, b.Rotation.Z) * Matrix4x4.CreateTranslation(b.Position), new Vector3(-2, -1, -1), new Vector3(1, 2, 3))).ToList();
            var faces = NgpGeometry.FacesInBoxes(_map, placed, margin);
            Done("Boxes", new { Boxes = placed.Select(p => Matrix(p.Item1)), Margin = margin }, new { faces.Count, Hash = Faces(faces) });
        }

        private void Steep()
        {
            float slope = Of([3f, 10, 80]);
            uint type = Of<uint>([0, 0, 0x10, 0x18, 0x20, 0x28]);
            var (hidden, _, _, include) = Shown();
            var faces = NgpGeometry.SteepFaces(_map, slope, type, include);
            Done("Steep", new { Slope = slope, Type = type, Hidden = hidden }, new { faces.Count, Hash = Faces(faces) });
        }

        #endregion

        /// <summary>Makes the file wrong in one place.</summary>
        private void Spoil()
        {
            const int Kinds = 26;
            int value = Of([-1, 0, 1, 2, 5, 900, 0x7FFF]), kind = Random.Next(Kinds), m = Mesh();
            var mesh = Ngp.Meshes[m];
            int gates = Ngp.Gates.Count;
            int i = kind switch { < 6 => 0, < 9 => Random.Next(mesh.Faces.Count), 9 or 10 => Random.Next(mesh.Edges.Count), < 13 => 0, 16 => Random.Next(Ngp.GateEdgeRefs.Count), 17 => Random.Next(Ngp.MeshGateIndices.Count), 19 => Random.Next(Ngp.GateLinks.Count), 23 => Random.Next(mesh.Vertices.Count), _ => Random.Next(gates) };
            switch (kind)
            {
                case 0: Ngp.Version = profile.Version == NGP.NGPVersion.Vanilla ? NGP.NGPVersion.Scholar : NGP.NGPVersion.Vanilla; break;
                case 1: _parts = Random.Next(AllParts.Count); break;
                case 2: Ngp.MapId ^= (uint)value & 0xFFFFFF; break;
                case 3: mesh.Id += (uint)value; break;
                case 4: mesh.FaceFlags.RemoveAt(mesh.FaceFlags.Count - 1); break;
                case 5: mesh.BoundingBoxMax += new Vector3(value * 0.0004f, 0, 0); break;
                case 6: mesh.Faces[i].V2 = (short)value; break;
                case 7: mesh.FaceFlags[i] = Of<uint>([0x807, 0x1F, 0x17, 0x27, 0x47, 0x47, 0x8000_0007]); value = (int)mesh.FaceFlags[i]; break;
                case 8: mesh.Faces[i].HalfEdge2 = (ushort)value; break;
                case 9: mesh.Edges[i].VertexB = (short)value; break;
                case 10: mesh.Edges[i].Face1 = (short)value; break;
                case 11: Leaf(mesh).Add((short)value); break;
                case 12: Unlist(mesh.SplitTreeRoot, Leaf(mesh)[0]); break;
                case 13: Ngp.Gates[i].MeshBId = NGP.Ids.Mesh(10, value & 0x7F); break;
                case 14: Ngp.Gates[i].Id += (uint)value; break;
                case 15: Ngp.Gates[i].EdgeCount = value; break;
                case 16: Ngp.GateEdgeRefs[i] = value > 5 ? Ngp.GateEdgeRefs[i] ^ 0x8000 : NGP.Ids.EdgeRef(10, NGP.Ids.MeshOf(Ngp.GateEdgeRefs[i]), value & 0x7FFF); break;
                case 17: Ngp.MeshGateIndices[i] = (short)value; break;
                case 18: (mesh.GateCount, mesh.GateStart) = ((short)(value == 0 ? 0 : mesh.GateCount), (short)value); break;
                case 19: Ngp.GateLinks[i].TargetGate = value; break;
                case 20: Ngp.Gates[i].LinkCount = (short)value; break;
                case 21: Ngp.Gates[i].LinkStart = (short)value; break;
                case 22: Ngp.Gates[i].SideBEdgeStart = (short)value; break;
                case 23: mesh.Vertices[i] += new Vector3(0, value * 0.01f, 0); break;
                case 24: Ngp.Gates.RemoveAt(i); break;
                default:
                    for (int n = 0; n < 125; n++)
                        Ngp.Meshes.Add(NgpEdit.Copy(Ngp).Meshes[2]);
                    break;
            }
            Set(Ngp);
            Done("Spoil", new { Kind = kind, Mesh = m, I = i, Value = value, Parts = _parts });
        }

        private static List<short> Leaf(NGP.Mesh mesh)
        {
            var node = mesh.SplitTreeRoot;
            while (node.FaceIndices == null || node.FaceIndices.Count == 0)
                node = node.Left ?? node.Right;
            return node.FaceIndices;
        }

        /// <summary>Takes a face out of the whole tree.</summary>
        private static void Unlist(NGP.SplitNode node, short face)
        {
            if (node == null)
                return;
            node.FaceIndices?.RemoveAll(f => f == face);
            Unlist(node.Left, face);
            Unlist(node.Right, face);
        }

        private void Groups()
        {
            for (int i = 0; i < 12; i++)
            {
                uint[] Some(double chance) => Enumerable.Range(0, 4).Select(_ => Sometimes(chance) ? (uint)Random.NextInt64(1L << 32) : 0).ToArray();
                uint[][] Lists(int count, double chance) => Enumerable.Range(0, count).Select(_ => Some(chance)).ToArray();
                var (sources, navmeshes, collisions) = (Lists(3, 0.05), Lists(4, 0.8), Lists(i, 0.8));
                if (i == 0)
                    collisions = [[~0u, ~0u, ~0u, ~0u]];
                int bit = NgpModelEdit.NewGroupBit(sources, navmeshes, collisions, out bool fromSources);
                Line(new { Op = "Groups", Args = new { Sources = sources, Used = navmeshes.Concat(collisions) }, Result = new { Bit = bit, FromSources = fromSources, Groups = NgpModelEdit.GroupOf(bit) } });
            }
        }
    }
}
