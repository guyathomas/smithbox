using System.Numerics;
using System.Text.Json;
using System.Text.Json.Nodes;
using Andre.IO.VFS;
using Havok;
using Havok.Files;
using Havok.Shared;
using Smithbox.Parity.Nav;
using Smithbox.Parity.Nav.Scripts;
using StudioCore.Editors.MapEditor;

namespace Smithbox.Parity.Generators;

/// <summary>
/// Navmeshes that the Navigation tool generates: over made-up ground with walls, ledges and blockers, and for the whole
/// maps of <see cref="NavWorld"/>. Each line says what went in, with hashes of what came out.
/// </summary>
public sealed class MaptoolsNavGenerateScripts : IFixtureGenerator
{
    public string Crate => "sb-navmesh";

    public void Generate(Fixtures fixtures)
    {
        foreach (var kind in NavWorld.Kinds)
        {
            var fs = new RealVirtualFileSystem(NavWorld.Write(fixtures, kind), true);
            NavigationMap Read() => NavigationReader.Read(fs, kind.MapId, kind.Profile, kind.Neighbours);
            fixtures.Bytes($"nav_generate/{kind.Name}.grounds.jsonl", new Grounds(Read()).Run());
            fixtures.Bytes($"nav_generate/{kind.Name}.maps.jsonl", new Maps(Read, kind).Run());
        }
    }

    /// <summary>Settings that differ from a set's in a few places.</summary>
    private abstract class Generating(string seed) : Script(seed)
    {
        protected NavGenParameters Parameters(NavGenParameters p)
        {
            for (int i = Random.Next(9); i > 0; i--)
            {
                p = Random.Next(22) switch
                {
                    0 => p with { CellSize = Of([0.15f, 0.25f, 0.4f]) },
                    1 => p with { CellHeight = Of([0.05f, 0.2f]) },
                    2 => p with { MaxSlope = Of([20f, 45, 75]) },
                    3 => p with { AgentHeight = Of([0.5f, 1, 4]) },
                    4 => p with { AgentRadius = Of([0, 0.4f, 0.9f]) },
                    5 => p with { MaxClimb = Of([0.1f, 0.4f, 2]) },
                    6 => p with { MinRegionArea = Of([0, 10f, 60]), MergeRegionArea = Of([0, 5f, 90]) },
                    7 => p with { MaxEdgeLength = Of([0, 2f, 20]) },
                    8 => p with { MaxEdgeError = Of([0.2f, 0.6f, 2]) },
                    9 => p with { MaxVerticesPerFace = Of([2, 3, 4, 9]) },
                    10 => p with { SnapToCollision = false },
                    11 => p with { FaceSize = Of([0, 0.1f, 1, 5]) },
                    12 => p with { Shape = NavFaceShape.Triangles, ContourError = Of([0, 0.4f]) },
                    13 => p with { Shape = NavFaceShape.Triangles, TriangleEdge = Of([0, 1.5f, 3]) },
                    14 => p with { ContourError = Of([0, 0.03f, 0.5f]), ContourMinEdge = Of([0.2f, 1]) },
                    15 => p with { Simplify = true },
                    16 => p with { Simplify = true, SimplifyError = Of([0.02f, 0.6f]) },
                    17 => p with { TrianglesOnly = true },
                    18 => p with { Spill = Of([0.2f, 0.8f, 2]) },
                    19 => p with { JumpHeight = Of([0, 0.5f, 6]) },
                    20 => p with { FallHeight = Of([0, 1.5f, 40]) },
                    _ => p with { LinkReach = Of([1f, 2.5f, 12]) },
                };
            }
            return p with { Links = Sometimes(0.6) };
        }

        /// <summary>The settings that aren't those of the n set.</summary>
        protected static JsonNode Changed(NavGenParameters p)
        {
            var normal = JsonSerializer.SerializeToNode(NavGenParameters.DefaultN, Options).AsObject();
            var all = JsonSerializer.SerializeToNode(p with { Borders = null }, Options).AsObject();
            return new JsonObject(all.Where(value => !JsonNode.DeepEquals(value.Value, normal[value.Key])).Select(value => KeyValuePair.Create(value.Key, value.Value?.DeepClone())));
        }

        protected static string HashOf(IHavokNavMeshEdit mesh)
        {
            var hash = new Hash();
            foreach (var v in mesh.m_vertices)
                hash.Add(v.X).Add(v.Y).Add(v.Z).Add(v.W);
            foreach (var e in mesh.m_edges)
                hash.Add(e.m_a).Add(e.m_b).Add((int)e.m_oppositeEdge).Add((int)e.m_oppositeFace).Add((int)e.m_flags);
            foreach (var f in mesh.m_faces)
                hash.Add(f.m_startEdgeIndex).Add(f.m_numEdges).Add(f.m_startUserEdgeIndex).Add(f.m_numUserEdges).Add(f.m_clusterIndex);
            foreach (int data in mesh.m_faceData.Concat(mesh.m_edgeData))
                hash.Add(data);
            foreach (var corner in new[] { mesh.m_aabb.m_min, mesh.m_aabb.m_max })
                hash.Add(corner.X).Add(corner.Y).Add(corner.Z).Add(corner.W);
            return hash.Add(mesh.m_faceDataStriding).Add(mesh.m_edgeDataStriding).Add(mesh.m_erosionRadius).ToString();
        }

        /// <summary>A box as its first corner and three edges, and what stands on it.</summary>
        protected static NavBlocker Box(Vector3 origin, Vector3 x, Vector3 y, Vector3 z) =>
            NavBlocker.FromCorners([origin, origin + x, origin + y, origin + x + y, origin + z, origin + x + z, origin + y + z, origin + x + y + z]);

        protected static float[][] Edges(NavBlocker box) => new[] { 0, 1, 2, 4 }.Select(i => Floats(box.Corners()[i])).ToArray();
    }

    #region Ground

    private sealed class Grounds(NavigationMap map) : Generating(map.MapId)
    {
        private readonly HavokDocument _template = NavGenFile.FindTemplate(map);

        public byte[] Run()
        {
            for (int i = 0; i < 40; i++)
                Case();
            return Lines;
        }

        private void Case()
        {
            // A grid of heights in decimetres, with holes
            int size = Random.Next(2, 9);
            float cell = Of([1f, 1.5f, 2.5f]);
            int bump = Of([0, 3, 12, 30]);
            bool isStepped = Sometimes(0.4);
            var heights = new int?[(size + 1) * (size + 1)];
            for (int i = 0; i < heights.Length; i++)
            {
                heights[i] = Sometimes(0.04) ? null : Random.Next(bump + 1);
                if (isStepped)
                    heights[i] += i % (size + 1) > size / 2 ? Of([14, 14, 15]) : 0;
            }
            var triangles = new List<Vector3>();
            for (int i = 0; i < size * size; i++)
            {
                Vector3? At(int x, int z) => heights[z * (size + 1) + x] is int y ? new Vector3(x * cell, y / 10f, z * cell) : null;
                int x = i % size, z = i / size;
                if (At(x, z) is not { } a || At(x + 1, z) is not { } b || At(x + 1, z + 1) is not { } c || At(x, z + 1) is not { } d)
                    continue;
                // Facing up, or down as walls and ceilings do
                triangles.AddRange([a, c, b, a, d, c]);
            }

            float width = size * cell;
            NavBlocker RandomBox(float height)
            {
                float turn = Between(0, 1.5f), w = Between(0.4f, 5), d = Between(0.4f, 5);
                var (x, z) = (new Vector3(MathF.Round(1 - turn / 2, 2), 0, MathF.Round(turn, 2)), new Vector3(-MathF.Round(turn, 2), 0, MathF.Round(1 - turn / 2, 2)));
                // Some lean, so that they are ramps
                if (Sometimes(0.3))
                    x.Y = Between(-0.7f, 0.7f);
                return Box(new Vector3(Between(-1, width), Between(-1, 4), Between(-1, width)), x * w, new Vector3(0, height, 0), z * d);
            }
            var boxes = Enumerable.Range(0, Random.Next(6)).Select(_ => RandomBox(Between(0.2f, 3))).ToList();
            triangles.AddRange(boxes.SelectMany(box => box.Triangles()));
            var blockers = Enumerable.Range(0, Math.Max(0, Random.Next(6) - 2)).Select(_ => RandomBox(Between(1, 4))).ToList();

            var p = Parameters(Sometimes(0.7) ? NavGenParameters.DefaultN : NavGenParameters.DefaultO);
            if (Sometimes(0.5))
            {
                Vector3 Corner(float x, float z) => new(x * width, Between(-0.5f, 1.5f), z * width);
                p = p with { Borders = [(Corner(0, 0), Corner(1, 0)), (Corner(1, 0), Corner(1, 1)), (Corner(0.5f, 1), Corner(0, 1))] };
            }

            var polygons = NavigationGenerator.GeneratePolygons(triangles, p, blockers);
            var template = _template.ObjectsOf<IHavokNavMeshEdit>().First();
            var result = NavigationGenerator.Generate(triangles, p, template, blockers);
            var line = new
            {
                Size = size, Cell = cell, Heights = heights, Boxes = boxes.Select(Edges), Blockers = blockers.Select(Edges),
                Parameters = Changed(p), Borders = p.Borders?.Select(line => new[] { Floats(line.A), Floats(line.B) }),
                polygons.Error,
                Counts = new[]
                {
                    polygons.SnappedVertices, polygons.SpilledVertices, polygons.BorderVertices, polygons.ClippedFaces, polygons.ContouredFaces,
                    polygons.SimplifiedVertices, polygons.FlippedEdges, polygons.RefinedEdges,
                },
                Polygons = polygons.Polygons?.Count,
                PolygonHash = polygons.Polygons?.Aggregate(new Hash(), (hash, polygon) => polygon.Aggregate(hash.Add(polygon.Count), (h, corner) => h.Add(corner))).ToString(),
                Faces = result.Mesh?.m_faces.Count,
                Edges = result.Mesh?.m_edges.Count,
                MeshHash = result.Mesh == null ? null : HashOf(result.Mesh),
                Made = result.Mesh == null ? null : new[] { result.InsideCut, result.DroppedFaces, result.JumpLinks, result.FallLinks },
                File = result.Mesh == null ? null : new Hash().Add(HavokFile.Write(NavGenFile.Build(_template, result.Mesh))).ToString(),
            };
            Line(line);
        }
    }

    #endregion

    #region Whole maps

    private sealed class Maps(Func<NavigationMap> read, NavWorldKind kind) : Generating(kind.Name)
    {
        private NavigationMap _map;

        public byte[] Run()
        {
            Line(new { Input = 0, NavRegenerate.Prepare(read(), new NavRegenInput()).Error });
            for (int session = 0; session < 5; session++)
            {
                // Models in quarters aren't generated anew, so these go
                _map = read();
                var quarters = _map.Models.SelectMany(m => m.Quarters).Select(q => _map.Nva.Navmeshes.ToList().IndexOf(q.Entry)).OrderDescending().ToList();
                foreach (int i in quarters)
                    _map.Nva.Navmeshes.RemoveAt(i);
                Settle();
                _map = new NavigationMap(_map.MapId, _map.Nva, _map.Files.ToDictionary(), _map.Nvcs.ToList(), _map.Profile);
                Line(new { Reset = quarters, State = NavWorld.State(_map) });
                Step();
                Step();
            }
            return Lines;
        }

        /// <summary>
        /// Puts the meshes where their entries place them, and the entries at the origin, as nearly all of Elden Ring's are.
        /// The tool leaves the place of an entry as it is, and so new meshes would be in the wrong place.
        /// </summary>
        private void Settle()
        {
            foreach (var entry in _map.Nva.Navmeshes)
            {
                var toMap = NavigationMap.EntryToMap(entry);
                if (_map.FileOf(entry)?.Mesh is { } mesh)
                    for (int i = 0; i < mesh.m_vertices.Count; i++)
                    {
                        var v = mesh.m_vertices[i];
                        mesh.m_vertices[i] = new Vector4(Vector3.Transform(new Vector3(v.X, v.Y, v.Z), toMap), v.W);
                    }
                (entry.Position, entry.Rotation, entry.Scale) = (Vector3.Zero, Vector3.Zero, Vector3.One);
            }
        }

        /// <summary>Generates the map over its own navmeshes, some of which moved or went.</summary>
        private void Step()
        {
            var ids = _map.Models.Select(m => m.ModelID).Distinct().ToList();
            var input = new NavRegenInput
            {
                N = Parameters(NavGenParameters.DefaultN with { CellSize = 0.3f }), O = Parameters(NavGenParameters.DefaultO),
                SeedFromCurrent = Sometimes(0.8), KeepFaceData = Sometimes(0.6), DeriveFaceData = Sometimes(0.7), KeepModels = Sometimes(0.6),
                CurrentFaceHeight = Of([3f, 3, 0.2f]), ReachOverLinks = Sometimes(0.5), KeepLinks = Sometimes(0.7), StitchNeighbours = Sometimes(0.8),
                SnapBorders = Sometimes(0.8),
            };
            // By ModelID: what it becomes (-1 for an asset, null for nothing), and how far it is raised
            var parts = new List<(int Id, int? Becomes, float Raised)>();
            foreach (int id in ids)
                parts.Add((id, Random.Next(12) switch { 0 => null, 1 or 2 => -1, 3 => id + 5, _ => id }, Of([0, 0, 0, 0.1f, 1.2f, -4])));
            var triangles = 0;
            foreach (var (id, becomes, raised) in parts)
            {
                foreach (var entry in NavigationOverlayBuilder.EntriesOf(_map, NavmeshSet.N).Where(e => e.ModelID == id))
                {
                    if (_map.FileOf(entry)?.Mesh is not { } mesh || becomes is not int source)
                        continue;
                    var ground = new List<Vector3>();
                    for (int f = 0; f < mesh.m_faces.Count; f++)
                    {
                        var corners = NavigationOverlayBuilder.FaceCorners(mesh, f).Select(c => Vector3.Transform(c, NavigationMap.EntryToMap(entry)) + new Vector3(0, raised, 0)).ToList();
                        for (int k = 2; k < corners.Count; k++)
                            ground.AddRange([corners[0], corners[k - 1], corners[k]]);
                    }
                    int count = ground.Count / 3;
                    input.Add(ground, source, Enumerable.Range(0, Math.Max(0, count - 3)).Select(t => new uint[] { 7, 1, 43, 146, 2007, 5 }[t / 9 % 6]).ToList());
                    triangles += count;
                }
            }
            var boxes = Enumerable.Range(0, Random.Next(5)).Select(_ => (
                Box: Box(new Vector3(Between(0, 24), Between(-2, 3), Between(0, 24)), new Vector3(Between(1, 6), 0, 0), new Vector3(0, Between(0.3f, 3), 0), new Vector3(0, 0, Between(1, 6))),
                Model: Of([-1, ids[0], 77]))).ToList();
            foreach (var (box, model) in boxes)
                input.Add(box.Triangles().ToList(), model);
            for (int i = Random.Next(5); i > 0; i--)
                input.Seeds.Add(new Vector3(Between(0, 24), Between(-1, 4), Between(0, 24)));

            string[] known = [.. NavStitchPlanner.GridNeighbours(kind.MapId).Concat(_map.Nvcs.Select(n => n.Opposite(kind.MapId))).Where(_ => Sometimes(0.7)).Distinct()];
            bool isOver = Sometimes(0.7);
            var others = known.ToDictionary(id => id, id => NavWorld.Beside(read(), id, isOver));

            var prepared = NavRegenerate.Prepare(_map, input);
            var line = new
            {
                Input = triangles, Parts = parts.Select(p => new object[] { p.Id, p.Becomes, p.Raised }), Boxes = boxes.Select(b => new { b.Model, Edges = Edges(b.Box) }),
                Seeds = input.Seeds.Select(Floats), Known = known, IsOver = isOver, N = Changed(input.N), O = Changed(input.O),
                Flags = new[]
                {
                    input.SeedFromCurrent, input.KeepFaceData, input.DeriveFaceData, input.KeepModels, input.ReachOverLinks, input.KeepLinks, input.StitchNeighbours,
                    input.SnapBorders,
                },
                input.CurrentFaceHeight,
                prepared.Error,
            };
            if (prepared.Error != null)
            {
                Line(line);
                return;
            }
            var reports = prepared.Sets.ToDictionary(set => set.Key.ToString(), set => JsonSerializer.SerializeToNode(set.Value, Options));
            var result = NavRegenerate.Apply(_map, prepared, input, id => others.GetValueOrDefault(id));
            Line(new
            {
                line.Input, line.Parts, line.Boxes, line.Seeds, line.Known, line.IsOver, line.N, line.O, line.Flags, line.CurrentFaceHeight,
                Reports = reports,
                Whole = result.Whole.Values.Select(whole => new[] { HashOf(whole.Mesh), whole.Kept.Order().Aggregate(new Hash(), (hash, face) => hash.Add(face)).ToString() }),
                Result = new
                {
                    result.Replaced, result.Added, result.Removed, result.Skipped, result.Connections, result.Gates, result.NodeBankFacesKept,
                    result.NodeBankFacesDropped, result.CrossMapConnections, result.NeighboursNotLoaded,
                    Nvcs = result.Changes.NvcsChanged.Select(nvc => _map.Nvcs.ToList().IndexOf(nvc)).Order(),
                },
                Files = result.Files.Select(f => new { f.Name, Before = f.Before == null ? 0 : 1, After = f.After == null ? null : new Hash().Add(HavokFile.Write(f.After)).ToString() }),
                State = NavWorld.State(result.Map),
            });
            _map = result.Map;
        }
    }

    #endregion
}
