using Havok;
using Havok.Files;
using Havok.Formats.Packfile;
using Havok.Formats.Tagfile;
using Havok.Reflection;
using Havok.Shared;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.ModelEditor;
using StudioCore.Interface;
using System.Numerics;
using System.Reflection;
using System.Text;
using BufferLayout0 = SoulsFormats.FLVER0.BufferLayout;
using DCXType = SoulsFormats.DCX.Type;
using LayoutSemantic = SoulsFormats.FLVER.LayoutSemantic;
using LayoutType = SoulsFormats.FLVER.LayoutType;

namespace Smithbox.Parity.VisualModelBankFixtures;

/// <summary>
/// Small projects with models of every game: which files have models and which, what C# reads with each model, and the files
/// it saves after edits. A case is one file, with the contents in Base64.
/// </summary>
public sealed class VisualModelBank : IFixtureGenerator
{
    public string Crate => "ed-model";

    /// <summary>`Path` begins with "game/" or "project/". A split binder is named by its header.</summary>
    private sealed record Source(string Path, string Kind, DCXType Compression, params BinderFile[] Files);

    /// <summary>A change to a model that is open. The first of the list, when it has several with the name.</summary>
    private sealed record Op(string Path, string Name, string Kind, int Value);

    /// <summary>Edits, and a save of all models or only the one that is named as `path|name`.</summary>
    private sealed record Round(string Only, params Op[] Ops);

    private sealed record Case(string Name, ProjectType Game, Source[] Files, Round[] Rounds)
    {
        /// <summary>The models to open, as `path|name`. All of them when null.</summary>
        public string[] Open;
        /// <summary>Files that change on the disk after the models were opened.</summary>
        public Source[] Meanwhile = [];
        public bool IsHigh;
        public bool AllowsUnmodified;
        public bool IsIndexed;
    }

    #region Cases

    private const DCXType Edge = DCXType.DCX_EDGE, Old = DCXType.DCX_DFLT_10000_24_9, New = DCXType.DCX_DFLT_10000_44_9, None = DCXType.None;

    private static IEnumerable<Case> Cases()
    {
        {
            var game = ProjectType.DES;
            const string chr = "/chr/c1000/c1000.chrbnd.dcx", part = "/parts/am_f_0000_l.partsbnd.dcx", piece = "/map/m01_00_00_00/m0000b0.flver.dcx", obj = "/obj/o1000.objbnd.dcx";
            const string folder = "N:/DemonsSoul/data/DVDROOT/chr/c1000/";
            BinderFile[] character = [File(100, folder + "c1000.bin", Other()), File(200, folder + "C1000.flver", Model(game, "c1000")), File(500, folder + "C1000.hkxpwv", Pwv(HKXPWV.GameType.DES))];
            yield return new("des", game,
            [
                // The game has most files twice, and C# writes both
                new("game" + chr, "bnd3", Edge, character), new("game" + chr[..^4], "bnd3", None, character),
                new("game" + part, "bnd3", Edge, File(200, "N:/DemonsSoul/data/DVDROOT/parts/AM_F_0000.flver", Model(game, "AM_F_0000")), File(100, "am_f_0000_l.bin", Other())),
                new("game" + piece, "loose", Edge, File(0, "", Model(game, "m0000b0"))),
                new("game" + obj, "bnd3", Edge, File(200, "o1000.flver.dcx", Model(game, "o1000", Edge)), File(201, "o1000.hkx", Hkx(game, "o1000")))
            ],
            [
                new(null, new(chr, "C1000", "Move", 1), new(chr, "C1000", "Hkxpwv", 9), new(part, "am_f_0000_l", "Move", 2), new(piece, "m0000b0", "Move", 3)),
                new($"{obj}|o1000", new Op(obj, "o1000", "Move", 4))
            ]) { Open = [$"{chr}|C1000", $"{part}|am_f_0000_l", $"{piece}|m0000b0", $"{obj}|o1000"] };
        }

        foreach (var (game, end, compression) in new[] { (ProjectType.DS1, "", None), (ProjectType.DS1R, ".dcx", Old) })
        {
            var obj = $"/obj/o0100.objbnd{end}";
            var piece = $"/map/m10_00_00_00/m2080B0A10.flver{end}";
            const string folder = "N:/FRPG/data/INTERROOT_win32/obj/o0100/";
            yield return new(game.ToString().ToLowerInvariant(), game,
            [
                new("game" + obj, "bnd3", compression, File(100, folder + "o0100.flver", Model(game, "o0100")), File(101, folder + "o0100_1.flver", Model(game, "o0100_1")),
                    File(300, folder + "o0100.hkx", Hkx(game, "o0100")), File(301, folder + "o0100_2.hkx", Hkx(game, "o0100_2")), File(400, folder + "o0100.bin", Other())),
                new("game" + piece, "loose", compression, File(0, "", Model(game, "m2080B0A10")))
            ],
            [
                new(null, new(obj, "o0100_1", "Move", 1), new(obj, "o0100_1", "Dummy", 100)),
                new(null, new Op(piece, "m2080B0A10", "Move", 2))
            ]);
        }

        {
            var game = ProjectType.DS2S;
            const string map = "/model/map/m10_02_00_00.mapbhd", chr = "/model/chr/c1000.bnd", obj = "/model/obj/o00_0100.bnd", part = "/model/parts/accessories/as_1000_m.bnd";
            yield return new("ds2s", game,
            [
                new("game" + map, "bxf4", None, File(1, "m10_02_0001.flv", Model(game, "m10_02_0001")), File(2, "m10_02_0002.flv", Model(game, "m10_02_0002")),
                    File(3, "m10_02_0003.flv", Model(game, "m10_02_0003")), File(4, "m10_02_00_00.acb", Assets(1))),
                new("game" + chr, "bnd4", Old, File(1, "c1000.flv", Model(game, "c1000")), File(2, "c1000.acb", Assets(2)), File(3, "c1000.bin", Other())),
                new("game" + obj, "bnd4", None, File(1, "o00_0100_b.flv", Model(game, "o00_0100_b")), File(2, "O00_0100.flv", Model(game, "O00_0100")),
                    File(3, "o00_0100.acb", Assets(3)), File(4, "o00_0100_h.hkx", Hkx(game, "o00_0100_h")), File(5, "o00_0100_l.hkx", Hkx(game, "o00_0100_l"))),
                new("game" + part, "bnd4", None, File(1, "as_1000_a.flv", Model(game, "as_1000_a")), File(2, "as_1000_b.flv", Model(game, "as_1000_b")), File(3, "as_1000.acb", Assets(4)))
            ],
            [
                new(null, new(map, "m10_02_0003", "Move", 1), new(map, "m10_02_0001", "Move", 2), new(chr, "c1000", "Acb", 5), new(obj, "O00_0100", "Acb", 6),
                    new(obj, "o00_0100_b", "Move", 3), new(part, "as_1000_a", "Acb", 7))
            ]);
        }

        {
            var game = ProjectType.DS3;
            const string chr = "/chr/c1000.chrbnd.dcx", obj = "/obj/o000100.objbnd.dcx", folder = "N:/FDP/data/INTERROOT_win64/chr/c1000/";
            yield return new("ds3", game,
            [
                // Of several files that fit, the last one that can be read
                new("game" + chr, "bnd4", New, File(100, folder + "c1000.bin", Other()), File(200, folder + "c1000.flver", Model(game, "c1000")), File(300, folder + "c1000.hkx", Hkx(game, "c1000")),
                    File(301, folder + "c1000_skeleton.hkx", Hkx(game, "skeleton")), File(500, folder + "c1000.clm2", Cloth(1)), File(501, folder + "c1000_c.clm2", Cloth(2)),
                    File(502, folder + "c1000_broken.clm2", Other()), File(600, folder + "c1000.hkxpwv", Pwv(HKXPWV.GameType.DS3)), File(700, folder + "empty", [])),
                new("game" + obj, "bnd4", New, File(200, "N:/obj/o000100/o000100.flver", Model(game, "o000100")), File(201, "N:/obj/o000100/o000100_1.flver", Model(game, "o000100_1")),
                    File(300, "N:/obj/o000100/o000100.hkx", Other()))
            ],
            [
                new(null, new(obj, "o000100", "Move", 1), new(obj, "o000100_1", "Move", 2), new(chr, "c1000", "Clm2", 3), new(chr, "c1000", "Hkxpwv", 4)),
                new($"{obj}|o000100_1", new(obj, "o000100", "Move", 5), new(obj, "o000100_1", "Move", 6))
            ]);

            yield return new("unmodified", game,
                [new("game" + obj, "bnd4", New, File(200, "o000100.flver", Model(game, "o000100"))), new("game" + chr, "bnd4", New, File(200, "c1000.flver", Model(game, "c1000")))],
                [new Round(null, []), new Round($"{obj}|o000100", [])]) { AllowsUnmodified = true };

            const string first = "N:/obj/o000100/o000100.flver", second = "N:/obj/o000100/old/o000100.flver";
            yield return new("same_name", game,
                [new("game" + obj, "bnd4", New, File(200, first, Model(game, "first")), File(201, second, Model(game, "second")), File(300, "other", Other()))],
                [new(null, new Op(obj, "o000100", "Move", 1))]) { Open = [$"{obj}|o000100"] };

            const string moved = "N:/elsewhere/";
            yield return new("meanwhile", game,
                [new("game" + chr, "bnd4", New, File(200, folder + "c1000.flver", Model(game, "c1000")), File(500, folder + "c1000.clm2", Cloth(1)), File(600, folder + "c1000.hkxpwv", Pwv(HKXPWV.GameType.DS3)))],
                [new(null, new(chr, "c1000", "Move", 1), new(chr, "c1000", "Clm2", 2), new(chr, "c1000", "Hkxpwv", 3))])
            {
                Meanwhile = [new("project" + chr, "bnd4", Old, File(100, "new", Other()), File(200, moved + "C1000.flver", Model(game, "moved")), File(500, moved + "c1000.clm2", Cloth(3)),
                    File(600, folder + "c1000.hkxpwv", Pwv(HKXPWV.GameType.DS3)))]
            };
        }

        {
            var game = ProjectType.BB;
            const string obj = "/obj/o000200.objbnd.dcx", chr = "/chr/c1000.chrbnd.dcx";
            yield return new("bb", game,
            [
                new("game" + obj, "bnd4", New, File(201, "N:/SPRJ/data/obj/o000200_1.flver", Model(game, "o000200_1")), File(200, "N:/SPRJ/data/obj/o000200.flver", Model(game, "o000200")),
                    File(300, "N:/SPRJ/data/obj/o000200_1.hkx", Hkx(game, "o000200_1"))),
                new("game" + chr, "bnd4", New, File(200, "c1000.flver", Model(game, "c1000")), File(600, "c1000.hkxpwv", Pwv(HKXPWV.GameType.BB)))
            ],
            [new(null, new(obj, "o000200", "Move", 1), new(chr, "c1000", "Hkxpwv", 2))]);
        }

        yield return Sekiro();
        {
            // An EDGE file is named by the number of the object
            const string obj = "/obj/o000110.objbnd.dcx";
            yield return new("no_number", ProjectType.SDT, [new("game" + obj, "bnd4", New, File(200, "object.flver", Model(ProjectType.SDT, "object")))],
                [new(null, new(obj, "object", "Move", 1), new(obj, "object", "NewEdge", 2))]);
        }
        yield return EldenRing();

        {
            var game = ProjectType.ER;
            const string folder = "/asset/aeg/aeg001/", asset = $"{folder}aeg001_061.geombnd.dcx";
            yield return new("grass_meanwhile", game, [new("game" + asset, "bnd4", New, File(200, @"N:\sib\AEG001_061.flver", Model(game, "AEG001_061")))],
                [new(null, new(asset, "AEG001_061", "Move", 1), new(asset, "AEG001_061", "NewGrass", 2))])
                { Meanwhile = [new("project" + asset, "bnd4", New, File(200, @"N:\sib\AEG001_061.flver", Model(game, "AEG001_061")), File(1200, @"N:\sib\AEG001_061.grass", Grass(1)))] };
            // Only the first of two new files is taken. An edit of it is saved afterwards
            yield return new("two_new", game, [new("game" + asset, "bnd4", New, File(200, "AEG001_061.flver", Model(game, "AEG001_061")), File(201, "AEG001_061_1.flver", Model(game, "AEG001_061_1")))],
            [
                new(null, new(asset, "AEG001_061", "NewGrass", 1), new(asset, "AEG001_061_1", "NewGrass", 2)),
                new(null, new Op(asset, "AEG001_061", "Grass", 3))
            ]);
        }

        foreach (var (game, folder, name, compression) in new[]
        {
            (ProjectType.AC6, "/asset/environment/geometry/", "aeg000_100", DCXType.DCX_DFLT_11000_44_9_15), (ProjectType.NR, "/asset/aeg/aeg001/", "aeg001_003", DCXType.DCX_ZSTD)
        })
        {
            var asset = $"{folder}{name}.geombnd.dcx";
            var model = name.ToUpperInvariant();
            yield return new(game.ToString().ToLowerInvariant(), game,
            [
                new("game" + asset, "bnd4", compression, File(200, $@"N:\sib\{model}.flver", Model(game, model)), File(900, $@"N:\sib\{model}.other", Other()), File(1300, "last", Other())),
                new($"game{folder}{name}_h.geomhkxbnd.dcx", "bnd4", compression, File(1, $"N:/sib/{model}_h.hkx", Hkx(game, "high"))),
                new($"game{folder}{name}_l.geomhkxbnd.dcx", "bnd4", compression, File(1, $"N:/sib/{model}_l.hkx", Hkx(game, "low")))
            ],
            [new(null, new(asset, model, "Move", 1), new(asset, model, "NewGrass", 2))]) { IsHigh = game == ProjectType.NR };
        }
    }

    private static Case Sekiro()
    {
        var game = ProjectType.SDT;
        const string map = "/map/m11_00_00_00/m11_00_00_00", obj = "/obj/o000100.objbnd.dcx", bare = "/obj/o000101.objbnd.dcx";
        const string piece = $"{map}_000003.mapbnd.dcx", added = $"{map}_000004.mapbnd.dcx", folder = @"N:\NTC\map\m11_00_00_00\";
        const string objects = "N:/NTC/data/obj/o000100/";
        const string piece4 = folder + @"m11_00_00_00_000004\Model\m11_00_00_00_000004.flver";
        return new("sdt", game,
        [
            new("game" + obj, "bnd4", New, File(200, objects + "o000100.flver", Model(game, "o000100")), File(201, objects + "o000100_1.flver", Model(game, "o000100_1")),
                File(300, objects + "o000100_1.hkx", Hkx(game, "o000100_1")), File(1300, objects + "e000100.edge", Edges(100))),
            // Not in the order of the IDs, and the first ID for an EDGE file is taken
            new("game" + bare, "bnd4", New, File(1300, "taken", Other()), File(1400, "after", Other()), File(200, @"N:\NTC\data\obj\o000101\o000101.flver", Model(game, "o000101")), File(100, "o000101.bin", Other())),
            new("game" + piece, "bnd4", New, File(200, "N:/NTC/m11_00_00_00_000003.flver", Model(game, "000003")), File(1200, "N:/NTC/m11_00_00_00_000003.grass", Grass(1))),
            // The copy in the project is the one that counts
            new("game" + added, "bnd4", New, File(200, piece4, Model(game, "game"))),
            new("project" + added, "bnd4", New, File(1000, "before", Other()), File(200, piece4, Model(game, "project")), File(1500, "after", Other())),
            new($"game{map}.edgebhd", "bxf4", None, File(1, $@"{folder}m11_00_00_00_000003.edge.dcx", Edges(3, New)), File(2, $@"{folder}m11_00_00_00_000099.edge.dcx", Edges(99, New))),
            new("game/map/mapstudio/m11_00_00_00.msb.dcx", "loose", New, File(0, "", Msb())),
            new("project/obj/o999999.objbnd.dcx", "loose", New, File(0, "", Other()))
        ],
        [
            new(null, new(obj, "o000100", "Move", 1), new(obj, "o000100_1", "Move", 2), new(obj, "o000100_1", "Edge", 3), new(bare, "o000101", "NewEdge", 101),
                new(piece, "m11_00_00_00_000003", "Grass", 4), new(added, "m11_00_00_00_000004", "NewGrass", 5)),
            new(null, new(bare, "o000101", "Edge", 6), new(added, "m11_00_00_00_000004", "Grass", 7))
        ])
        {
            IsIndexed = true,
            // Two models have one EDGE file, and the last one in the binder writes it
            Open = [$"{obj}|o000100_1", $"{obj}|o000100", $"{bare}|o000101", $"{piece}|m11_00_00_00_000003", $"{added}|m11_00_00_00_000004"]
        };
    }

    private static Case EldenRing()
    {
        var game = ProjectType.ER;
        const string folder = "/asset/aeg/aeg001/", asset = $"{folder}aeg001_003.geombnd.dcx", bare = $"{folder}aeg001_061.geombnd.dcx", packed = $"{folder}aeg001_062.geombnd.dcx";
        const string piece = "/map/m10/m10_00_00_00/m10_00_00_00_000004.mapbnd.dcx", sib = "N:/GR/data/AEG001/sib/";
        BinderFile[] Asset(string mark) =>
        [
            File(200, sib + "AEG001_003.flver", Model(game, mark)), File(201, sib + "AEG001_003_1.flver", Model(game, mark + "_1")), File(1200, sib + "AEG001_003.grass", Grass(1)),
            File(1201, sib + "AEG001_003_1.grass", Grass(2)), File(2000, sib + "AEG001_003.other", Other())
        ];
        return new("er", game,
        [
            new("game" + asset, "bnd4", New, Asset("game")), new("project" + asset, "bnd4", New, Asset("project")),
            // One model has its collision only in the one for high detail
            new($"game{folder}aeg001_003_l.geomhkxbnd.dcx", "bnd4", New, File(1, sib + "AEG001_003_l.hkx", Hkx(game, "low"))),
            new($"game{folder}aeg001_003_h.geomhkxbnd.dcx", "bnd4", New, File(1, sib + "AEG001_003_h.hkx", Hkx(game, "high")), File(2, sib + "AEG001_003_1_h.hkx", Hkx(game, "high_1"))),
            new("game" + bare, "bnd4", New, File(200, @"N:\GR\data\AEG001\sib\AEG001_061.flver", Model(game, "AEG001_061"))),
            new("game" + packed, "bnd4", New, File(200, sib + "AEG001_062.flver", Model(game, "AEG001_062")), File(1200, sib + "AEG001_062.grass.dcx", Grass(3, New))),
            new("game" + piece, "bnd4", New, File(200, @"N:\GR\m10_00_00_00_000004\Model\m10_00_00_00_000004.flver", Model(game, "000004")))
        ],
        [
            new(null, new(asset, "AEG001_003", "Grass", 1), new(asset, "AEG001_003_1", "Move", 2), new(bare, "AEG001_061", "NewGrass", 3), new(packed, "AEG001_062", "Grass", 4), new(piece, "m10_00_00_00_000004", "NewGrass", 5)),
            new(null, new Op(bare, "AEG001_061", "Grass", 6))
        ]) { IsIndexed = true };
    }

    #endregion

    #region Files

    private static BinderFile File(int id, string name, byte[] data) => new(SoulsFormats.Binder.FileFlags.Flag1, id, name, data);

    private static byte[] Other() => Encoding.ASCII.GetBytes("not a model");

    /// <summary>A triangle, and a node with the name that tells which file it is from.</summary>
    private static byte[] Model(ProjectType game, string mark, DCXType compression = None)
    {
        Vector3[] corners = [Vector3.Zero, Vector3.UnitX, Vector3.UnitZ];
        var vertices = corners.Select(c => new FLVER.Vertex { Position = c, Normal = Vector3.UnitY }).ToList();
        FLVER.LayoutMember position = new(LayoutType.Float3, LayoutSemantic.Position, 0), normal = new(LayoutType.Byte4, LayoutSemantic.Normal, 0);
        List<FLVER.Node> nodes = [new() { Name = mark, Scale = Vector3.One }];
        if (game == ProjectType.DES)
        {
            return new FLVER0
            {
                Header = new() { BigEndian = true, Version = 0x15, Unicode = true, BoundingBoxMax = Vector3.One, VertexIndexSize = 16 },
                Nodes = nodes,
                Materials = [new() { Name = "m", MTD = "m.mtd", Layouts = [new BufferLayout0 { position, normal }], Textures = [new("g_Diffuse", "a.tga")] }],
                Meshes = [new() { Indices = [0, 1, 2], Vertices = vertices }]
            }.Write(compression);
        }
        var version = game switch
        {
            ProjectType.DS1 or ProjectType.DS1R => 0x2000C, ProjectType.DS2S => 0x20010, ProjectType.BB => 0x20013, ProjectType.DS3 => 0x20014, _ => 0x2001A
        };
        return new FLVER2
        {
            Header = new() { Version = version, Unicode = true, BoundingBoxMax = Vector3.One, Unk68 = version >= 0x20010 ? 4 : 1 },
            Skeletons = version >= 0x2001A ? new() : null,
            Nodes = nodes,
            Materials = [new() { Name = "m", MTD = "m.mtd", GXIndex = -1 }],
            BufferLayouts = [[position, normal]],
            Meshes =
            [
                new() { BoneIndices = [0], FaceSets = [new(FLVER2.FaceSet.FSFlags.None, false, true, 0, [0, 1, 2])], VertexBuffers = [new(0)], Vertices = vertices }
            ]
        }.Write(compression);
    }

    private static byte[] Cloth(short value) => new CLM2 { Meshes = [new CLM2.Mesh { Entries = [new CLM2.Mesh.Entry(value, 2)] }] }.Write();

    private static byte[] Pwv(HKXPWV.GameType game)
    {
        var file = new HKXPWV { BoneMapEntries = [new HKXPWV.BoneMapEntry { UnknownValueA = 1, UnknownValueB = 2 }] };
        void Set(string name, object value) => typeof(HKXPWV).GetProperty(name, BindingFlags.NonPublic | BindingFlags.Instance).SetValue(file, value);
        var isDes = game == HKXPWV.GameType.DES;
        typeof(HKXPWV).GetField("Version", BindingFlags.NonPublic | BindingFlags.Instance).SetValue(file, isDes ? 0 : 1);
        Set("Game", game);
        Set("BigEndian", isDes);
        if (isDes)
            Set("DesGroupCounts", new ushort[] { 1, 0, 0, 0, 0, 0 });
        else
        {
            file.AnimBoneEntries = [new HKXPWV.AnimBoneEntry { SkeletonParamID = 3 }];
            file.RagdollBoneEntries = [new HKXPWV.RagdollBoneEntry { RagdollParamID = 4 }];
        }
        return file.Write();
    }

    private static EDGE EdgeFile(int id) => new() { ID = id, Edges = [new EDGE.Edge { V1 = Vector3.One, V2 = Vector3.UnitX, V3 = Vector3.UnitZ, Unk30 = id, Type = EDGE.EdgeType.Hang }] };

    private static byte[] Edges(int id, DCXType compression = None) => EdgeFile(id).Write(compression);

    private static GRASS GrassFile(int value) => new()
    {
        BoundingVolumeHierarchy = [new GRASS.Volume { EndFaceIndex = 1, BoundingBox = new GRASS.BoundingBox(Vector3.Zero, Vector3.One) }],
        Vertices = new[] { Vector3.Zero, Vector3.UnitX, Vector3.UnitZ }.Select(p =>
        {
            var vertex = new GRASS.Vertex { Position = p };
            vertex.GrassDensities[0] = value;
            return vertex;
        }).ToList(),
        Faces = [new GRASS.Face { VertexIndexA = 0, VertexIndexB = 1, VertexIndexC = 2, Normal = Vector3.UnitY }]
    };

    private static byte[] Grass(int value, DCXType compression = None) => GrassFile(value).Write(compression);

    private static byte[] Assets(int distance) => new ACB { Assets = [new ACB.Asset.Model { AbsolutePath = "a", RelativePath = "b", DrawDistance = distance }] }.Write();

    /// <summary>A collision number 3 and three map pieces with it, one of them mirrored and one without a scale. One is of another number.</summary>
    private static byte[] Msb()
    {
        MSBS.Part.MapPiece Piece(string name, string model, Vector3 position, Vector3 rotation, Vector3 scale) => new() { Name = name, ModelName = model, Position = position, Rotation = rotation, Scale = scale };
        var map = new MSBS();
        map.Models.MapPieces.AddRange([new() { Name = "m000003" }, new() { Name = "m000004" }]);
        map.Models.Collisions.AddRange([new() { Name = "h000003" }, new() { Name = "h000004" }]);
        map.Parts.Collisions.AddRange(
        [
            new() { Name = "h000004_0000", ModelName = "h000004" },
            new() { Name = "h000003_0000", ModelName = "h000003", Position = new(10, -2.5f, 3), Rotation = new(0, 33, 0), Scale = Vector3.One },
            new() { Name = "h000003_0001", ModelName = "h000003", Position = new(1, 1, 1) }
        ]);
        map.Parts.MapPieces.AddRange(
        [
            Piece("m000003_0000", "m000003", new(1, 2, 3), new(10, 20, 30), Vector3.One), Piece("m000004_0000", "m000004", Vector3.Zero, Vector3.Zero, Vector3.One),
            Piece("m000003_0001", "m000003", new(-100, 0.5f, 1000), new(0, -170, 5), new(-1, 2, 0.5f)), Piece("m000003_0002", "m000003", Vector3.Zero, Vector3.Zero, Vector3.Zero),
            Piece("m000003_0003", "m000003", Vector3.Zero, Vector3.Zero, new(1, 0, 1))
        ]);
        return map.Write();
    }

    /// <summary>The root has one variant with the name that tells which file it is.</summary>
    private static byte[] Hkx(ProjectType game, string mark)
    {
        var profile = HavokProfile.FromGame(game.ToString());
        var set = HavokFile.ClassSetFor(profile);
        dynamic root = set.Instantiate(set.Registry.GetType("hkRootLevelContainer")).Object;
        var packfile = new HavokPackfileSerializer(set);
        // The older ones are only written in the layout of one that was read
        var isOld = profile.DefaultContainer != HavokContainer.Tagfile && profile.Sdk != HavokSdk.Hk2014;
        if (isOld)
            root = packfile.Read(System.IO.File.ReadAllBytes(Path.Join(Project(), "..", "crates", "sb-havok", "tests", "fixtures", "packfile", game == ProjectType.DES ? "des.hkx" : game == ProjectType.DS1 ? "ds1.hkx" : "ds2.hkx")));
        root.m_namedVariants.Clear();
        dynamic variant = Activator.CreateInstance(((object)root.m_namedVariants).GetType().GetGenericArguments()[0]);
        variant.m_name = mark;
        variant.m_className = "";
        root.m_namedVariants.Add(variant);
        return profile.DefaultContainer == HavokContainer.Tagfile
            ? new HavokTagfileSerializer(set, HavokFile.DialectFor(profile.Sdk)).Write((object)root)
            : packfile.Write((object)root);
    }

    private static void Put(string temp, Source source)
    {
        var path = Path.Join(temp, source.Path);
        Directory.CreateDirectory(Path.GetDirectoryName(path));
        // Without the time it is made
        const string version = "07D7R6";
        var files = source.Files.Select(f => f.Clone()).ToList();
        switch (source.Kind)
        {
            case "bnd3":
                System.IO.File.WriteAllBytes(path, new BND3 { Files = files, Version = version }.Write(source.Compression));
                break;
            case "bnd4":
                System.IO.File.WriteAllBytes(path, new BND4 { Files = files, Version = version }.Write(source.Compression));
                break;
            case "bxf4":
                new BXF4 { Files = files, Version = version }.Write(out var header, out var data);
                System.IO.File.WriteAllBytes(path, header);
                System.IO.File.WriteAllBytes(path.Replace("bhd", "bdt"), data);
                break;
            default:
                var loose = files[0].Bytes;
                System.IO.File.WriteAllBytes(path, source.Compression == None ? loose.ToArray() : DCX.Compress(loose.Span, source.Compression));
                break;
        }
    }

    #endregion

    private static string Project() => typeof(VisualModelBank).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;

    public void Generate(Fixtures fixtures)
    {
        var source = Path.GetFullPath(Path.Join(Project(), "..", "..", "src"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(source, "Smithbox.Data", "Assets"));
        HavokProfile.ResourceFolder = Path.Join(source, "Havok", "Havok.Core", "Res");
        // The names of the files in archives are read from there
        Environment.CurrentDirectory = Path.Join(source, "Smithbox.Data");
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(b => b.AddProvider(new ErrorLog()));
        LOC.Setup();
        LOC.Load();

        foreach (var one in Cases())
        {
            Console.Error.WriteLine($"-- {one.Name}");
            var temp = Directory.CreateTempSubdirectory("VisualModelBank").FullName;
            try
            {
                fixtures.Json($"model_core/bank/{one.Name}.json", Run(one, temp));
            }
            finally
            {
                Directory.Delete(temp, true);
            }
        }
    }

    private static object Run(Case one, string temp)
    {
        Directory.CreateDirectory(Path.Join(temp, "game"));
        Directory.CreateDirectory(Path.Join(temp, "project"));
        foreach (var file in one.Files)
            Put(temp, file);
        var inputs = Read(temp);

        CFG.Current.Viewport.CurrentHavokCollisionType = one.IsHigh ? HavokCollisionType.High : HavokCollisionType.Low;
        CFG.Current.ModelEditor.ModelEditor_Allow_Unmodified_Save = one.AllowsUnmodified;
        var entry = Open(one.Game, temp);
        var bank = entry.Handler.ModelData.PrimaryBank;
        var locator = entry.Locator;
        var lists = new (string Name, FileDictionary Files, Dictionary<FileDictionaryEntry, ModelContainerWrapper> Containers)[]
        {
            ("MapPieces", locator.MapPieceFiles, bank.MapPieces), ("Characters", locator.ChrFiles, bank.Characters), ("Assets", locator.AssetFiles, bank.Assets),
            ("Parts", locator.PartFiles, bank.Parts), ("Collisions", locator.CollisionFiles, bank.Collisions)
        };
        object Sidecars() => one.IsIndexed ? lists.ToDictionary(l => l.Name, l => Index(entry, l.Files, l.Name == "MapPieces")) : null;
        var sidecars = Sidecars();

        // The game's lists have thousands of files that aren't here
        bool IsHere(string path) => inputs.ContainsKey("game" + path) || inputs.ContainsKey("project" + path);
        var here = lists.SelectMany(l => l.Containers.Values.Where(c => IsHere(c.Path)).Select(c => (List: l.Name, Container: c))).ToArray();
        foreach (var (_, container) in here)
        {
            container.PopulateModelList();
            // Elsewhere than on Windows a backslash isn't between folders, so the names have all of it. C# itself looks for
            // backslashes when it adds a file; those binders have one model, which C# finds under any name. The others have `/`
            foreach (var model in container.Models)
                model.Name = model.Name[(model.Name.LastIndexOf('\\') + 1)..];
        }
        var containers = here.Select(h => new { h.List, h.Container.Path, h.Container.Name, Map = h.Container.MapID, Models = h.Container.Models.Select(m => m.Name).ToArray() }).ToArray();

        ModelWrapper Find(string path, string name)
        {
            var container = here.First(h => h.Container.Path == path).Container;
            var model = container.Models.FirstOrDefault(m => m.Name == name);
            if (model == null)
                container.Models.Add(model = new ModelWrapper(container, name));
            return model;
        }
        string Key(ModelWrapper model) => $"{model.Parent.Path}|{model.Name}";

        var open = one.Open?.Select(key => Find(key.Split('|')[0], key.Split('|')[1])).ToList()
            ?? here.SelectMany(h => h.Container.Models).ToList();
        foreach (var model in open)
        {
            model.LoadForEdit();
            if (model.EdgeInCollisionSpace)
                typeof(ModelWrapper).GetMethod("ResolveEdgePlacements", BindingFlags.NonPublic | BindingFlags.Instance).Invoke(model, null);
        }
        var loaded = open.Select(model => Dump(Key(model), model)).ToArray();

        foreach (var file in one.Meanwhile)
            Put(temp, file);
        var meanwhile = Changes(inputs, temp, out var before);

        var rounds = new List<object>();
        foreach (var round in one.Rounds)
        {
            foreach (var op in round.Ops)
            {
                var model = Find(op.Path, op.Name);
                Apply(model, op);
                model.IsDirty = true;
            }
            var edited = Sidecars();
            if (round.Only == null)
                bank.SaveAllModels(true);
            else
                bank.SaveModels([open.First(m => Key(m) == round.Only)], true);
            var saved = Changes(before, temp, out before);
            rounds.Add(new
            {
                round.Only,
                Edits = round.Ops.Select(o => new { Model = $"{o.Path}|{o.Name}", o.Kind, o.Value }).ToArray(),
                Sidecars = edited,
                Saved = saved,
                Unsaved = open.Where(m => m.IsDirty).Select(Key).ToArray()
            });
        }
        return new
        {
            one.Game,
            one.IsHigh,
            one.AllowsUnmodified,
            Files = inputs,
            // A file that is in two archives is listed twice, and only once in Rust
            Counts = lists.ToDictionary(l => l.Name, l => l.Containers.Values.DistinctBy(c => c.Path.ToLowerInvariant()).Count()),
            Containers = containers,
            Sidecars = sidecars,
            Models = loaded,
            Meanwhile = meanwhile,
            Rounds = rounds
        };
    }

    private static ProjectEntry Open(ProjectType game, string temp)
    {
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game") }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Locator = new ProjectFileLocator(entry);
        entry.Locator.Initialize(null, true).Wait();
        entry.Handler = new ProjectEditorHandler(entry);
        var data = entry.Handler.ModelData = new ModelData(entry);
        data.PrimaryBank = new("Primary", entry, entry.VFS.FS);
        data.PrimaryBank.Setup().Wait();
        return entry;
    }

    /// <summary>The files of a list that have an EDGE or GRASS file.</summary>
    private static object Index(ProjectEntry entry, FileDictionary files, bool isMapPieces)
    {
        var index = entry.Handler.ModelData.SidecarIndex.Get(files, isMapPieces);
        while (!index.Finished)
            Thread.Sleep(1);
        string[] With(ModelSidecarKind kind) => files.Entries.Where(e => entry.Handler.ModelData.SidecarIndex.Has(index, e, kind)).Select(e => e.Path).ToArray();
        return new { Edge = With(ModelSidecarKind.Edge), Grass = With(ModelSidecarKind.Grass) };
    }

    private static object Dump(string key, ModelWrapper model)
    {
        static string Data<T>(SoulsFile<T> file) where T : SoulsFile<T>, new()
        {
            if (file == null)
                return null;
            var bytes = file.Write();
            return Convert.ToHexString((DCX.Is(bytes) ? DCX.Decompress(bytes) : bytes).Span);
        }
        static float[] Numbers(Matrix4x4 m) => [m.M11, m.M12, m.M13, m.M14, m.M21, m.M22, m.M23, m.M24, m.M31, m.M32, m.M33, m.M34, m.M41, m.M42, m.M43, m.M44];
        return new
        {
            Model = key,
            Mark = model.FLVER.Nodes[0].Name,
            Vanilla = model.ReadVanillaFlver()?.Nodes[0].Name,
            Clm2 = Data(model.CLM2),
            Hkxpwv = Data(model.HKXPWV),
            Edge = Data(model.EDGE),
            Grass = Data(model.GRASS),
            Acb = Data(model.ACB),
            IsEdgeOfMap = model.EdgeInCollisionSpace,
            Collision = model.HasCollision ? new
            {
                Name = model.HKX_Name,
                Binder = model.HKX_BinderName,
                Mark = model.HKX_ReadFailed ? null : (string)((dynamic)model.HKX_Document.Root).m_namedVariants[0].m_name
            } : null,
            EdgePlacements = (model.EdgePlacements ?? []).Select(p => new { MapPiece = p.MapPiecePartName, Collision = p.CollisionPartName, ToModel = Numbers(p.CollisionToModel) }).ToArray()
        };
    }

    /// <summary>The Rust test makes the same changes.</summary>
    private static void Apply(ModelWrapper model, Op op)
    {
        switch (op.Kind)
        {
            case "Move": model.FLVER.Nodes[0].Translation = new Vector3(op.Value, 0, 0); break;
            case "Dummy": model.FLVER.Dummies.Add(new FLVER.Dummy { ReferenceID = (short)op.Value }); break;
            case "Clm2": model.CLM2.Meshes[0].Entries[0].Unk00 = (short)op.Value; break;
            case "Hkxpwv": model.HKXPWV.BoneMapEntries[0].UnknownValueA = op.Value; break;
            case "Edge": model.EDGE.Edges[0].Unk30 = op.Value; break;
            case "Grass": model.GRASS.Vertices[0].GrassDensities[0] = op.Value; break;
            case "Acb": ((ACB.Asset.Model)model.ACB.Assets[0]).DrawDistance = op.Value; break;
            case "NewEdge": model.SetCreatedEdgeFile(EdgeFile(op.Value)); break;
            case "NewGrass": model.SetCreatedGrassFile(GrassFile(op.Value)); break;
            default: throw new ArgumentException(op.Kind);
        }
    }

    private static SortedDictionary<string, string> Read(string folder) => new(Directory.GetFiles(folder, "*", SearchOption.AllDirectories)
        .Select(f => (Path: Path.GetRelativePath(folder, f).Replace('\\', '/'), File: f)).Where(f => !f.Path.EndsWith(".prev"))
        .ToDictionary(f => f.Path, f => Convert.ToBase64String(System.IO.File.ReadAllBytes(f.File))), StringComparer.Ordinal);

    private static Dictionary<string, string> Changes(SortedDictionary<string, string> before, string temp, out SortedDictionary<string, string> now)
    {
        now = Read(temp);
        return now.Where(f => before.GetValueOrDefault(f.Key) != f.Value).ToDictionary();
    }

    /// <summary>Shows what C# couldn't read or save. Some cases are meant to have such files.</summary>
    private sealed class ErrorLog : ILoggerProvider, ILogger
    {
        public ILogger CreateLogger(string name) => this;
        public IDisposable BeginScope<T>(T state) => null;
        public bool IsEnabled(LogLevel level) => level >= LogLevel.Warning;
        public void Log<T>(LogLevel level, EventId id, T state, Exception error, Func<T, Exception, string> format)
        {
            if (IsEnabled(level))
                Console.Error.WriteLine($"{format(state, error)} {error?.Message}");
        }
        public void Dispose() { }
    }
}
