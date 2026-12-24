using System.Numerics;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;
using Andre.IO.VFS;
using Havok;
using Havok.Files;
using Havok.Shared;
using SoulsFormats;
using StudioCore.Editors.MapEditor;

namespace Smithbox.Parity.Nav;

/// <summary>
/// What the Navigation tool reads from the maps of <see cref="NavWorld"/>, and what its edits do to them.
///
/// Each map has a file of lines: the first is what was read, and the others are steps, each done to the map as the one
/// before left it, or as it was read after a reset. A step has its arguments, what it returned, the hash of the map's NVA and NVC files after it, and the
/// hashes of the Havok files it changed. The Rust test does the same steps.
/// </summary>
public sealed class MaptoolsNavModel : IFixtureGenerator
{
    public string Crate => "sb-navmesh";

    public static readonly JsonSerializerOptions Options = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        NumberHandling = JsonNumberHandling.AllowNamedFloatingPointLiterals,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        IncludeFields = true,
        Converters = { new JsonStringEnumConverter() },
    };

    public void Generate(Fixtures fixtures)
    {
        fixtures.Bytes("nav_model/rules.json", JsonSerializer.SerializeToUtf8Bytes(Rules(), Options));
        foreach (var kind in NavWorld.Kinds)
        {
            var fs = new RealVirtualFileSystem(NavWorld.Write(fixtures, kind), true);
            fixtures.Bytes($"nav_model/{kind.Name}.jsonl", new Script(() => NavigationReader.Read(fs, kind.MapId, kind.Profile, kind.Neighbours), kind).Run());
        }
    }

    #region Rules

    private static object Rules()
    {
        NavGameProfile[] profiles = [NavGameProfile.ER, NavGameProfile.NR, NavGameProfile.DB_NT, NavGameProfile.AC6, NavGameProfile.DS3, NavGameProfile.BB, NavGameProfile.SDT];
        string[] maps = ["m10_01_00_00", "m35_00_00_00", "m60_44_36_00", "m60_44_36_10", "m61_47_40_20", "m18_00_00_01"];
        string[] names =
        [
            "n10_01_00_00_001000", "o10_01_00_00_001000", "q60_49_37_00_493700_2", "q60_49_37_00_493700_4", "q60_49_37_00_4937002", "q_", "", "x10_01_00_00_001000", "n",
            "n1234", "n12345", "n12a45", "n10_01_00_00_00100", "n10_01_00_00_0010000", "n10_01_00_00_00100a", "N10_01_00_00_001000", "m60_44_36_10_443600",
        ];
        int[] ids = [0, 9999, 10000, 19999, 20000, 29999, 30000, 39999, 40000, 41000, 42999, 43999, 44000, -1];

        return new
        {
            Profiles = profiles.Select(p => new
            {
                p.Game,
                Sets = p.Sets.Length,
                Slots = new[] { 0, 3, 40 }.Select(count => p.GateCostSlots(count)),
                Folders = maps.Select(map => p.MapFolder(map)),
                NameIds = maps.SelectMany(map => new[] { (0, 0), (17, 1000), (300, 999_999), (4, 1_000_000), (5, -1) }.Select(x => p.ExpectedNameId(map, x.Item1, x.Item2))),
                Mirrors = new[] { 0u, 1_010_000_000u, 0xFFFF_FFFFu }.SelectMany(id => new[] { p.MirrorOf(id), p.UnmirrorOf(id) }),
            }),
            For = new[] { "DS1", "DB", "SDT", "", "NR" }.Select(game => NavGameProfile.For(game).Game),
            Maps = maps,
            Names = names.Select(name => new { Name = name, Range = NavBinderIds.RangeOf(name)?.First, Kind = NavBinderIds.KindOf(name), ModelId = NavBinderIds.ModelIdOfName(name) }),
            Ids = ids.Select(id => new { Id = id, Kind = NavBinderIds.KindOf(id) }),
            Packed = maps.Append("m1").Append("m10_01_00").Append("m10_01_00_0a").Append("m99_99_99_99_99").Select(map => new { Map = map, Id = NavBinderIds.PackedMapId(map) }),
            Costs = new[] { 0, 1.234f, 1.235f, 0.005f, 0.015f, 655.34f, 655.35f, 1e9f, -1, -0f, float.NaN, float.PositiveInfinity }.Select(m => new { Metres = m, Cost = NavGates.EncodeCost(m) }),
            Metres = new short[] { 0, 100, -1, -2, short.MinValue }.Select(c => new { Cost = c, Metres = NavGates.CostMetres(c) }),
            FaceBits = NavFaceDataBits.Face.Select(b => new { Bit = b.Key, Name = b.Value }),
            EdgeBits = NavFaceDataBits.Edge.Select(b => new { Bit = b.Key, Name = b.Value }),
            Parameters = new[]
            {
                NavGenParameters.DefaultN, NavGenParameters.DefaultO, NavGenParameters.DefaultN.WithShape(NavFaceShape.Triangles),
                (NavGenParameters.DefaultO with { ContourError = 0.3f }).WithShape(NavFaceShape.Triangles),
            },
            NvcNames = NavigationReader.NvcNamesFor("m60_44_36_10",
                ["m60_44_36_10_m60_44_37_00", "m60_43_36_00_m60_44_36_10", "m60_44_36_00_m60_44_36_01", "m60_44_36_10", "m60_44_36_10_m60_44_37_000"]),
        };
    }

    #endregion

    /// <summary>FNV-1a over little-endian values.</summary>
    public sealed class Hash
    {
        private ulong _value = 0xcbf29ce484222325;

        public Hash Add(ReadOnlySpan<byte> bytes)
        {
            foreach (byte b in bytes)
                _value = (_value ^ b) * 0x100000001b3;
            return this;
        }

        public Hash Add(int value) => Add(BitConverter.GetBytes(value));

        public Hash Add(Vector3 v) => Add(BitConverter.SingleToInt32Bits(v.X)).Add(BitConverter.SingleToInt32Bits(v.Y)).Add(BitConverter.SingleToInt32Bits(v.Z));

        public override string ToString() => _value.ToString("x16");

        public static string Of(ReadOnlySpan<byte> bytes) => new Hash().Add(bytes).ToString();
    }

    public static int[] Bits(Vector3 v) => [BitConverter.SingleToInt32Bits(v.X), BitConverter.SingleToInt32Bits(v.Y), BitConverter.SingleToInt32Bits(v.Z)];

    private sealed class Script(Func<NavigationMap> read, NavWorldKind kind)
    {
        private readonly Random _random = new(kind.Name.Aggregate(11, (hash, c) => hash * 31 + c));
        private readonly StringBuilder _lines = new();
        private NavigationMap _map = read();

        private List<NVA.Navmesh> List => _map.Nva.Navmeshes;
        private NavGameProfile Game => _map.Profile;

        private float Between(float min, float max) => MathF.Round(min + (max - min) * _random.NextSingle(), 3);
        private bool Sometimes(double chance) => _random.NextDouble() < chance;
        private T Of<T>(IReadOnlyList<T> items) => items[_random.Next(items.Count)];
        private Vector3 Point() => new(Between(-2, kind.Width * 12 + 2), Between(-2, 3), Between(-2, kind.Depth * 12 + 2));

        public byte[] Run()
        {
            Line(Read());
            var gates = Enumerable.Range(0, 13).Concat([20, 21, 22, 23]).ToList();
            var models = Enumerable.Range(12, 8).Concat([2, 5, 6, 7, 20, 21, 22]).ToList();
            for (int session = 0; session < 5; session++)
            {
                if (session > 0)
                {
                    _map = read();
                    Done("Reset", null, null);
                }
                for (int i = 0; i < 25; i++)
                    Step(Of(session % 2 == 0 ? gates : models));
            }

            // Lists as no game has them. A step that C# throws at is left out, with what it did.
            for (int session = 0; session < 3; session++)
            {
                List<Change> changes = null;
                for (int i = 0, thrown = 0; i < 20 && thrown < 6; i++)
                {
                    if (changes == null || !Try(() => Step(Of(gates.Concat(models).ToList()))))
                    {
                        thrown++;
                        _map = read();
                        Done("Reset", null, null);
                        changes ??= Changes();
                        changes.ForEach(Spoil);
                        // The map works out its models only once
                        _map = new NavigationMap(_map.MapId, _map.Nva, _map.Files, _map.Nvcs, Game);
                        Done("Spoil", new { Changes = changes }, null);
                    }
                }
            }
            return Encoding.UTF8.GetBytes(_lines.ToString());
        }

        private bool Try(Action step)
        {
            int length = _lines.Length;
            try
            {
                step();
                return true;
            }
            catch (Exception e) when (e is ArgumentException or IndexOutOfRangeException or InvalidOperationException or NullReferenceException or KeyNotFoundException)
            {
                _lines.Length = length;
                return false;
            }
        }

        private sealed record Change(string What, int I, int J, int Value);

        private List<Change> Changes()
        {
            int Entry() => _random.Next(List.Count);
            var withGates = List.Where(e => e.GateNodes.Count > 0).Select(Index).ToList();
            var connectors = _map.Nva.Connectors;
            var joined = connectors.FindIndex(c => c.NavMeshConnections.Count > 0);
            var changes = new List<Change>
            {
                new("ModelId", Entry(), 0, Of([-1, -5, 1_000_000, Of(List).ModelID])),
                new("ModelId", Entry(), 0, Of(List).ModelID),
                new("NameId", Entry(), 0, Of([-1, 0, 5, Of(List).NameID])),
                new("CopyGate", Of(withGates), 0, _random.Next(6, 17)),
                new("CopyGate", Of(withGates), 0, _random.Next(6, 17)),
                new("GateNotANumber", Of(withGates), 0, 0),
                new("ConnectionEdge", joined, 0, Of([-1, 1_000_000, 0])),
                new("ClearConnector", _random.Next(connectors.Count), 0, 0),
            };
            if (Sometimes(0.5))
                changes.Add(new("SwapEntries", Entry(), Entry(), 0));
            if (_map.Nvcs.Count > 0)
                changes.Add(new("OtherNvc", _random.Next(_map.Nvcs.Count), 0, 0));
            return changes;
        }

        private void Spoil(Change change)
        {
            var (what, i, j, value) = change;
            switch (what)
            {
                case "ModelId": List[i].ModelID = value; break;
                case "NameId": List[i].NameID = value; break;
                case "SwapEntries": (List[i], List[j]) = (List[j], List[i]); break;
                case "ClearConnector": _map.Nva.Connectors[i].NavMeshConnections.Clear(); break;
                case "ConnectionEdge": _map.Nva.Connectors[i].NavMeshConnections[j].EdgeIndex = value; break;
                case "OtherNvc":
                    var nvcs = _map.Nvcs.Select((n, k) => k == i ? new NvcFile { Name = "m60_00_00_00_m60_01_00_00", Nvc = n.Nvc } : n).ToList();
                    _map = new NavigationMap(_map.MapId, _map.Nva, _map.Files, nvcs, Game);
                    break;
                case "GateNotANumber": List[i].GateNodes[j].Position = new Vector3(float.NaN, 0, 0); break;
                case "CopyGate":
                    var gate = List[i].GateNodes[0];
                    for (int k = 1; k <= value; k++)
                    {
                        var copy = new NVA.GateNode { ConnectedNavmeshIndex = gate.ConnectedNavmeshIndex, NodeSubID = gate.NodeSubID, Position = gate.Position + new Vector3(k, 0, k), Unk14 = gate.Unk14, Unk18 = gate.Unk18 };
                        copy.NeighbourGateNodeCosts.Clear();
                        copy.NeighbourGateNodeCosts.AddRange(gate.NeighbourGateNodeCosts);
                        List[i].GateNodes.Add(copy);
                    }
                    break;
            }
        }

        private void Line(object line) => _lines.Append(JsonSerializer.Serialize(line, Options)).Append('\n');

        private object Read() => new
        {
            _map.MapId, Game = kind.Profile.Game, Nvcs = kind.Neighbours, _map.NameBase, _map.MapUid,
            Files = _map.Files.Values.Select(f => new
            {
                f.Name, f.BinderId, f.HasMediator, f.FaceCount,
                Trees = NavigationTree.TreesOf(f.Document, f.Mesh).Count,
                Tree = Tree(f.Mesh),
                Written = Hash.Of(HavokFile.Write(f.Document)),
            }),
            Entries = List.Select(e => new
            {
                Set = NavigationMap.SetOf(e, Game), Quarter = NavigationMap.QuarterOf(e, Game), File = _map.FileNameOf(e),
                FileFromEntry = NavigationMap.FileNameFromEntry(_map.MapId, e, Game, _map.Files.Keys),
                InSets = new[] { NavmeshSet.N, NavmeshSet.O }.Select(set => Index(NavigationMap.EntryInSet(_map.Nva, e, set, Game))),
                ToMap = Matrix(NavigationMap.EntryToMap(e)), IsPlaced = NavigationMap.EntryPlacement(e) != null,
            }),
            State = State(),
            Connections = NavigationRemap.Connections(_map).Count(),
            CrossMap = NavigationRemap.Connections(_map).Count(c => c.IsCrossMap),
        };

        private static string Tree(IHavokNavMeshEdit mesh)
        {
            var tree = NavigationTree.Build(mesh);
            var hash = new Hash().Add(new Vector3(tree.DomainMin.X, tree.DomainMin.Y, tree.DomainMin.Z)).Add(new Vector3(tree.DomainMax.X, tree.DomainMax.Y, tree.DomainMax.Z))
                .Add(BitConverter.SingleToInt32Bits(tree.DomainMin.W)).Add(BitConverter.SingleToInt32Bits(tree.DomainMax.W));
            foreach (var n in tree.Nodes)
                hash.Add([n.X, n.Y, n.Z, n.HiData]).Add(n.LoData);
            return hash.ToString();
        }

        private static int[] Matrix(Matrix4x4 m) =>
            [.. Enumerable.Range(0, 16).Select(i => BitConverter.SingleToInt32Bits(m[i / 4, i % 4]))];

        private int Index(NVA.Navmesh entry) => entry == null ? -1 : List.FindIndex(e => ReferenceEquals(e, entry));

        private string State()
        {
            var hash = new Hash().Add(_map.Nva.Write(DCX.Type.None));
            foreach (var nvc in _map.Nvcs)
                hash.Add(nvc.Nvc.Write(DCX.Type.None));
            return hash.ToString();
        }

        private void Done(string op, object args, object result, string error = null, IEnumerable<NavFileChange> files = null) => Line(new
        {
            Op = op, Args = args, Result = result, Error = error, State = State(),
            Files = files?.Select(f => new { f.Name, Before = Of(f.Before), After = Of(f.After) }).ToList(),
        });

        private static string Of(HavokDocument document) => document == null ? null : Hash.Of(HavokFile.Write(document));

        /// <summary>As the tool does: the map is made again around its new files.</summary>
        private void Apply(IReadOnlyList<NavFileChange> changes)
        {
            var files = _map.Files.ToDictionary();
            foreach (var change in changes)
            {
                if (change.After == null)
                    files.Remove(change.Name);
                else
                    files[change.Name] = NavigationReader.FromDocument(change.Name, change.After);
            }
            _map = new NavigationMap(_map.MapId, _map.Nva, files, _map.Nvcs, Game);
        }

        private object Gates(NavGateEditResult r) => new { r.Added, r.Removed, Touched = r.Touched.Select(Index).Order() };

        private object Model(NavmeshModel m) => new { Id = m.ModelID, N = Index(m.NEntry), O = Index(m.OEntry), Quarters = m.Quarters.Select(q => Index(q.Entry)), m.IsPlaceholder };

        private object Edit(NavModelEditResult r) => new { Nvcs = r.Changes.NvcsChanged.Select(n => _map.Nvcs.ToList().IndexOf(n)).Order(), Added = r.Added is { } a ? new[] { Index(a.N), Index(a.O) } : null };

        /// <summary>An overlay in the order it was drawn.</summary>
        private static object Overlay(NavOverlay overlay) => new
        {
            overlay.UserEdgesWithoutTarget,
            Batches = overlay.Batches.Values.Select(b =>
            {
                var hash = new Hash();
                b.Lines.ForEach(l => hash.Add(l.A).Add(l.B));
                b.Triangles.ForEach(t => hash.Add(t.A).Add(t.B).Add(t.C));
                return new { Layer = (int)b.Layer, b.Key, Lines = b.Lines.Count, Triangles = b.Triangles.Count, b.FaceCount, Hash = hash.ToString() };
            }),
        };

        private Matrix4x4 World()
        {
            var world = Matrix4x4.CreateRotationY(Between(-3, 3)) * Matrix4x4.CreateTranslation(Point());
            return Sometimes(0.3) ? Matrix4x4.Identity : world;
        }

        private void Step(int kind)
        {
            Func<NVA.Navmesh, Matrix4x4> toMap = NavigationMap.EntryToMap;
            var withGates = List.Where(e => e.GateNodes.Count > 0).ToList();
            var filled = List.Where(e => e.FaceCount > 0).ToList();
            var set = Game.HasOSet && Sometimes(0.5) ? NavmeshSet.O : NavmeshSet.N;

            switch (kind)
            {
                case 0:
                    Done("Status", null, List.Select(e => new
                    {
                        Gates = e.GateNodes.Select((_, g) => (int)NavGates.Status(_map, e, g)),
                        Partners = e.GateNodes.Select((_, g) => NavGates.Partner(_map, e, g) is { } p ? new[] { Index(p.Entry), p.Gate } : null),
                        Neighbours = NavGates.Neighbours(_map, e).Select(Index),
                    }));
                    break;
                case 1:
                case 2:
                {
                    var owners = Sometimes(0.3) ? List.ToList() : filled.Where(_ => Sometimes(0.4)).ToList();
                    float join = Of([0.01f, 1, 3, NavGates.DefaultRunJoin]);
                    var args = new { Owners = owners.Select(Index).ToList(), Join = join };
                    Done("Rebuild", args, Gates(NavGates.Rebuild(_map, owners, toMap, join)));
                    break;
                }
                case 3:
                {
                    var pairs = Enumerable.Range(0, _random.Next(1, 5)).Select(_ => (Of(List), Of(List))).ToList();
                    var args = new { Pairs = pairs.Select(p => new[] { Index(p.Item1), Index(p.Item2) }).ToList() };
                    Done("RebuildPairs", args, Gates(NavGates.RebuildPairs(_map, pairs, toMap)));
                    break;
                }
                case 4:
                case 5:
                case 6:
                {
                    var owner = Of(filled);
                    var neighbours = NavGates.Neighbours(_map, owner);
                    var target = neighbours.Count > 0 && Sometimes(0.9) ? Of(neighbours) : Of(List);
                    Vector3? near = Sometimes(0.7) ? Point() : null;
                    // Where no edge of a connection exists, C# puts the gate at the origin
                    if (near == null && neighbours.Contains(target) && NavGates.Sites(_map, owner, target, toMap, NavGates.DefaultRunJoin).Count == 0)
                        break;
                    var args = new { Owner = Index(owner), Target = Index(target), Near = near == null ? null : new[] { near.Value.X, near.Value.Y, near.Value.Z } };
                    var result = NavGates.Add(_map, owner, target, near, toMap);
                    Done("AddGate", args, Gates(result), result.Error);
                    break;
                }
                case 7:
                case 8 when withGates.Count > 0:
                {
                    if (withGates.Count == 0) break;
                    var owner = Of(withGates);
                    var args = new { Owner = Index(owner), Gate = _random.Next(owner.GateNodes.Count + 1) };
                    Done("RemoveGate", args, Gates(NavGates.Remove(_map, owner, args.Gate)));
                    break;
                }
                case 9 when withGates.Count > 0:
                case 10 when withGates.Count > 0:
                {
                    var owner = Of(withGates);
                    var to = Point();
                    var args = new { Owner = Index(owner), Gate = _random.Next(owner.GateNodes.Count), To = new[] { to.X, to.Y, to.Z } };
                    if (kind == 9)
                    {
                        var result = NavGates.Move(_map, owner, args.Gate, to, toMap);
                        Done("MoveGate", args, Gates(result), result.Error);
                    }
                    else
                    {
                        var point = NavGates.DragTo(_map, owner, args.Gate, to, toMap);
                        Done("DragGate", args, point is { } p ? Bits(p) : null);
                    }
                    break;
                }
                case 11 when withGates.Count > 0:
                {
                    var owner = Of(withGates);
                    int count = owner.GateNodes.Count;
                    var args = new { Owner = Index(owner), A = _random.Next(count + 1), B = _random.Next(count + 1), Cost = _random.Next(-1, 9000) };
                    NavGates.SetCost(owner, args.A, args.B, (short)args.Cost, Game);
                    Done("SetCost", args, null);
                    break;
                }
                case 12:
                {
                    var owner = Of(List);
                    NavGates.RecomputeCosts(_map, owner, toMap);
                    Done("RecomputeCosts", new { Owner = Index(owner) }, null);
                    break;
                }
                case 13:
                {
                    int from = Of([-5, 0, 1000, 443600]);
                    Done("Models", new { From = from }, new
                    {
                        All = _map.Models.Select(Model), Removable = NavModelEdit.Removable(_map).Select(m => Index(m.NEntry)), Free = NavModelEdit.FreeSlots(_map).Select(m => Index(m.NEntry)),
                        CanAdd = NavModelEdit.CanAdd(_map), NextId = NavModelEdit.NextFreeModelId(_map, from),
                    });
                    break;
                }
                case 14:
                {
                    var model = Of(_map.Models);
                    int entry = Index(model.NEntry);
                    var result = NavModelEdit.Remove(_map, model);
                    Done("RemoveModel", new { Model = entry }, Edit(result), result.Error, result.Files);
                    Apply(result.Files);
                    break;
                }
                case 15:
                case 16:
                {
                    var source = Of(_map.Models);
                    var free = NavModelEdit.FreeSlots(_map).ToList();
                    var slot = free.Count > 0 && Sometimes(0.8) ? Of(free) : Of(_map.Models);
                    var offset = Sometimes(0.2) ? Vector3.Zero : Point();
                    var args = new { Source = Index(source.NEntry), Slot = Index(slot.NEntry), Offset = new[] { offset.X, offset.Y, offset.Z } };
                    var result = NavModelEdit.Duplicate(_map, source, slot, offset);
                    Done("Duplicate", args, Edit(result), result.Error, result.Files);
                    Apply(result.Files);
                    break;
                }
                case 17:
                case 18:
                {
                    var target = Of(_map.Models);
                    var (n, o) = (Of(_map.Files.Values.ToList()), Of(_map.Files.Values.ToList()));
                    int? id = Sometimes(0.5) ? Of([target.ModelID, Of(List).ModelID, 555_000 + _random.Next(100)]) : null;
                    bool hasO = Sometimes(0.8);
                    if (kind == 17)
                    {
                        var args = new { Target = Index(target.NEntry), N = n.Name, O = hasO ? o.Name : null, ModelId = id };
                        var result = NavModelEdit.Generate(_map, target, n.Document, hasO ? o.Document : null, id);
                        Done("Generate", args, Edit(result), result.Error, result.Files);
                        Apply(result.Files);
                    }
                    else
                    {
                        var placedAs = Sometimes(0.5) ? Of(List) : null;
                        var args = new { ModelId = id ?? NavModelEdit.NextFreeModelId(_map, 2000), N = n.Name, O = hasO ? o.Name : null, PlacedAs = placedAs == null ? (int?)null : Index(placedAs) };
                        var result = NavModelEdit.Add(_map, args.ModelId, n.Document, hasO ? o.Document : null, placedAs);
                        Done("AddModel", args, Edit(result), result.Error, result.Files);
                        Apply(result.Files);
                    }
                    break;
                }
                case 19:
                {
                    var file = Of(_map.Files.Values.ToList());
                    if (Sometimes(0.6))
                    {
                        var (from, to) = (Point(), Point());
                        var args = new { File = file.Name, Face = _random.Next(file.FaceCount + 1), From = new[] { from.X, from.Y, from.Z }, To = new[] { to.X, to.Y, to.Z }, BothWays = Sometimes(0.5) };
                        var result = NavSetups.Add(file, NavSetups.Make(file.Mesh, args.Face, from, to, args.BothWays, Game));
                        Done("AddSetup", args, null, result.Error, result.File == null ? null : [result.File]);
                        if (result.File != null) Apply([result.File]);
                    }
                    else
                    {
                        file = _map.Files.Values.FirstOrDefault(f => NavSetups.Of(f.Document) != null) ?? file;
                        var args = new { File = file.Name, Index = _random.Next(3) };
                        var result = NavSetups.Remove(file, args.Index);
                        Done("RemoveSetup", args, null, result.Error, result.File == null ? null : [result.File]);
                        if (result.File != null) Apply([result.File]);
                    }
                    break;
                }
                case 20:
                {
                    // Faces and edges from two of each on move down, and one of each goes
                    var entry = Of(filled);
                    int face = _random.Next(20), edge = _random.Next(60);
                    var r = NavigationRemap.RemapNavmesh(_map, entry.NameID, f => f == face ? -1 : f > face ? f - 1 : f, e => e == edge ? -1 : e > edge ? e - 1 : e);
                    Done("Remap", new { Entry = Index(entry), Face = face, Edge = edge },
                        new { r.Changed, r.Dropped, r.NvaChanged, Nvcs = r.NvcsChanged.Select(n => _map.Nvcs.ToList().IndexOf(n)).Order() });
                    break;
                }
                case 21:
                {
                    var world = World();
                    var layers = Enum.GetValues<NavOverlayLayer>().Where(_ => Sometimes(0.8)).ToHashSet();
                    int? only = Sometimes(0.3) ? Index(Of(List)) : null;
                    var overlay = NavigationOverlayBuilder.Build(_map, set, e => toMap(e) * world, world, layers, only is int i ? e => Index(e) == i : null);
                    Done("Overlay", new { Set = set, World = Matrix(world), Layers = layers.Select(l => (int)l).Order(), Only = only }, Overlay(overlay));
                    break;
                }
                case 22:
                {
                    var world = World();
                    var (from, to) = (Point() + new Vector3(0, 20, 0), Point());
                    var direction = Sometimes(0.5) ? to - from : new Vector3(0, -1, 0);
                    if (Sometimes(0.2))
                        direction = -direction;
                    var hit = NavigationOverlayBuilder.Pick(_map, set, Vector3.Transform(from, world), Vector3.TransformNormal(direction, world), e => toMap(e) * world);
                    var gate = NavigationOverlayBuilder.PickGate(_map, set, Vector3.Transform(from, world), Vector3.TransformNormal(direction, world), world);
                    Done("Pick", new { Set = set, World = Matrix(world), From = Bits(Vector3.Transform(from, world)), Direction = Bits(Vector3.TransformNormal(direction, world)) }, new
                    {
                        Face = hit == null ? null : new { Entry = Index(hit.Entry), hit.Face, Distance = BitConverter.SingleToInt32Bits(hit.Distance), Point = Bits(hit.Point) },
                        Gate = gate is { } g ? new[] { Index(g.Entry), g.Gate } : null,
                        Highlight = hit == null ? null : Overlay(NavigationOverlayBuilder.Highlight(_map, set, hit, toMap(hit.Entry) * world)),
                    });
                    break;
                }
                case 23 when withGates.Count > 0:
                {
                    var world = World();
                    var owner = Of(withGates);
                    var args = new { Owner = Index(owner), Gate = _random.Next(-1, owner.GateNodes.Count + 1), World = Matrix(world), Costs = Sometimes(0.7) };
                    Done("HighlightGates", args, Overlay(NavigationOverlayBuilder.GateHighlight(_map, owner, args.Gate, world, args.Costs)));
                    break;
                }
            }
        }
    }
}
