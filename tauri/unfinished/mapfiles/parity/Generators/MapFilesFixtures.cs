using System.Buffers.Binary;
using System.Numerics;
using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>
/// The smaller files that go with maps and models.
///
/// Each file fixture is a .bin with a .json of what C# reads from it. When C# writes something else than it read, that
/// is a .written.
/// </summary>
public sealed class MapFilesFixtures : IFixtureGenerator
{
    public string Crate => "sb-mapfiles";

    private const BindingFlags Hidden = BindingFlags.Instance | BindingFlags.NonPublic;

    private static readonly JsonSerializerOptions Options = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        IncludeFields = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        Converters =
        {
            // Any value can be stored
            new Values<MFR.EntryType>(t => (byte)t),
            new JsonStringEnumConverter(),
            new Values<byte[]>(b => b.Select(v => (int)v)),
            new Values<Guid>(g => g.ToByteArray()),
            new Values<ACB.Asset>(a => new { a.AbsolutePath, a.RelativePath, kind = Kind(a) }),
            new Values<ACB.Asset.Model.MemberList>(l => new { l.Unk00, items = l.ToArray() }),
            new Values<FVB.Property>(p => new { p.ID, value = Value(p) }),
            new Values<MFR.Entry>(e => new
            {
                e.Cell, e.Type, e.Padding05, e.HalfExtents, e.HalfExtentsW, e.AxisX, e.AxisY, e.AxisZ, e.Center
            }),
            new Values<AITH.Entry>(e => new
            {
                e.Selector, e.MapDD, e.MapCC, e.MapBB, e.MapAA, e.Slot5, e.Slot6, e.Slot12, e.Unk0B, e.Unk0C, e.Unk0D,
                e.Unk0E, e.Unk0F
            }),
            new Values<HKXPWV>(h => new
            {
                Version = (int)typeof(HKXPWV).GetField("Version", Hidden).GetValue(h),
                Game = Get<HKXPWV.GameType>(h, "Game"),
                BigEndian = Get<bool>(h, "BigEndian"),
                DesUnk0A = Get<ushort>(h, "DesUnk0A"),
                DesGroupCounts = Get<ushort[]>(h, "DesGroupCounts"),
                UnkC = Get<uint>(h, "UnkC"),
                h.BoneMapEntries, h.AnimBoneEntries, h.RagdollBoneEntries
            })
        }
    };

    private Fixtures _fixtures;
    private Random _random;

    public void Generate(Fixtures fixtures)
    {
        Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
        _fixtures = fixtures;
        _random = new Random(20011);

        Defaults();
        BtpbFiles();
        FvbFiles();
        IvInfoFiles();
        GrassFiles();
        AcbFiles();
        AipFiles();
        MpwFiles();
        MsldFiles();
        MfrFiles();
        WallFiles();
        NoJumpWallFiles();
        EdgeFiles();
        AithFiles();
        BreakObjFiles();
        BreakObj2Files();
        BreakGeomFiles();
        Clm2Files();
        HkxpwvFiles();
        Unsaved();
        Damaged();
    }

    #region Helpers

    private sealed class Values<T>(Func<T, object> convert) : JsonConverter<T>
    {
        public override T Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options) =>
            throw new NotSupportedException();

        public override void Write(Utf8JsonWriter writer, T value, JsonSerializerOptions options) =>
            JsonSerializer.Serialize(writer, convert(value), options);
    }

    private static object Kind(ACB.Asset asset) => asset switch
    {
        ACB.Asset.Model m => new
        {
            Model = new
            {
                m.Unk0A, m.Members, m.DrawDistance, m.MeshLodRate, m.Reflectible, m.NormalInteraction, m.Unk20,
                m.RenderType, m.DisableShadowSource, m.DisableShadowTarget, m.Unk27, m.Unk28, m.Unk2C, m.FixToCamera,
                m.Unk2E, m.LowTextureDistance, m.CheapRenderDistance, m.Unk34, m.Unk35, m.Unk36, m.Unk37
            }
        },
        ACB.Asset.GITexture g => new { GiTexture = new { g.Unk10 } },
        ACB.Asset.PWV => "Pwv",
        _ => asset.Type.ToString()
    };

    private static object Value(FVB.Property property) => property.Type switch
    {
        FVB.PropertyType.Int => new { Int = property.IntValue },
        FVB.PropertyType.Enum => new { Enum = property.IntValue },
        FVB.PropertyType.Float => new { Float = property.FloatValue },
        _ => new { Bool = property.ByteValue }
    };

    private static T Get<T>(HKXPWV file, string name) => (T)typeof(HKXPWV).GetProperty(name, Hidden).GetValue(file);

    private static void Set(HKXPWV file, string name, object value) =>
        typeof(HKXPWV).GetProperty(name, Hidden).SetValue(file, value);

    private void Json(string name, object value) =>
        _fixtures.Bytes(name, JsonSerializer.SerializeToUtf8Bytes(value, Options));

    private void File<T>(string name, T file, Func<T, object> extra = null) where T : SoulsFile<T>, new() =>
        File(name, file.Write(), extra);

    private void File<T>(string name, byte[] data, Func<T, object> extra = null) where T : SoulsFile<T>, new()
    {
        var matches = Matches<T>(data);
        var file = SoulsFile<T>.Read(data);
        var value = JsonSerializer.SerializeToElement(file, Options);
        var written = file.Write();
        _fixtures.Bytes(name + ".bin", data);
        if (!written.AsSpan().SequenceEqual(data))
            _fixtures.Bytes(name + ".written", written);
        else // One from an earlier run would be taken for what C# writes now
            System.IO.File.Delete(Path.Join(_fixtures.Directory, name + ".written"));
        Json(name + ".json", new { matches, value, extra = extra?.Invoke(file) });
    }

    private static bool Matches<T>(byte[] data) where T : SoulsFile<T>, new()
    {
        try
        {
            return SoulsFile<T>.Is(data);
        }
        catch (Exception)
        {
            return false; // Some formats can't tell
        }
    }

    private float Float() => (float)(_random.NextDouble() * 400 - 200);
    private Vector2 Vec2() => new(Float(), Float());
    private Vector3 Vec3() => new(Float(), Float(), Float());
    private Vector4 Vec4() => new(Float(), Float(), Float(), Float());
    private byte Byte() => (byte)_random.Next(256);
    private short Short() => (short)_random.Next(-32768, 32768);
    private int Int() => _random.Next(int.MinValue, int.MaxValue);
    private uint UInt() => (uint)Int();
    private ulong ULong() => (ulong)UInt() << 32 | UInt();
    private bool Bool() => _random.Next(2) == 1;
    private List<T> Repeat<T>(int count, Func<T> make) => Enumerable.Range(0, count).Select(_ => make()).ToList();
    private List<T> Repeat<T>(int count, Func<int, T> make) => Enumerable.Range(0, count).Select(make).ToList();

    #endregion

    /// <summary>What new files and their parts start with.</summary>
    private void Defaults() => Json("defaults.json", new
    {
        btpb = new BTPB(), btpbGroup = new BTPB.Group(), btpbProbe = new BTPB.Probe(),
        fvb = new FVB(), fvbVolume = new FVB.Volume(), fvbProperty = new FVB.Property(),
        ivinfo = new IVINFO(),
        grass = new GRASS(), grassVolume = new GRASS.Volume(), grassVertex = new GRASS.Vertex(),
        grassFace = new GRASS.Face(),
        acbModel = ((dynamic)Kind(new ACB.Asset.Model())).Model, acbMember = new ACB.Asset.Model.Member(),
        aipPoint = new AIP.AutoInvadePointInstance(),
        mpw = new MPW(), mpwPanel = new MPW.Panel(),
        msld = new MSLD(), msldArea = new MSLD.Area(), msldEdge = new MSLD.Edge(),
        mfr = new MFR(), mfrEntry = new MFR.Entry(),
        wall = new WALL(), wallCell = new WALL.Cell(), wallTriangle = new WALL.Triangle(),
        nojumpwall = new NOJUMPWALL(),
        edge = new EDGE(), edgeEntry = new EDGE.Edge(),
        aith = new AITH(), aithEntry = new AITH.Entry(),
        breakPieces = new BreakPieces(), breakobj = new BREAKOBJ(),
        breakobj2 = new BREAKOBJ2(), breakobj2Entry = new BREAKOBJ2.Entry(),
        breakgeom = new BREAKGEOM(), breakgeomEntry = new BREAKGEOM.Entry(),
        clm2 = new CLM2(), clm2Mesh = new CLM2.Mesh(), clm2Entry = new CLM2.Mesh.Entry(),
        hkxpwv = new HKXPWV(), hkxpwvBoneMap = new HKXPWV.BoneMapEntry(), hkxpwvAnimBone = new HKXPWV.AnimBoneEntry(),
        hkxpwvRagdollBone = new HKXPWV.RagdollBoneEntry()
    });

    private void BtpbFiles()
    {
        BTPB.Probe Probe()
        {
            var probe = new BTPB.Probe { LightMask = Short(), Unk1A = Short(), Position = Vec3() };
            for (int i = 0; i < 12; i++)
                probe.Coefficients[i] = Short();
            return probe;
        }

        // A name with the flag unset isn't written
        string[] names = ["", "a", "ab", "abc", "プローブ", null, "not written"];
        foreach (var version in Enum.GetValues<BTPB.BTPBVersion>())
        {
            File($"btpb/{version}_empty", new BTPB { Version = version, Unk1C = Vec3(), Unk28 = Vec3() });
            File($"btpb/{version}", new BTPB
            {
                Version = version, Unk1C = Vec3(), Unk28 = Vec3(),
                Groups = Repeat(names.Length, i => new BTPB.Group
                {
                    Name = names[i], Flags08 = Int() & ~1 | (i < 5 ? 1 : 0), Unk10 = Int(), Unk14 = Int(), Unk18 = Int(),
                    Unk1C = Float(), Unk20 = Float(), Unk24 = Float(), Unk28 = Vec3(), Unk34 = Vec3(), Unk48 = Float(),
                    Unk4C = Float(), Unk50 = Float(), Unk94 = Byte(), Unk95 = Byte(), Unk96 = Byte(),
                    Probes = Repeat(i % 4, Probe)
                })
            });
        }
    }

    private void FvbFiles()
    {
        FVB.PropertyType[][] types =
        [
            [],
            [FVB.PropertyType.Bool],
            [FVB.PropertyType.Bool, FVB.PropertyType.Int, FVB.PropertyType.Float, FVB.PropertyType.Enum],
            [FVB.PropertyType.Float]
        ];
        // Names are padded to 8 characters; those after a Bool property are at odd offsets
        string[] names = ["", "Fog_123", "Fog_1234", "螺旋塔_2025_a", "Fog_𠮷野家"];
        foreach (int version in new[] { 1, 2 })
        {
            File($"fvb/{version}_empty", new FVB { Version = version });
            // The last two textures aren't written before version 2
            File($"fvb/{version}", new FVB
            {
                Version = version,
                Volumes = Repeat(10, i => new FVB.Volume
                {
                    Guid = new Guid(Repeat(16, Byte).ToArray()), Name = names[i % 5], Unk1C = Int(), FogID = Int(),
                    HeightMapName = i % 2 == 0 ? null : "AET822_009_1m", ColorMapName = i % 3 == 0 ? null : "AET586_946_a",
                    TextureName3 = i % 4 == 0 ? null : "", Position = Vec3(), Rotation = Vec3(), Scale = Vec3(),
                    Properties = types[i % 4].Select(type => new FVB.Property
                    {
                        ID = Int(), Type = type, IntValue = Int(), FloatValue = Float(), ByteValue = Byte()
                    }).ToList()
                })
            });
        }
    }

    private void IvInfoFiles()
    {
        File("ivinfo/er", new IVINFO { ShLuminance = Vec4() });
        File("ivinfo/ac6", new IVINFO { ShLuminance = Vec4(), Unk18 = 0 });
        // Its length is how it is told from other files
        File<IVINFO>("ivinfo/longer", [.. new IVINFO().Write(), 0]);
    }

    private void GrassFiles()
    {
        GRASS.Vertex Vertex()
        {
            var vertex = new GRASS.Vertex { Position = Vec3() };
            for (int i = 0; i < 6; i++)
                vertex.GrassDensities[i] = Float();
            return vertex;
        }

        File("grass/empty", new GRASS());
        File("grass/full", new GRASS
        {
            BoundingVolumeHierarchy = Repeat(3, () => new GRASS.Volume
            {
                StartChildIndex = Int(), EndChildIndex = Int(), StartFaceIndex = Int(), EndFaceIndex = Int(), Unk10 = Int(),
                BoundingBox = new GRASS.BoundingBox(Vec3(), Vec3())
            }),
            Vertices = Repeat(5, Vertex),
            Faces = Repeat(4, () => new GRASS.Face
            {
                VertexIndexA = Int(), VertexIndexB = Int(), VertexIndexC = Int(), Normal = Vec3()
            })
        });
    }

    private void AcbFiles()
    {
        ACB.Asset.Model Model(ACB.Asset.Model.MemberList members) => new()
        {
            Unk0A = Short(), Members = members, DrawDistance = Int(), MeshLodRate = Short(), Reflectible = Bool(),
            NormalInteraction = Bool(), Unk20 = Int(), RenderType = Byte(), DisableShadowSource = Bool(),
            DisableShadowTarget = Bool(), Unk27 = Bool(), Unk28 = Float(), Unk2C = Bool(), FixToCamera = Bool(),
            Unk2E = Bool(), LowTextureDistance = Short(), CheapRenderDistance = Short(), Unk34 = Byte(), Unk35 = Bool(),
            Unk36 = Bool(), Unk37 = Bool()
        };
        ACB.Asset.Model.MemberList Members(params string[] texts) =>
            new(texts.Select(text => new ACB.Asset.Model.Member { Text = text, Unk04 = Int() })) { Unk00 = Short() };

        foreach (var bigEndian in new[] { false, true })
        {
            var order = bigEndian ? "be" : "le";
            File($"acb/{order}_empty", new ACB { BigEndian = bigEndian, Assets = [] });
            List<ACB.Asset> assets =
            [
                Model(Members("a", "", "メンバー")), new ACB.Asset.PWV(), new ACB.Asset.General(), Model(null),
                new ACB.Asset.Texture(), new ACB.Asset.GITexture { Unk10 = Int() }, Model(Members()),
                new ACB.Asset.Motion(), Model(Members("bc"))
            ];
            for (int i = 0; i < assets.Count; i++)
            {
                assets[i].AbsolutePath = i == 4 ? "" : $@"N:\FRPG2\data\マップ\{i}.flv";
                assets[i].RelativePath = i == 5 ? "" : $"{i}.flv" + new string('x', i % 2);
            }
            File($"acb/{order}", new ACB { BigEndian = bigEndian, Assets = assets });
            File($"acb/{order}_paths", new ACB
            {
                BigEndian = bigEndian, Assets = [new ACB.Asset.General { AbsolutePath = "a", RelativePath = "" }]
            });
        }
    }

    private void AipFiles()
    {
        foreach (int count in new[] { 0, 5 })
        {
            File($"aip/{count}", new AIP
            {
                Version = UInt(), BlockId = new AIP.BlockIdStruct(1, 2, 36, 60),
                Points = Repeat(count, () => new AIP.AutoInvadePointInstance(Vec3(), Float()))
            });
        }
    }

    private void MpwFiles()
    {
        File("mpw/empty", new MPW());
        // Only the Y rotation is written
        File("mpw/full", new MPW
        {
            Version = Int(), Panels = Repeat(5, () => new MPW.Panel { Position = Vec3(), Rotation = Vec3() })
        });
    }

    private void MsldFiles()
    {
        MSLD.Area Area(int edges)
        {
            var area = new MSLD.Area
            {
                EntityID = UInt(), CollisionNumber = Int(), Unk0C = Int(), BoundsMin = Vec3() / 2, BoundsMax = Vec3() / 2,
                CollisionPosition = Vec3()
            };
            area.Edges.AddRange(Repeat(edges, () => new MSLD.Edge
            {
                Start = Vec3(), End = Vec3(), Height = Float(), UnkVector = Vec3()
            }));
            return area;
        }

        // The bounds after they were grown
        object Expanded(MSLD file) => file.Areas.Select(area =>
        {
            var copy = new MSLD.Area(area);
            copy.ExpandBoundsToEdges();
            return new { copy.BoundsMin, copy.BoundsMax };
        });
        File("msld/empty", new MSLD(), Expanded);
        // An edge at the bounds within the tolerance
        var close = new MSLD.Area { BoundsMin = new Vector3(-5, 0, 0), BoundsMax = new Vector3(5, 10, 0) };
        close.Edges.Add(new MSLD.Edge { Start = new Vector3(-5.009f, 0.005f, 0.02f), End = new Vector3(5.02f, 0, -0.01f) });
        File("msld/full", new MSLD
        {
            Version = Int(), Hash = UInt(), Areas = [Area(3), Area(0), Area(1), close, Area(2)]
        }, Expanded);
        File("msld/no_edges", new MSLD { Areas = [Area(0)] }, Expanded);
        // -0 is lower than 0. The heights keep it apart in the upper bound as well
        var zeros = new MSLD.Area { BoundsMin = Vector3.One, BoundsMax = -Vector3.One };
        zeros.Edges.Add(new MSLD.Edge { Start = new Vector3(0, -0f, 0), End = new Vector3(-0f, 0, -0f), Height = -0f });
        File("msld/zeros", new MSLD { Areas = [zeros] }, Expanded);
    }

    private void MfrFiles()
    {
        object Extra(MFR file) => file.Entries.Select(entry =>
        {
            var m = entry.Transform;
            return new
            {
                cell = file.ComputeCell(entry),
                transform = new[]
                {
                    new[] { m.M11, m.M12, m.M13, m.M14 }, new[] { m.M21, m.M22, m.M23, m.M24 },
                    new[] { m.M31, m.M32, m.M33, m.M34 }, new[] { m.M41, m.M42, m.M43, m.M44 }
                }
            };
        });
        File("mfr/empty", new MFR(), Extra);
        var types = new[] { 1, 2, 0, 0xFF };
        // The last ones make cells that don't exist
        foreach (int depth in new[] { 6, 7, 0, 1, 16, 31, 33, -1 })
        {
            var file = new MFR
            {
                GridDepth = depth, GridSize = depth == 7 ? 256 : 128, Origin = Vec3() / 10, Unk24 = Int(), Unk28 = Int(),
                Unk2C = Int(),
                Entries = Repeat(depth is 6 or 7 ? 40 : 8, i =>
                {
                    var turn = Matrix4x4.CreateFromYawPitchRoll(Float(), Float(), Float());
                    var entry = new MFR.Entry
                    {
                        Cell = UInt(), Type = (MFR.EntryType)types[i % 4], HalfExtents = Vector3.Abs(Vec3() / (i * i + 1)),
                        HalfExtentsW = Float(), AxisX = new Vector3(turn.M11, turn.M12, turn.M13),
                        AxisY = new Vector3(turn.M21, turn.M22, turn.M23), AxisZ = new Vector3(turn.M31, turn.M32, turn.M33),
                        Center = Vec3()
                    };
                    for (int j = 0; j < 3; j++)
                        entry.Padding05[j] = Byte();
                    return entry;
                })
            };
            File($"mfr/depth_{depth}", file, Extra);
        }
    }

    private void WallFiles()
    {
        T Cell<T>(T cell, WALL.CellType type, params WALL.Cell[] children) where T : WALL.Cell
        {
            cell.Index1 = (ushort)Short();
            cell.Index2 = (ushort)Short();
            cell.Index3 = (ushort)Short();
            cell.Type = type;
            cell.CollisionID = (long)ULong();
            cell.Children = [.. children];
            return cell;
        }
        WALL.Cell Leaf(WALL.CellType type) => Cell(new WALL.Cell(), type);
        WALL.Cell Split(params WALL.Cell[] children) => Cell(new WALL.Cell(), WALL.CellType.Split, children);
        WALL.Triangle Triangle(WALL.CellType type, params WALL.Cell[] children) =>
            Cell(new WALL.Triangle { ShapeKey = UInt() }, type, children);
        const WALL.CellType None = WALL.CellType.None, Wall = WALL.CellType.Wall;

        File("wall/empty", new WALL { ID = 100 });
        File("wall/empty_no_tree", new WALL { HasTree = false });
        File("wall/points", new WALL { ID = -1, HasTree = false, Points = Repeat(3, Vec2) });
        // The tree is written although it's off
        File("wall/full", new WALL
        {
            ID = (long)ULong(), HasTree = false, Points = Repeat(4, Vec2),
            Triangles =
            [
                Triangle(Wall),
                Triangle(WALL.CellType.Split, Split(Leaf(Wall), Split(Leaf(None), Leaf(Wall))), Leaf(None), Split(Leaf(Wall))),
                Triangle(WALL.CellType.Split),
                Triangle(None),
                Triangle(WALL.CellType.Split, Leaf(Wall), Split(), Leaf(None), Leaf(Wall)),
                // Cells of another type can have children as well
                Triangle(Wall, Split(Split(Split(Leaf(Wall)))))
            ]
        });
        File("wall/most_children", new WALL
        {
            Triangles = [Triangle(WALL.CellType.Split, Repeat(255, () => Leaf(Wall)).ToArray())]
        });

        // Triangles without a tree, and a cell with a child count but no children
        var noTree = new WALL { Triangles = [Triangle(Wall), Triangle(None)] }.Write();
        noTree[4] = 0;
        noTree[0x60 + 0x16] = 3;
        File<WALL>("wall/triangles_no_tree", noTree);
    }

    private void NoJumpWallFiles()
    {
        File("nojumpwall/empty", new NOJUMPWALL());
        File("nojumpwall/full", new NOJUMPWALL { ShapeKeys = Repeat(7, UInt) });
    }

    private void EdgeFiles()
    {
        File("edge/empty", new EDGE { ID = 500 });
        File("edge/full", new EDGE
        {
            ID = Int(),
            Edges = Repeat(6, i => new EDGE.Edge
            {
                V1 = Vec3(), V2 = Vec3(), V3 = Vec3(), Unk2C = Float(), Unk30 = Int(), Type = (EDGE.EdgeType)(i % 3 + 1),
                VariationID = Byte(), Unk36 = Byte()
            })
        });
    }

    private void AithFiles()
    {
        AITH.Entry Entry(byte last) => new()
        {
            Selector = UInt(), MapDD = Byte(), MapCC = Byte(), MapBB = Byte(), MapAA = Byte(), Slot5 = Byte(), Slot6 = Byte(),
            Slot12 = Byte(), Unk0B = Byte(), Unk0C = Byte(), Unk0D = Byte(), Unk0E = Byte(), Unk0F = last
        };
        object Extra(AITH file) => file.Entries.Select(e =>
        {
            var changed = new AITH.Entry { Selector = e.Selector };
            changed.Index = -2;
            uint index = changed.Selector;
            changed.BlockIndex = 0xA5;
            uint block = changed.Selector;
            changed.Type = 0xF6;
            return new { e.Index, e.BlockIndex, e.Type, e.MapName, changed = new[] { index, block, changed.Selector } };
        });
        File("aith/full", new AITH { Entries = Repeat(4, () => Entry(100)) }, Extra);
        File("aith/other_values", new AITH { Entries = Repeat(3, () => Entry(Byte())) }, Extra);
        // What isn't a whole entry is dropped
        File<AITH>("aith/extra_bytes", [.. new AITH { Entries = [Entry(100)] }.Write(), 1, 2, 3], Extra);
        File<AITH>("aith/too_short", [1, 2, 3], Extra);
    }

    private void BreakObjFiles()
    {
        BreakPieces Pieces(int count) => new() { Type = (byte)_random.Next(8), Pieces = Repeat(count, ULong) };
        (string Name, bool Body, bool Header, uint Version)[] kinds =
        [
            ("des", true, true, BREAKOBJ.VersionDES), ("ds1_ds3", false, false, BREAKOBJ.VersionDES),
            ("bb", false, true, BREAKOBJ.VersionBB)
        ];
        foreach (var (name, body, header, version) in kinds)
        {
            void Objects(string kind, List<BreakPieces> objects) => File($"breakobj/{name}_{kind}", new BREAKOBJ
            {
                BigEndian = body, BigEndianHeader = header, Version = version, Objects = objects
            });
            Objects("empty", []);
            Objects("none", [null]);
            Objects("mask_byte", Repeat(8, i => i % 3 == 0 ? Pieces(i) : null));
            // The piece count only has the low byte, the length has a high part above 31 pieces
            Objects("full", [null, Pieces(0), Pieces(1), Pieces(31), Pieces(32), null, Pieces(255), Pieces(256), null, null]);
            Objects("most_pieces", [Pieces(BreakPieces.MaxPieces)]);
        }
    }

    private void BreakObj2Files()
    {
        File("breakobj2/empty", new BREAKOBJ2());
        File("breakobj2/full", new BREAKOBJ2
        {
            Entries = Repeat(4, i => new BREAKOBJ2.Entry
            {
                ObjectInstanceID = UInt(), Unk04 = Int(), Unk08 = Int(), Pieces = Repeat(i, ULong)
            })
        });
    }

    private void BreakGeomFiles()
    {
        File("breakgeom/empty", new BREAKGEOM());
        var file = new BREAKGEOM
        {
            Version = UInt(),
            Entries = Repeat(5, i => new BREAKGEOM.Entry
            {
                // Both are cut to 17 and 15 bits
                InstanceID = i == 0 ? -1 : _random.Next(0x20000), Unk00 = Short(), ModelID = Int(),
                Pieces = new BreakPieces { Type = (byte)i, Pieces = Repeat(i * 20, ULong) }
            })
        };
        file.SetMapID("m60_45_36_10");
        File("breakgeom/full", file);
    }

    private void Clm2Files()
    {
        File("clm2/empty", new CLM2());
        File("clm2/full", new CLM2
        {
            Meshes = Repeat(6, i => new CLM2.Mesh
            {
                Entries = Repeat(i % 4, () => new CLM2.Mesh.Entry(Short(), Short()))
            })
        });
        // A negative count reads as none
        var negative = new CLM2 { Meshes = [new CLM2.Mesh { Entries = [new CLM2.Mesh.Entry(1, 2)] }] }.Write();
        BinaryPrimitives.WriteInt32LittleEndian(negative.AsSpan(0x2C), -1);
        File<CLM2>("clm2/negative_count", negative);
    }

    private void HkxpwvFiles()
    {
        HKXPWV Make(HKXPWV.GameType game, bool bigEndian, int bones, int animBones, int ragdollBones)
        {
            var file = new HKXPWV
            {
                BoneMapEntries = Repeat(bones, () => new HKXPWV.BoneMapEntry { UnknownValueA = Int(), UnknownValueB = Int() }),
                AnimBoneEntries = Repeat(animBones, () => new HKXPWV.AnimBoneEntry
                {
                    SkeletonParamID = Short(), Unk2 = Byte()
                }),
                RagdollBoneEntries = Repeat(ragdollBones, () => new HKXPWV.RagdollBoneEntry
                {
                    RagdollParamID = Int(), DamageAnimID = Short(), NPCPartGroupIndex = Byte(), Unknown = Byte(),
                    UnknownBB = (sbyte)Byte(), Unk0C = Int(), Unk10 = Int(), UnkDB = Byte()
                })
            };
            var des = game == HKXPWV.GameType.DES;
            typeof(HKXPWV).GetField("Version", Hidden).SetValue(file, des ? 0 : 1);
            Set(file, "Game", game);
            Set(file, "BigEndian", bigEndian);
            Set(file, "UnkC", new uint[] { 0, 1, 2, 5 }[(bones + animBones) % 4]);
            Set(file, "DesUnk0A", (ushort)Short());
            return file;
        }

        foreach (var game in Enum.GetValues<HKXPWV.GameType>())
        {
            foreach (var bigEndian in new[] { false, true })
            {
                var name = $"hkxpwv/{game}_{(bigEndian ? "be" : "le")}";
                if (game == HKXPWV.GameType.DES)
                {
                    if (!bigEndian)
                        continue;
                    File($"{name}_empty", Make(game, true, 0, 0, 0));
                    var file = Make(game, true, 21, 0, 0);
                    Set(file, "DesGroupCounts", new ushort[] { 1, 0, 3, 9, 8, 0 });
                    File(name, file);
                    continue;
                }
                // What C# writes after reading a big-endian file has the bytes of the version turned around
                File(name, Make(game, bigEndian, 5, 4, 3));
                File($"{name}_no_ragdoll", Make(game, bigEndian, 2, 1, 0));
                File($"{name}_empty", Make(game, bigEndian, 0, 0, 0));
            }
        }

        // Without bone map entries a DS3 file has the size of a BB one, and reads as such
        var ambiguous = Make(HKXPWV.GameType.DS3, false, 0, 1, 1);
        ambiguous.RagdollBoneEntries[0].NPCPartGroupIndex = 7;
        ambiguous.RagdollBoneEntries[0].Unk0C = 0x55;
        ambiguous.RagdollBoneEntries[0].Unk10 = 0;
        File("hkxpwv/ds3_like_bb", ambiguous);
        File("hkxpwv/new", new HKXPWV());
        var unknown2 = new HKXPWV();
        Set(unknown2, "UnkC", 2u);
        File("hkxpwv/unk_c_2", unknown2);
    }

    /// <summary>
    /// What is written for values that can't be read back, as they are cut or dropped. The test makes the same objects.
    /// </summary>
    private void Unsaved()
    {
        void Write<T>(string name, T file) where T : SoulsFile<T>, new() => _fixtures.Bytes($"unsaved/{name}.dat", file.Write());
        Write("breakgeom", new BREAKGEOM
        {
            Entries = [new BREAKGEOM.Entry { InstanceID = -2, Unk00 = -3, ModelID = 4 }]
        });
        Write("btpb", new BTPB
        {
            Version = BTPB.BTPBVersion.DarkSouls2LE,
            Groups = [new BTPB.Group { Name = "a", Unk48 = 1, Unk94 = 2, Probes = [new BTPB.Probe { Position = Vector3.One }] }]
        });
        Write("fvb", new FVB { Volumes = [new FVB.Volume { Name = "a", ColorMapName = "b", TextureName3 = "c" }] });
        Write("mpw", new MPW { Panels = [new MPW.Panel { Rotation = new Vector3(1, 2, 3) }] });
        Write("wall", new WALL { HasTree = false, Triangles = [new WALL.Triangle()] });
        foreach (var game in Enum.GetValues<HKXPWV.GameType>())
        {
            var file = new HKXPWV
            {
                BoneMapEntries = [new HKXPWV.BoneMapEntry { UnknownValueA = 0x12345, UnknownValueB = -0x12345 }],
                AnimBoneEntries = [new HKXPWV.AnimBoneEntry()],
                RagdollBoneEntries = [new HKXPWV.RagdollBoneEntry
                {
                    RagdollParamID = 0x23456, UnknownBB = 5, Unk0C = 6, Unk10 = 7, UnkDB = 8
                }]
            };
            Set(file, "Game", game);
            Set(file, "UnkC", 3u);
            Set(file, "DesGroupCounts", new ushort[] { 0, 0, 1, 0, 0, 0 });
            Write($"hkxpwv_{game}", file);
        }
    }

    #region Damaged files

    /// <summary>
    /// What C# makes of changed files: a hash of what it writes after reading them, or that it fails. Each file has its
    /// name after a '>', then a line for each change: its position, the byte put there (or "cut" for a file that ends
    /// there), the outcome (with a '+' if it still looks like the format), and "lenient" when asserts were ignored.
    /// </summary>
    private void Damaged()
    {
        // Lists get the capacity a damaged count says, which could be all the memory there is.
        // Running out counts as unreadable: such a file ends before its list does.
        AppContext.SetData("GCHeapHardLimit", 1UL << 30);
        GC.RefreshMemoryLimit();

        var text = new StringBuilder();
        void Folder<T>(string folder) where T : SoulsFile<T>, new()
        {
            foreach (var path in System.IO.Directory.GetFiles(Path.Join(_fixtures.Directory, folder), "*.bin").Order(StringComparer.Ordinal))
            {
                var bytes = System.IO.File.ReadAllBytes(path);
                text.Append($">{folder}/{Path.GetFileNameWithoutExtension(path)}\n");
                for (int i = 0; i < 40; i++)
                {
                    // Most counts and offsets are at the start
                    int position = _random.Next(i % 2 == 0 ? Math.Min(bytes.Length, 0x60) : bytes.Length);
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
                    BinaryReaderEx.IgnoreAsserts = i % 5 == 4;
                    var change = cut ? "cut" : value.ToString("X");
                    var damaged = cut ? bytes[..position] : bytes;
                    var outcome = Outcome<T>(damaged) + (Matches<T>(damaged) ? "+" : "");
                    text.Append($"{position:X} {change} {outcome}{(BinaryReaderEx.IgnoreAsserts ? " lenient" : "")}\n");
                    BinaryReaderEx.IgnoreAsserts = false;
                    bytes[position] = old;
                }
            }
        }
        Folder<BTPB>("btpb");
        Folder<FVB>("fvb");
        Folder<IVINFO>("ivinfo");
        Folder<GRASS>("grass");
        Folder<ACB>("acb");
        Folder<AIP>("aip");
        Folder<MPW>("mpw");
        Folder<MSLD>("msld");
        Folder<MFR>("mfr");
        Folder<WALL>("wall");
        Folder<NOJUMPWALL>("nojumpwall");
        Folder<EDGE>("edge");
        Folder<AITH>("aith");
        Folder<BREAKOBJ>("breakobj");
        Folder<BREAKOBJ2>("breakobj2");
        Folder<BREAKGEOM>("breakgeom");
        Folder<CLM2>("clm2");
        Folder<HKXPWV>("hkxpwv");
        _fixtures.Bytes("damaged.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    private static string Outcome<T>(byte[] bytes) where T : SoulsFile<T>, new()
    {
        T file;
        try
        {
            if (typeof(T) == typeof(WALL) && IsEndless(bytes))
                return "unreadable";
            file = SoulsFile<T>.Read(bytes);
        }
        catch (Exception)
        {
            return "unreadable";
        }
        try
        {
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

    /// <summary>
    /// Whether the cells of a WALL file contain themselves. C# reads such a file until its stack is full, which ends
    /// the program.
    /// </summary>
    private static bool IsEndless(byte[] bytes)
    {
        int cells = 0;
        bool Walk(long offset, int depth)
        {
            if (offset < 0 || offset + 0x18 > bytes.Length)
                return false; // Fails before it could go on
            if (depth > 100 || ++cells > 10000)
                return true;
            var cell = bytes.AsSpan((int)offset);
            var children = BinaryPrimitives.ReadInt64LittleEndian(cell);
            int count = cell[0x16];
            for (int i = 0; children != 0 && i < count; i++)
                if (Walk(children + i * 0x18, depth + 1))
                    return true;
            return false;
        }

        if (bytes.Length < 0x48)
            return false;
        var triangles = BinaryPrimitives.ReadInt64LittleEndian(bytes.AsSpan(0x20));
        int count = BinaryPrimitives.ReadInt32LittleEndian(bytes.AsSpan(0x34));
        for (long i = 0; i < Math.Min(count, bytes.Length / 0x28); i++)
            if (Walk(triangles + i * 0x28, 0))
                return true;
        return false;
    }

    #endregion
}
