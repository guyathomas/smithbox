using System.Buffers.Binary;
using System.Collections;
using System.Numerics;
using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using SoulsFormats;
using NVAVersion = SoulsFormats.NVA.NVAVersion;
using NGPVersion = SoulsFormats.NGP.NGPVersion;

namespace Smithbox.Parity;

/// <summary>
/// Navmesh placements, connections and graphs.
///
/// Each file fixture is a .bin with a .json of what C# reads from it. When C# writes something else than it read, that
/// is a .written; when it can't read or write the file, the JSON says so.
/// </summary>
public sealed class NavFixtures : IFixtureGenerator
{
    public string Crate => "sb-nav";

    private const BindingFlags Hidden = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;

    private static readonly FieldInfo EmptyGateNodeIndex = typeof(NVA.Navmesh).GetField("EmptyGateNodeIndex", Hidden);

    private static readonly JsonSerializerOptions Options = new()
    {
        NumberHandling = JsonNumberHandling.AllowNamedFloatingPointLiterals,
        IncludeFields = true,
        Converters =
        {
            new Sections(), new Values<NVA.Navmesh>(Navmesh), new Values<NVM.TriangleFlags>(f => (ushort)f),
            new Values<byte[]>(b => b.Select(v => (int)v)), new JsonStringEnumConverter()
        }
    };

    private Fixtures _fixtures;
    private Random _random;

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        _random = new Random(20005);

        NvaFiles();
        NvaRepairs();
        NvcFiles();
        NvmFiles();
        McpFiles();
        McgFiles();
        NgpFiles();
        Damaged();
        Changed();
        Matches();
    }

    #region Helpers

    private sealed class Values<T>(Func<T, object> convert) : JsonConverter<T>
    {
        public override T Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options) =>
            throw new NotSupportedException();

        public override void Write(Utf8JsonWriter writer, T value, JsonSerializerOptions options) =>
            JsonSerializer.Serialize(writer, convert(value), options);
    }

    /// <summary>The sections of an NVA are lists with a version, which would be left out.</summary>
    private sealed class Sections : JsonConverterFactory
    {
        public override bool CanConvert(Type type) =>
            type.BaseType is { IsGenericType: true } t && t.GetGenericTypeDefinition() == typeof(NVA.Section<>);

        public override JsonConverter CreateConverter(Type type, JsonSerializerOptions options) =>
            (JsonConverter)Activator.CreateInstance(typeof(Values<>).MakeGenericType(type), (Func<object, object>)(section =>
                new { Version = type.GetProperty("Version").GetValue(section), Entries = ((IEnumerable)section).Cast<object>() }));
    }

    /// <summary>With the private index.</summary>
    private static object Navmesh(NVA.Navmesh navmesh)
    {
        var values = typeof(NVA.Navmesh).GetProperties().ToDictionary(p => p.Name, p => p.GetValue(navmesh));
        values.Add(EmptyGateNodeIndex.Name, EmptyGateNodeIndex.GetValue(navmesh));
        return values;
    }

    private void Json(string name, object value) =>
        _fixtures.Bytes(name, JsonSerializer.SerializeToUtf8Bytes(value, Options));

    private void File<T>(string name, T file) where T : SoulsFile<T>, new() => File<T>(name, file.Write(), file);

    /// <summary>The file it was written from only serves if C# can't read it again.</summary>
    private void File<T>(string name, byte[] data, T source = null) where T : SoulsFile<T>, new()
    {
        bool matches;
        try
        {
            matches = SoulsFile<T>.Is(data);
        }
        catch (NotImplementedException)
        {
            matches = false;
        }

        T file = null;
        try
        {
            file = SoulsFile<T>.Read(data);
        }
        catch (InvalidDataException) when (source != null)
        {
        }
        var value = JsonSerializer.SerializeToElement(file ?? source, Options);

        byte[] written = null;
        try
        {
            written = (file ?? source).Write();
        }
        catch (ArgumentNullException)
        {
        }

        _fixtures.Bytes(name + ".bin", data);
        if (written != null && !written.AsSpan().SequenceEqual(data))
            _fixtures.Bytes(name + ".written", written);
        else // One from an earlier run would be taken for what C# writes now
            System.IO.File.Delete(Path.Join(_fixtures.Directory, name + ".written"));
        Json(name + ".json", new { matches, canRead = file != null, canWrite = written != null, value });
    }

    private float Float() => (float)(_random.NextDouble() * 4 - 2);
    private Vector3 Vec3() => new(Float(), Float(), Float());
    private Vector4 Vec4() => new(Float(), Float(), Float(), Float());
    private short Short() => (short)_random.Next(-32768, 32768);
    private ushort UShort() => (ushort)_random.Next(65536);
    private int Int() => _random.Next(int.MinValue, int.MaxValue);
    private uint UInt() => (uint)Int();
    private List<T> List<T>(int count, Func<T> make) => Enumerable.Range(0, count).Select(_ => make()).ToList();

    private T Fill<T>(T section, params object[] entries) where T : IList
    {
        foreach (var entry in entries)
            section.Add(entry);
        return section;
    }

    private static void Put(byte[] data, int offset, int value, bool bigEndian = false)
    {
        if (bigEndian)
            BinaryPrimitives.WriteInt32BigEndian(data.AsSpan(offset), value);
        else
            BinaryPrimitives.WriteInt32LittleEndian(data.AsSpan(offset), value);
    }

    private static int Get(byte[] data, int offset, bool bigEndian = false) =>
        bigEndian
            ? BinaryPrimitives.ReadInt32BigEndian(data.AsSpan(offset))
            : BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(offset));

    #endregion

    #region NVA

    private void NvaFiles()
    {
        foreach (var version in Enum.GetValues<NVAVersion>())
        {
            foreach (var section in new[] { 2, 3, 4 })
                File($"nva/{version}_{section}", FullNva(version, section));

            // Every section without entries
            var empty = FullNva(version, 4);
            foreach (var property in typeof(NVA).GetProperties())
                (property.GetValue(empty) as IList)?.Clear();
            File($"nva/{version}_empty", empty);

            File($"nva/{version}_no_sections", NoSections(version));
        }
        File("nva/default", new NVA());

        // The sections that the games have
        var game = FullNva(NVAVersion.DarkSouls3, 2);
        game.Entries14 = null;
        game.Entries13 = null;
        game.Entries11 = null;
        game.HasSection12 = false;
        File("nva/ds3", game);
        game = FullNva(NVAVersion.EldenRing, 4);
        game.Entries14 = null;
        File("nva/er", game);
        game = FullNva(NVAVersion.ArmoredCore6, 3);
        game.Entries14 = null;
        game.Entries13 = null;
        game.HasSection12 = false;
        File("nva/ac6", game);
    }

    private static NVA NoSections(NVAVersion version)
    {
        var nva = new NVA { Version = version, HasSection12 = false };
        foreach (var property in typeof(NVA).GetProperties())
        {
            if (property.PropertyType.IsAssignableTo(typeof(IList)))
                property.SetValue(nva, null);
        }
        return nva;
    }

    private NVA FullNva(NVAVersion version, int navmeshVersion)
    {
        bool duskbloods = version == NVAVersion.Duskbloods;
        bool old = navmeshVersion < 4 && version is NVAVersion.OldBloodborne or NVAVersion.DarkSouls3;
        bool hasCosts = duskbloods || version == NVAVersion.Sekiro;

        NVA.GateNode GateNode(int costs) => new()
        {
            Position = Vec3(), ConnectedNavmeshIndex = Short(), NodeSubID = Short(), Unk14 = Int(),
            Unk18 = _random.NextInt64(), NeighbourGateNodeCosts = List(costs, Short)
        };
        NVA.Navmesh Navmesh(int connected, params int[] costs) => new()
        {
            Position = Vec3(), PositionW = Float(), Rotation = Vec3(), RotationW = Float(), Scale = Vec3(),
            ScaleW = Float(), NameID = Int(), ModelID = Int(), FaceDataIndex = Int(), Unk3C = Int(), FaceCount = Int(),
            Unk4C = Int(), Unk44 = Float(), Unk50 = Int(), Unk54 = Int(), Unk58 = Int(), Unk5C = Int(),
            ConnectedNavmeshes = List(connected, Int), GateNodes = costs.Select(GateNode).ToList()
        };
        NVA.Connector Connector(int navMeshConnections, int graphConnections) => new()
        {
            MainNameID = Int(), TargetNameID = Int(), Unk14 = Int(), Unk1C = Int(),
            NavMeshConnections = List(navMeshConnections, NavMeshConnection),
            GraphConnections = List(graphConnections, GraphConnection)
        };
        NVA.NodeBank NodeBank(int faces) => new()
        {
            BankID = Int(), EntityID = Int(), Unk0C = Int(),
            Faces = List(faces, () => new NVA.NodeBankFace { FaceIndex = Int(), CollisionID = Int() })
        };
        NVA.PointList PointList(int section, int points) => new()
        {
            Header = List(section == 13 ? 9 : 5, Int).ToArray(), Points = List(points, Vec4)
        };

        var kept = Navmesh(1);
        EmptyGateNodeIndex.SetValue(kept, (short?)-7);
        var filled = Navmesh(0, 2);
        EmptyGateNodeIndex.SetValue(filled, (short?)11);

        var nva = NoSections(version);
        nva.Navmeshes = Fill(new NVA.NavmeshSection(navmeshVersion),
            Navmesh(3, 1, hasCosts ? 21 : 16, 0), Navmesh(0), kept, filled, Navmesh(old || hasCosts ? 16 : 12, 3),
            Navmesh(hasCosts ? 40 : 7), new NVA.Navmesh());
        nva.FaceDatas = Fill(new NVA.FaceDataSection(),
            List(3, () => (object)new NVA.FaceData { Unk00 = Int(), Unk04 = Int() }).ToArray());
        nva.NodeBanks = Fill(new NVA.NodeBankSection(), NodeBank(0), NodeBank(3), NodeBank(64));
        nva.Entries3 = Fill(new NVA.Section3(), new NVA.Entry3 { Vectors = List(8, Vec4).ToArray() }, new NVA.Entry3());
        nva.Connectors = Fill(new NVA.ConnectorSection(), Connector(2, 1), Connector(0, 0), Connector(1, 2), Connector(3, 0));
        nva.LevelConnectors = Fill(new NVA.LevelConnectorSection(),
            List(2, () => (object)new NVA.LevelConnector
            {
                Position = Vec3(), PositionW = Float(), NavmeshID = Int(), Unk14 = Int(), Unk18 = Int(), Unk1C = Int()
            }).ToArray());
        nva.Entries9 = Fill(new NVA.Section9(),
            new NVA.Entry9 { Unk00 = Int(), Unk04 = Int(), Unk08 = Int(), Unk0C = Int() }, new NVA.Entry9());
        nva.Entries10 = Fill(new NVA.Section10(),
            new NVA.Entry10 { Unk00 = Vec4(), Unk10 = Int(), Unk14 = Int(), Unk18 = Int(), Unk1C = Int() },
            new NVA.Entry10());
        nva.Entries14 = Fill(new NVA.Section14(),
            new NVA.Entry14
            {
                Position = Vec3(), Unk0C = Float(), Unk10 = Float(), Unk14 = Int(), Unk18 = Int(), Unk1C = Int()
            },
            new NVA.Entry14());
        if (duskbloods)
        {
            nva.PointLists11 = Fill(new NVA.PointListSection(11), PointList(11, 3), PointList(11, 0), PointList(11, 1));
            nva.PointLists12 = Fill(new NVA.PointListSection(12), PointList(12, 2));
            nva.PointLists13 = Fill(new NVA.PointListSection(13), PointList(13, 0), PointList(13, 4), PointList(13, 1));
            return nva;
        }
        nva.Entries11 = Fill(new NVA.Section11(),
            new NVA.Entry11 { Unk00 = Int(), Unk04 = Int(), Unk08 = Int(), Unk0C = Int() }, new NVA.Entry11());
        nva.HasSection12 = true;
        nva.Section12Version = navmeshVersion;
        nva.Entries13 = Fill(new NVA.Section13(),
            new NVA.Entry13 { Vectors = List(6, Vec4).ToArray(), Ints = List(8, Int).ToArray() }, new NVA.Entry13());
        return nva;
    }

    private NVA.NavMeshConnection NavMeshConnection() => new()
    {
        FaceIndex = Int(), EdgeIndex = Int(), OppositeFaceIndex = Int(), OppositeEdgeIndex = Int()
    };

    private NVA.GraphConnection GraphConnection() => new() { NodeIndex = Int(), OppositeNodeIndex = Int() };

    /// <summary>Sections of an NVA or NVC, with their headers.</summary>
    private static List<(int Index, byte[] Data)> SplitSections(byte[] file)
    {
        var sections = new List<(int, byte[])>();
        for (int at = 0x10; at < file.Length;)
        {
            int end = at + 0x10 + Get(file, at + 8);
            sections.Add((Get(file, at), file[at..end]));
            at = end;
        }
        return sections;
    }

    private static byte[] JoinSections(byte[] file, IEnumerable<(int, byte[] Data)> sections)
    {
        var all = sections.ToList();
        var data = file[..0x10].Concat(all.SelectMany(s => s.Data)).ToArray();
        Put(data, 0xC, all.Count);
        return data;
    }

    /// <summary>Files that C# reads but writes differently.</summary>
    private void NvaRepairs()
    {
        var ds3 = FullNva(NVAVersion.DarkSouls3, 2).Write();
        var sections = SplitSections(ds3);
        byte[] With(int index, Action<byte[]> change)
        {
            var copy = SplitSections(ds3);
            change(copy.First(s => s.Index == index).Data);
            return JoinSections(ds3, copy);
        }

        File<NVA>("nva/reversed", JoinSections(ds3, sections.AsEnumerable().Reverse()));
        // The last counts, of the same length so that no offset changes
        var other = SplitSections(FullNva(NVAVersion.DarkSouls3, 2).Write());
        File<NVA>("nva/twice", JoinSections(ds3, sections.Concat(other)));
        File<NVA>("nva/no_gate_nodes", JoinSections(ds3, sections.Where(s => s.Index != 8)));
        File<NVA>("nva/no_navmeshes", JoinSections(ds3, sections.Where(s => s.Index != 0)));
        File<NVA>("nva/no_connectors", JoinSections(ds3, sections.Where(s => s.Index != 4)));
        // Not a list for every connector, and more than one use of a gate node and a connection
        File<NVA>("nva/shared", With(0, data => Put(data, 0x10 + 0x48, 3 << 16 | 1)));
        File<NVA>("nva/shared_connections", With(4, data => Put(data, 0x10 + 0x10, 2)));
        File<NVA>("nva/section12_data", JoinSections(ds3, sections.Select(s =>
        {
            if (s.Index != 12)
                return s;
            var data = s.Data.Concat(new byte[0x20]).ToArray();
            Put(data, 8, 0x20);
            Put(data, 0xC, 2);
            return (12, data);
        })));

        var empty = JoinSections(ds3, sections.Where(s => s.Index is not (5 or 6)));
        File<NVA>("nva/connections_missing", empty);

        var magic = new NVA().Write();
        magic[1] = (byte)'V';
        magic[2] = (byte)'V';
        File<NVA>("nva/other_magic", magic);

        // The version is only that of the file, so the layouts of the others stay readable
        void Relabel(string name, NVAVersion from, int section, NVAVersion to)
        {
            var data = FullNva(from, section).Write();
            Put(data, 4, (int)to);
            File<NVA>(name, data);
        }
        Relabel("nva/old_with_gate_nodes", NVAVersion.DarkSouls3, 3, NVAVersion.OldBloodborne);
        var costs = FullNva(NVAVersion.Sekiro, 4);
        costs.Navmeshes.Clear();
        costs.Navmeshes.Add(new NVA.Navmesh { ConnectedNavmeshes = List(12, Int) });
        var node = new NVA.GateNode { Position = Vec3(), Unk14 = 5, NeighbourGateNodeCosts = List(9, Short) };
        costs.Navmeshes[0].GateNodes.Add(node);
        var data = costs.Write();
        // A Sekiro navmesh is as long as one of ER up to the block, which then takes in what follows
        Put(data, 4, (int)NVAVersion.EldenRing);
        File<NVA>("nva/gate_nodes_2", data);
        data = JoinSections(ds3, sections.Where(s => s.Index is not 0));
        Put(data, 4, (int)NVAVersion.Sekiro);
        File<NVA>("nva/gate_nodes_1", data);

        // Can be read as if it was one of Sekiro, which takes Unk44 for a count and Unk50 for an offset
        var plain = NoSections(NVAVersion.EldenRing);
        plain.Navmeshes = Fill(new NVA.NavmeshSection(4),
            new NVA.Navmesh { Unk44 = 0, Unk50 = 0x10, NameID = Int() }, new NVA.Navmesh { Unk44 = 0, ModelID = Int() });
        File("nva/plain_navmeshes", plain);
        // Fills up the block of connected navmeshes
        plain.Navmeshes = Fill(new NVA.NavmeshSection(4), new NVA.Navmesh { ConnectedNavmeshes = [5] });
        File("nva/new_navmesh", plain);
    }

    #endregion

    #region NVC

    private void NvcFiles()
    {
        NVC.Connector Connector(int navMeshConnections, int graphConnections) => new()
        {
            MainNameID = Int(), TargetNameID = Int(), Unk14 = Int(), Unk1C = Int(),
            NavMeshConnections = List(navMeshConnections, NavMeshConnection),
            GraphConnections = List(graphConnections, GraphConnection)
        };
        for (int version = 1; version <= 3; version++)
        {
            File($"nvc/{version}", new NVC
            {
                Version = version, MapUID = UInt(), OppositeMapUID = UInt(),
                Connectors = [Connector(3, 0), Connector(0, version), Connector(2, 1), new()]
            });
        }
        File("nvc/empty", new NVC());

        var file = new NVC { Connectors = [Connector(3, 2), Connector(0, 1), Connector(2, 1)] }.Write();
        var sections = SplitSections(file);
        File<NVC>("nvc/reversed", JoinSections(file, sections.AsEnumerable().Reverse()));
        // Adds to the first ones, unlike in an NVA
        File<NVC>("nvc/twice", JoinSections(file, sections.Concat(sections)));
        File<NVC>("nvc/no_sections", JoinSections(file, []));
        Put(sections[1].Data, 0x10 + 0x10, 2);
        File<NVC>("nvc/shared", JoinSections(file, sections));
    }

    #endregion

    #region NVM

    private void NvmFiles()
    {
        NVM.Box Box(int triangles, params NVM.Box[] children) => new()
        {
            MinValueCorner = Vec3(), MaxValueCorner = Vec3(), TriangleIndices = List(triangles, Int),
            ChildBox1 = children.ElementAtOrDefault(0), ChildBox2 = children.ElementAtOrDefault(1),
            ChildBox3 = children.ElementAtOrDefault(2), ChildBox4 = children.ElementAtOrDefault(3)
        };
        NVM.Triangle Triangle(int obstacles, NVM.TriangleFlags flags) => new()
        {
            VertexIndex1 = Int(), VertexIndex2 = Int(), VertexIndex3 = Int(), EdgeIndex1 = Int(), EdgeIndex2 = Int(),
            EdgeIndex3 = Int(), ObstacleCount = obstacles, Flags = flags
        };
        NVM.Entity Entity(int triangles) => new() { EntityID = Int(), TriangleIndices = List(triangles, Int) };

        foreach (var bigEndian in new[] { false, true })
        {
            var order = bigEndian ? "be" : "le";
            var triangles = Enum.GetValues<NVM.TriangleFlags>().Select((flag, i) => Triangle(i, flag)).ToList();
            triangles.Add(Triangle(0x3FFF, (NVM.TriangleFlags)0xFFFF));
            // Doesn't fit, and becomes a flag
            triangles.Add(Triangle(0x4005, NVM.TriangleFlags.DISABLE));
            var full = new NVM
            {
                BigEndian = bigEndian, Vertices = List(5, Vec3), Triangles = triangles,
                RootBox = Box(2,
                    Box(0, Box(3), Box(1), Box(2), Box(0)), null, Box(0, null, null, null, Box(4)), Box(1)),
                Entities = [Entity(3), Entity(0), Entity(1)]
            };
            File($"nvm/{order}", full);
            full.TrailingData = [1, 2, 3, 4, 5];
            File($"nvm/{order}_trailing", full);
            full.Entities = [];
            File($"nvm/{order}_no_entities", full);

            var empty = new NVM { BigEndian = bigEndian, Vertices = [], Triangles = [], RootBox = Box(0), Entities = [] };
            File($"nvm/{order}_empty", empty);
            // An offset for no triangles, which says nothing about how far the file goes
            var data = empty.Write();
            Put(data, 0x80 + 0x1C, 0x7000, bigEndian);
            File<NVM>($"nvm/{order}_unused_offset", data);
            // Both children are the same box
            data = new NVM { BigEndian = bigEndian, Vertices = [], Triangles = [], RootBox = Box(1, Box(1)), Entities = [] }.Write();
            int root = Get(data, 0x14, bigEndian);
            Put(data, root + 0x24, Get(data, root + 0x20, bigEndian), bigEndian);
            File<NVM>($"nvm/{order}_shared", data);

            // The box in the zeroes of the header, so that the vertices are last
            data = new NVM { BigEndian = bigEndian, Vertices = List(2, Vec3), Triangles = [], RootBox = Box(0), Entities = [] }.Write();
            Put(data, 0x14, 0x40, bigEndian);
            File<NVM>($"nvm/{order}_vertices_last", data[..^0x40]);
            // A list of triangles after everything else, but for some stale data
            foreach (var (name, boxList, entityList) in
                     new[] { ("box_list_last", 0xD4, 0xD0), ("entity_list_last", 0xD0, 0xD4) })
            {
                data = new byte[0xDE];
                foreach (var (offset, value) in new[]
                         {
                             (0, 1), (0x8, 0x80), (0x10, 0x80), (0x14, 0x80), (0x1C, 1), (0x20, 0xC0), (0x8C, 1), (0x9C, boxList),
                             (0xC0, 77), (0xC4, entityList), (0xC8, 1), (0xD0, 5), (0xD4, 6), (0xD8, 7)
                         })
                    Put(data, offset, value, bigEndian);
                File<NVM>($"nvm/{order}_{name}", data);
            }
        }
    }

    #endregion

    #region MCP and MCG

    private void McpFiles()
    {
        MCP.Room Room(params int[] rooms) => new()
        {
            MapID = UInt(), LocalIndex = Int(), BoundingBoxMin = Vec3(), BoundingBoxMax = Vec3(),
            ConnectedRoomIndices = [.. rooms]
        };
        foreach (var bigEndian in new[] { false, true })
        {
            var order = bigEndian ? "be" : "le";
            var full = new MCP { BigEndian = bigEndian, Unk04 = Int(), Rooms = [Room(1, 2), Room(0), Room(), Room(3, 0, 1)] };
            File($"mcp/{order}", full);
            full.TrailingData = [9, 8, 7];
            File($"mcp/{order}_trailing", full);
            File($"mcp/{order}_empty", new MCP { BigEndian = bigEndian });
            // Rooms before their lists, and an unused offset beyond the file
            var data = new BinaryWriterEx(bigEndian);
            data.WriteInt32s([2, 7, 2, 0x10]);
            data.WriteInt32s([1, 2, 1, 0x60, 0, 0, 0, 0, 0, 0]);
            data.WriteInt32s([3, 4, 0, 0x7000, 0, 0, 0, 0, 0, 0]);
            data.WriteInt32s([1, 5]);
            File<MCP>($"mcp/{order}_rooms_first", data.FinishBytes());
            data = new BinaryWriterEx(bigEndian);
            data.WriteInt32s([2, 7, 0, 0, 5, 6]);
            File<MCP>($"mcp/{order}_no_offset", data.FinishBytes());
        }
    }

    private void McgFiles()
    {
        MCG.Node Node(int[] nodes, int[] edges) => new()
        {
            Position = Vec3(), ConnectedNodeIndices = [.. nodes], ConnectedEdgeIndices = [.. edges], Unk18 = Int(), Unk1C = Int()
        };
        MCG.Edge Edge(int a, int countA, int b, int countB) => new()
        {
            NodeIndexA = a, UnkIndicesA = List(countA, Int), NodeIndexB = b, UnkIndicesB = List(countB, Int),
            MCPRoomIndex = Int(), MapID = UInt(), Unk20 = Float()
        };
        foreach (var bigEndian in new[] { false, true })
        {
            var order = bigEndian ? "be" : "le";
            var full = new MCG
            {
                BigEndian = bigEndian, Unk04 = Int(), Unk18 = Int(), Unk1C = Int(),
                Nodes = [Node([1, 2], [0, 1]), Node([0], [0]), Node([0], [1]), Node([], []), new()],
                Edges = [Edge(0, 2, 1, 0), Edge(2, 0, 0, 3), Edge(3, 0, 3, 0)]
            };
            File($"mcg/{order}", full);
            full.TrailingData = [9, 8, 7, 6, 5];
            File($"mcg/{order}_trailing", full);
            File($"mcg/{order}_empty", new MCG { BigEndian = bigEndian });
            File($"mcg/{order}_only_nodes", new MCG { BigEndian = bigEndian, Nodes = [new()] });
            // An unused offset, which hides what follows
            var data = full.Write();
            int node = Get(data, 0xC, bigEndian) + 3 * 0x20;
            Put(data, node + 0x10, data.Length - 2, bigEndian);
            File<MCG>($"mcg/{order}_unused_offset", data);

            // Tables before their lists, and without lists
            foreach (var (name, connections) in new[] { ("lists_last", 1), ("edges_last", 0) })
            {
                var tables = new BinaryWriterEx(bigEndian);
                tables.WriteInt32s([1, 2, 1, 0x20, 1, 0x40, 3, 4]);
                tables.WriteInt32s([connections, 0, 0, 0, connections * 0x64, connections * 0x68, 5, 6]);
                tables.WriteInt32s([0, 0, 0, 0, 0, 0, 7, 8, 0]);
                tables.WriteInt32s([0, 0, 9]);
                File<MCG>($"mcg/{order}_{name}", tables.FinishBytes());
            }
            // Nothing but the header, and what follows it
            var header = new BinaryWriterEx(bigEndian);
            header.WriteInt32s([1, 2, 0, 0, 0, 0, 3, 4, 5, 6]);
            File<MCG>($"mcg/{order}_no_offsets", header.FinishBytes());
        }
    }

    #endregion

    #region NGP

    private void NgpFiles()
    {
        NGP.SplitNode Node(List<short> faces, NGP.SplitNode left = null, NGP.SplitNode right = null) => new()
        {
            Split = Float(), Left = left, Right = right, FaceIndices = faces
        };
        NGP.Mesh Mesh(int vertices, int faces, int edges, NGP.SplitNode root) => new()
        {
            Id = UInt(), RuntimeSlot = Int(), BoundingBoxMin = Vec3(), BoundingBoxMax = Vec3(), GateCount = Short(),
            GateStart = Short(), Vertices = List(vertices, Vec3), FaceFlags = List(faces, UInt),
            Faces = List(faces, () => new NGP.Face
            {
                V1 = Short(), V2 = Short(), V3 = Short(), HalfEdge1 = UShort(), HalfEdge2 = UShort(), HalfEdge3 = UShort()
            }),
            Edges = List(edges, () => new NGP.Edge
            {
                VertexA = Short(), VertexB = Short(), Face0Next = Short(), Face0Prev = Short(), Face1Next = Short(),
                Face1Prev = Short(), Face0 = Short(), Face1 = Short()
            }),
            SplitTreeRoot = root
        };

        // C# can't read a big-endian SOTFS file, which would have these values
        void NgpFile(string name, NGP file)
        {
            var data = file.Write();
            NGP source = null;
            if (file.BigEndian && file.Version == NGPVersion.Scholar)
            {
                file.BigEndian = false;
                source = NGP.Read(file.Write());
                source.BigEndian = true;
            }
            File(name, data, source);
        }

        foreach (var version in Enum.GetValues<NGPVersion>())
        {
            foreach (var bigEndian in new[] { false, true })
            {
                var name = $"ngp/{version}_{(bigEndian ? "be" : "le")}";
                NgpFile(name, new NGP
                {
                    BigEndian = bigEndian, Version = version, MapId = NGP.Ids.Map(12),
                    Gates = List(3, () => new NGP.Gate
                    {
                        Position = Vec3(), Id = UInt(), EdgeCount = Int(), SideAEdgeStart = Short(),
                        SideBEdgeStart = Short(), MeshAId = UInt(), MeshBId = UInt(), LinkCount = Short(), LinkStart = Short()
                    }),
                    GateLinks = List(3, () => new NGP.GateLink { EdgeRef = UInt(), TargetGate = Int(), Cost = Float() }),
                    GateEdgeRefs = List(5, UInt), MeshGateIndices = List(3, Short),
                    Meshes =
                    [
                        // Lengths that need different padding
                        Mesh(3, 1, 1, Node(List(3, Short))),
                        Mesh(4, 3, 5, Node(null,
                            Node(null, Node(List(2, Short)), Node(null, null, Node(List(1, Short)))),
                            Node(List(3, Short), Node(null)))),
                        new(), Mesh(1, 2, 0, Node([]))
                    ]
                });
                NgpFile(name + "_empty", new NGP { BigEndian = bigEndian, Version = version });
                NgpFile(name + "_default", new NGP
                {
                    BigEndian = bigEndian, Version = version, Gates = [new()], GateLinks = [new()],
                    Meshes = [new() { Vertices = [default], FaceFlags = [0], Faces = [new()], Edges = [new()] }]
                });
                // Leaves without faces don't keep where they would be
                var leaves = new NGP
                {
                    BigEndian = bigEndian, Version = version,
                    Meshes = [Mesh(0, 0, 0, Node(List(1, Short), Node([]), Node([])))]
                };
                NgpFile(name + "_empty_leaf", leaves);
            }
        }

        // One mesh and node used twice
        var shared = new NGP
        {
            Version = NGPVersion.Vanilla,
            Meshes = [Mesh(1, 1, 1, Node(null, Node([5]), Node([6]))), Mesh(1, 1, 1, Node([4]))]
        };
        var data = shared.Write();
        Put(data, 0x34, Get(data, 0x30));
        BinaryPrimitives.WriteInt16LittleEndian(data.AsSpan(Get(data, Get(data, 0x30) + 0x44) + 6), 1);
        File<NGP>("ngp/shared", data);

        var ids = new List<object>();
        for (int i = 0; i < 50; i++)
        {
            byte map = (byte)_random.Next(256);
            int a = _random.Next(128), b = _random.Next(128), index = _random.Next(i % 2 == 0 ? 0x400 : 0x8000);
            var edge = NGP.Ids.EdgeRef(map, a, index);
            ids.Add(new
            {
                map, a, b, index,
                results = new long[]
                {
                    NGP.Ids.Map(map), NGP.Ids.Mesh(map, a), edge, NGP.Ids.Gate(map, a, b, index),
                    NGP.Ids.MapOf(edge), NGP.Ids.MeshOf(edge), NGP.Ids.IndexOf(edge)
                }
            });
        }
        Json("ngp_ids.json", ids);
    }

    #endregion

    #region Changed files

    /// <summary>
    /// What C# writes after an edit, as a hash like those of the damaged files. Covers what a file of one version loses
    /// when it is saved as another, and entries that are added or removed.
    /// </summary>
    private void Changed()
    {
        var text = new StringBuilder();
        void Edit<T>(string name, params (string Name, Action<T> Apply)[] edits) where T : SoulsFile<T>, new()
        {
            text.Append($">{name}\n");
            var bytes = System.IO.File.ReadAllBytes(Path.Join(_fixtures.Directory, name + ".bin"));
            foreach (var (edit, apply) in edits)
                text.Append($"{edit} {Outcome(bytes, apply)}\n");
        }

        var versions = Enum.GetValues<NVAVersion>()
            .Select(version => (version.ToString(), (Action<NVA>)(nva => nva.Version = version))).ToArray();
        // C# can only write few of the full files as another version, as their lists are too long
        void Shorten(NVA nva)
        {
            foreach (var navmesh in nva.Navmeshes)
            {
                navmesh.ConnectedNavmeshes = navmesh.ConnectedNavmeshes.Take(12).ToList();
                foreach (var node in navmesh.GateNodes)
                    node.NeighbourGateNodeCosts = node.NeighbourGateNodeCosts.Take(16).ToList();
            }
        }
        var shortened = versions.Select(v => ("short_" + v.Item1, (Action<NVA>)Shorten + v.Item2)).ToArray();
        foreach (var name in new[] { "DarkSouls3_2", "ArmoredCore6_3", "EldenRing_4", "Sekiro_3", "Duskbloods_4" })
        {
            Edit("nva/" + name, [
                ..versions, ..shortened,
                ("clear_gate_nodes", nva => nva.Navmeshes.ForEach(navmesh => navmesh.GateNodes.Clear())),
                ("insert_navmesh", nva => nva.Navmeshes.Insert(0, new NVA.Navmesh { GateNodes = [new NVA.GateNode()] })),
                ("add_navmesh", nva => nva.Navmeshes.Add(new NVA.Navmesh())),
                ("remove_connectors", nva => nva.Connectors = null),
                ("toggle_section12", nva => nva.HasSection12 = !nva.HasSection12)
            ]);
        }
        Edit<NVC>("nvc/3", ("version_1", nvc => nvc.Version = 1), ("remove_first", nvc => nvc.Connectors.RemoveAt(0)),
            ("add", nvc => nvc.Connectors.Add(new NVC.Connector { GraphConnections = [new()] })));
        foreach (var order in new[] { "le", "be" })
        {
            Edit<NVM>($"nvm/{order}_trailing", ("byte_order", nvm => nvm.BigEndian = !nvm.BigEndian),
                ("remove_entity", nvm => nvm.Entities.RemoveAt(2)),
                ("clear_root", nvm => nvm.RootBox.TriangleIndices.Clear()));
            Edit<MCP>($"mcp/{order}_trailing", ("byte_order", mcp => mcp.BigEndian = !mcp.BigEndian),
                ("add", mcp => mcp.Rooms.Add(new MCP.Room())), ("remove_last", mcp => mcp.Rooms.RemoveAt(3)),
                ("remove_used", mcp => mcp.Rooms.RemoveRange(2, 2)));
            Edit<MCG>($"mcg/{order}_trailing", ("byte_order", mcg => mcg.BigEndian = !mcg.BigEndian),
                ("add", mcg => { mcg.Nodes.Add(new MCG.Node()); mcg.Edges.Add(new MCG.Edge()); }),
                ("remove_last", mcg => mcg.Edges.RemoveAt(2)), ("remove_used", mcg => mcg.Edges.RemoveRange(1, 2)));
        }
        foreach (var name in new[] { "ngp/Vanilla_be", "ngp/Scholar_le" })
        {
            Edit<NGP>(name, ("byte_order", ngp => ngp.BigEndian = !ngp.BigEndian),
                ("version", ngp => ngp.Version = ngp.Version == NGPVersion.Vanilla ? NGPVersion.Scholar : NGPVersion.Vanilla),
                ("add_mesh", ngp => ngp.Meshes.Add(new NGP.Mesh())),
                ("swap_children", ngp => ngp.Meshes.ForEach(mesh =>
                    (mesh.SplitTreeRoot.Left, mesh.SplitTreeRoot.Right) = (mesh.SplitTreeRoot.Right, mesh.SplitTreeRoot.Left))));
        }
        _fixtures.Bytes("changed.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    /// <summary>For the start of a file at every length, whether C# takes it for one of the format.</summary>
    private void Matches()
    {
        var text = new StringBuilder();
        void Lengths<T>(string name) where T : SoulsFile<T>, new()
        {
            var bytes = System.IO.File.ReadAllBytes(Path.Join(_fixtures.Directory, name + ".bin"));
            var results = Enumerable.Range(0, 0x14).Select(length => SoulsFile<T>.Is(bytes[..length]) ? '1' : '0');
            text.Append($"{name} {string.Concat(results)}\n");
        }
        Lengths<NVA>("nva/default");
        Lengths<NVA>("nva/ArmoredCore6NavVolume_4");
        Lengths<NVC>("nvc/empty");
        Lengths<NGP>("ngp/Scholar_le");
        _fixtures.Bytes("matches.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    #endregion

    #region Damaged files

    /// <summary>
    /// What becomes of the files after a change: a hash of what C# writes after reading them, if it can.
    /// Damage it doesn't notice has to do the same in Rust.
    /// </summary>
    private void Damaged()
    {
        // Lists get the capacity a damaged count says, which could be all the memory there is.
        // Running out counts as unreadable: such a file ends before its list does.
        AppContext.SetData("GCHeapHardLimit", 1UL << 30);
        GC.RefreshMemoryLimit();

        var text = new StringBuilder();
        void Folder<T>(string folder, Func<byte[], bool> isEndless = null) where T : SoulsFile<T>, new()
        {
            foreach (var path in System.IO.Directory.GetFiles(Path.Join(_fixtures.Directory, folder), "*.bin").Order(StringComparer.Ordinal))
            {
                var bytes = System.IO.File.ReadAllBytes(path);
                if (Outcome<T>(bytes) is "unreadable" or "unwritable")
                    continue;
                text.Append($">{folder}/{Path.GetFileNameWithoutExtension(path)}\n");
                for (int i = 0; i < 40; i++)
                {
                    // Most counts and offsets are at the start
                    int position = _random.Next(i % 2 == 0 ? Math.Min(bytes.Length, 0x100) : bytes.Length);
                    byte old = bytes[position];
                    byte value = _random.Next(6) switch
                    {
                        0 => 0,
                        1 => 1,
                        2 => 0xFF,
                        3 => (byte)(old + 4),
                        4 => (byte)(old ^ 1 << _random.Next(8)),
                        _ => (byte)_random.Next(256)
                    };
                    bytes[position] = value;
                    var cut = i % 8 == 7;
                    var damaged = cut ? bytes[..position] : bytes;
                    BinaryReaderEx.IgnoreAsserts = i % 5 == 4;
                    // C# would run out of stack, which ends the program
                    var outcome = isEndless?.Invoke(damaged) == true ? "unreadable" : Outcome<T>(damaged);
                    var change = cut ? "cut" : value.ToString("X");
                    text.Append($"{position:X} {change} {outcome}{(BinaryReaderEx.IgnoreAsserts ? " lenient" : "")}\n");
                    BinaryReaderEx.IgnoreAsserts = false;
                    bytes[position] = old;
                }
            }
        }
        Folder<NVA>("nva");
        Folder<NVC>("nvc");
        Folder<NVM>("nvm", IsEndlessNvm);
        Folder<MCP>("mcp");
        Folder<MCG>("mcg");
        Folder<NGP>("ngp", IsEndlessNgp);

        // Values that random changes rarely hit
        void Change<T>(string name, Func<byte[], int> position, byte value, bool lenient = false) where T : SoulsFile<T>, new()
        {
            var bytes = System.IO.File.ReadAllBytes(Path.Join(_fixtures.Directory, name + ".bin"));
            int at = position(bytes);
            bytes[at] = value;
            BinaryReaderEx.IgnoreAsserts = lenient;
            text.Append($">{name}\n{at:X} {value:X} {Outcome<T>(bytes)}{(lenient ? " lenient" : "")}\n");
            BinaryReaderEx.IgnoreAsserts = false;
        }
        static int Section(byte[] file, int index) =>
            0x10 + SplitSections(file).TakeWhile(s => s.Index != index).Sum(s => s.Data.Length);
        // The number that C# has for the layout of Sekiro's navmeshes
        Change<NVA>("nva/plain_navmeshes", f => Section(f, 0) + 4, 19, true);
        Change<NVA>("nva/Sekiro_4", f => Section(f, 8) + 4, 3);
        foreach (var lenient in new[] { false, true })
        {
            Change<NVA>("nva/Sekiro_4", f => Section(f, 8) + 0x10 + 0x1C, 1, lenient);
            Change<NGP>("ngp/Scholar_le", f => Get(f, 0x40) + 0xC, 1, lenient);
        }
        _fixtures.Bytes("damaged.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    private static string Outcome<T>(byte[] bytes, Action<T> edit = null) where T : SoulsFile<T>, new()
    {
        T file;
        try
        {
            file = SoulsFile<T>.Read(bytes);
        }
        catch (Exception)
        {
            return "unreadable";
        }
        try
        {
            edit?.Invoke(file);
            uint hash = 2166136261;
            foreach (var b in file.Write())
                hash = (hash ^ b) * 16777619;
            return hash.ToString("X8");
        }
        catch (Exception)
        {
            return "unwritable";
        }
    }

    /// <summary>Whether a tree contains itself. Ends as soon as something can't be read.</summary>
    private static bool IsEndless(long root, Func<long, IEnumerable<long>> children)
    {
        var parents = new HashSet<long>();
        bool Walk(long node)
        {
            if (!parents.Add(node))
                return true;
            var result = children(node).Any(Walk);
            parents.Remove(node);
            return result;
        }
        try
        {
            return Walk(root);
        }
        catch (ArgumentOutOfRangeException)
        {
            return false;
        }
    }

    private static bool IsEndlessNvm(byte[] data)
    {
        if (data.Length < 0x24)
            return false;
        bool bigEndian = Get(data, 0) != 1;
        return IsEndless(Get(data, 0x14, bigEndian), box =>
            Enumerable.Range(8, 4).Select(i => (long)Get(data, (int)box + i * 4, bigEndian)).Where(o => o != 0));
    }

    private static bool IsEndlessNgp(byte[] data)
    {
        try
        {
            var br = new BinaryReaderEx(data[4] == 0, data) { VarintLong = data[4] == 2 };
            int count = Math.Min(br.GetInt32(8), data.Length);
            for (int i = 0; i < count; i++)
            {
                long mesh = br.GetVarint(0x20 + (4 + i) * br.VarintSize);
                long root = br.GetVarint(mesh + (br.VarintLong ? 0x40 : 0x34) + 4 * br.VarintSize);
                if (IsEndless(root, node => new[] { br.GetInt16(node + 4), br.GetInt16(node + 6) }
                        .Where(index => index != -1).Select(index => root + index * 0xC)))
                    return true;
            }
        }
        catch (Exception e) when (e is ArgumentException or IndexOutOfRangeException)
        {
        }
        return false;
    }

    #endregion
}
