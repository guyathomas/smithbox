using System.Numerics;
using System.Text.Json;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Port;
using static SoulsFormats.FLVER;

namespace Smithbox.Parity;

/// <summary>Small, hand-built project for the actual map-port stages. No game files or Oodle needed.</summary>
public sealed class MaptoolsPort : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    public void Generate(Fixtures fixtures)
    {
        CFG.Current ??= new CFG();
        var folder = Directory.CreateTempSubdirectory("smithbox-port-");
        var assets = Path.Join(fixtures.Directory, "..", "..", "..", "..", "..", "src", "Smithbox.Data", "Assets", "Game Port");
        T Config<T>(string name) => JsonSerializer.Deserialize<T>(File.ReadAllText(Path.Join(assets, name)));
        PortGame Open(ProjectType game)
        {
            var project = Directory.CreateDirectory(Path.Join(folder.FullName, game.ToString()));
            return PortGame.Open(new ProjectDescriptor { ProjectType = game, ProjectPath = project.FullName });
        }

        try
        {
            using (var source = Open(ProjectType.DS3))
            using (var target = Open(ProjectType.ER))
            {
                source.Write("/mtd/mtd.mtdbnd.dcx", new BND4 { Version = "07D7R6" }.Write());
                var manifest = new PortManifest();
                var config = Config<PortConfig>("DS3_ER/Materials.json");
                var pieces = new PortPieces(config, source, target, manifest, new PortLog(), "m10_00_00_00", "m12_01_00_00");
                var original = Sample().Write();
                fixtures.Bytes("port/ds3.flver", original);
                var flver = pieces.ReadSource(original);
                var converted = pieces.Convert(flver, "m10_00_00_00_000010", "m12_01_00_00_900000", out var fixes);
                PortFlverEr.Normalize(flver);
                var er = flver.Write();
                fixtures.Bytes("port/er.flver", er);
                fixtures.Bytes("port/stone.matbin", converted[0].Matbin.Write());
                fixtures.Json("port/ds3-manifest.json", manifest);

                var nr = FLVER2.Read(er);
                var layouts = Config<NrLayoutConfig>("ER_NR/Layouts.json");
                new ErNrFlver(layouts, ErNrGame.NR).Convert(nr, _ => converted[0].Shader, false);
                fixtures.Bytes("port/nr.flver", nr.Write());
                var back = FLVER2.Read(nr.Write());
                layouts = Config<NrLayoutConfig>("NR_ER/Layouts.json");
                new ErNrFlver(layouts, ErNrGame.ER).Convert(back, _ => converted[0].Shader, false);
                fixtures.Bytes("port/er-again.flver", back.Write());
                fixtures.Json("port/piece.json", new { converted[0].Shader, converted[0].Name, Binder = pieces.Matbins.Values.Single().BinderName });
            }

            using (var source = Open(ProjectType.SDT))
            using (var target = Open(ProjectType.ER))
            {
                var material = new MTD
                {
                    ShaderPath = @"N:\M[Multiple].fx",
                    Params = [
                        new("GXFT_SATStaticSwitch", MTD.ParamType.Int, 20),
                        new("Graph_snp_0_float3_0", MTD.ParamType.Float3, new[] { 1f, .125f, .75f }),
                        new("Graph_snp_0_float3_7", MTD.ParamType.Float3, new[] { 0f, 1f, 0f }),
                        new("Graph_snp_0_float_4", MTD.ParamType.Float, 1.5f),
                        new("Graph_snp_0_float_29", MTD.ParamType.Float, 2f)
                    ]
                };
                var mtd = material.Write();
                fixtures.Bytes("port/graph.mtd", mtd);
                source.Write("/mtd/mtd.mtdbnd.dcx", new BND4 { Version = "07D7R6",
                    Files = [new(Binder.FileFlags.Flag1, 3, @"N:\paint.mtd", mtd)] }.Write());
                var config = Config<PortConfig>("SDT_ER/Materials.json");
                var manifest = new PortManifest();
                var log = new PortLog();
                var shared = new PortPieces(config, source, target, manifest, log, "m10_00_00_00", "m12_01_00_00");
                var converter = new PortPiecesSdt(config, shared, manifest, log, "m12_01_00_00");
                var sample = Sample();
                sample.Materials[0].MTD = @"N:\paint.mtd";
                sample.Materials[0].Textures = new[] { (8, "AlbedoMap"), (5, "AlbedoMap"), (12, "AlbedoMap"),
                        (3, "NormalMap"), (4, "NormalMap"), (9, "BlendMask") }
                    .Select(t => new FLVER2.Texture { ParamName = $"Graph_snp_Texture2D_{t.Item1}_{t.Item2}",
                        Path = $@"N:\stone{t.Item1}_a.tga", TilingScale = new Vector2(t.Item1, 1) }).ToList();
                sample.BufferLayouts[0][2] = new(LayoutType.Short2, LayoutSemantic.UV, 0);
                sample.BufferLayouts[0].Add(new(LayoutType.UByte4Norm, LayoutSemantic.UV, 1));
                sample.BufferLayouts[0].Add(new(LayoutType.UByte4Norm, LayoutSemantic.UV, 5));
                foreach (var v in sample.Meshes[0].Vertices)
                    v.UVs = [v.Position, new Vector3(.5f, .4f, 0), Vector3.Zero, new Vector3(0, .5f, 0), Vector3.Zero];
                var sdt = sample.Write();
                fixtures.Bytes("port/sdt.flver", sdt);
                var model = FLVER2.Read(sdt);
                var result = converter.Convert(model, "m10_00_00_00_000010", "m12_01_00_00_900000");
                fixtures.Bytes("port/sdt-er.flver", model.Write());
                fixtures.Bytes("port/paint.matbin", result[0].Matbin.Write());
                fixtures.Json("port/sdt-manifest.json", manifest);
            }

            {
                const string color = "Graph_snp_Texture2D_1_AlbedoMap_0";
                var src = new MATBIN { ShaderPath = @"N:\M[AMSN_V][variant].spx", SourcePath = @"N:\mtd\Map_m10_00\matxml\stone.matxml",
                    Params = [new() { Name = "mix", Type = MATBIN.ParamType.Float, Value = .75f }],
                    Samplers = [
                        new() { Type = color, Path = @"N:\AET253_400_a.tif", Unk14 = new(2, 4) },
                        new() { Type = "Texture2DArray_11_DetailNormal", Path = "AET211_213_n.tif" },
                        new() { Type = "Texture2D_24_SpecialNormal", Path = "AET253_400_n.tif" }
                    ] };
                var dst = new MATBIN { ShaderPath = @"W:\M[AMSN_V].spx", SourcePath = @"W:\CL\data\Material\mtd\Map_m20_00\matxml\rock.matxml",
                    Params = [new() { Name = "mix", Type = MATBIN.ParamType.Float, Value = .25f }],
                    Samplers = [new() { Type = color }, new() { Type = "Target_Texture2D_99_NormalMap_0" }] };
                var manifest = new PortManifest();
                var port = new ErNrMaterials(ErNrGame.ER, ErNrGame.NR,
                    new Dictionary<string, MATBIN> { ["stone"] = src }, new Dictionary<string, MATBIN> { ["rock"] = dst },
                    null, ["/asset/aet/aet900/aet900_102.tpf.dcx"], manifest.AetIds, -1);
                port.Port("stone.matxml");
                manifest.AetGroup = port.AetGroup;
                fixtures.Bytes("port/source.matbin", src.Write());
                fixtures.Bytes("port/donor.matbin", dst.Write());
                fixtures.Bytes("port/target.matbin", port.Matbins.Values.Single().Matbin.Write());
                fixtures.Json("port/nr-manifest.json", manifest);
            }

            {
                // Re-use CollisionShapes' generated systems to exercise both physics conversions.
                byte[] Read(string name) => File.ReadAllBytes(Path.Join(fixtures.Directory, "..", "..", "..", "sb-collision", "tests", "fixtures", "shapes", name + ".hkx"));
                var dynamicDoc = Havok.Files.HavokFile.Read(Read("er"), Havok.HavokProfile.ER);
                var system = dynamicDoc.Objects.OfType<Havok.hk2018.hknpPhysicsSystemData>().First();
                system.m_bodyCinfos = [system.m_bodyCinfos[2]];
                system.m_bodyCinfos[0].m_dragProperties = new();
                system.m_motionProperties = [new()];
                system.m_materials = [new()];
                var dynamicHkx = Havok.Files.HavokFile.Write(dynamicDoc);
                fixtures.Bytes("port/er-asset.hkx", dynamicHkx);
                var data = Path.Join(folder.FullName, "install");
                void Store(string path, string name, byte[] bytes)
                {
                    var file = Path.Combine(data, path.TrimStart('/'));
                    Directory.CreateDirectory(Path.GetDirectoryName(file));
                    File.WriteAllBytes(file, new BND4 { Version = "07D7R6", Files = [new(Binder.FileFlags.Flag1, 301, name, bytes)] }.Write());
                }
                Store(PortPhysics.DynamicTemplateBinder, "asset_1_L.hkx", dynamicHkx);
                Store(PortPhysics.StaticTemplateBinder, "asset_L.hkx", Read("er_new"));
                var cwd = Environment.CurrentDirectory;
                try
                {
                    // Andre's ER archive reader looks up the UXM dictionary relative to the working directory.
                    Environment.CurrentDirectory = Path.GetFullPath(Path.Join(assets, "..", ".."));
                    using var game = PortGame.Open(new ProjectDescriptor { ProjectType = ProjectType.ER, ProjectPath = Path.Join(folder.FullName, "ER"), DataPath = data });
                    var stats = new PortObjectStats();
                    foreach (var (file, profile, settings) in new[] { ("ds3", Havok.HavokProfile.DS3, "DS3_ER"),
                        ("bb", Havok.HavokProfile.BB, "BB_ER"), ("ds1r_new", Havok.HavokProfile.DS1R, "DS1R_ER") })
                    {
                        var converter = new PortPhysics(game, Config<HitMaterialConfig>($"{settings}/HitMaterials.json"), new PortLog(), profile);
                        var bytes = converter.Convert(Read(file), name => $"fragment_{name}", null, file, stats);
                        fixtures.Bytes($"port/{file}-asset.hkx", bytes);
                    }
                }
                finally
                {
                    Environment.CurrentDirectory = cwd;
                }
            }

            var roles = new[] { "g_Diffuse", "g_SpecularTexture2", "g_Bumpmap3", "g_Diffuse_2", "g_DetailNormal", "mask01", "blend2", "Lightmap", "normal_2", "shininess" };
            var filter = new PortHitFilter();
            var mapped = Enumerable.Range(0, 32).Select(i => filter.ToEr((byte)i)).ToArray();
            fixtures.Json("port/filters.json", new
            {
                roles = PortRoles.Rank(roles).Select(e => new { e.Type, e.Role, e.Rank }).ToArray(),
                mapped = mapped.Select(b => (int)b).ToArray(), summary = filter.Summary(),
            });
        }
        finally
        {
            folder.Delete(true);
        }
    }

    private static FLVER2 Sample()
    {
        var vertices = new List<Vertex>();
        foreach (var p in new[] { Vector3.Zero, Vector3.UnitX, Vector3.UnitZ })
        {
            var vertex = new Vertex { Position = p, Normal = Vector3.UnitY };
            vertex.UVs.Add(new Vector3(22 + p.X, -21 + p.Z, 0));
            vertices.Add(vertex);
        }
        return new FLVER2
        {
            Header = new() { Version = 0x20014, Unicode = true, BoundingBoxMax = Vector3.One, Unk68 = 4 },
            Nodes = [new() { Name = "m10_00_00_00_000010", Scale = Vector3.One }],
            Materials = [new() { Name = "Stone", MTD = @"N:\M[AMSN].mtd", GXIndex = -1, Textures = [
                new() { ParamName = "g_Diffuse", Path = @"N:\stone_a.tga", TilingScale = Vector2.One },
                new() { ParamName = "g_Bumpmap", Path = @"N:\stone_n.tga", TilingScale = Vector2.One }
            ] }],
            BufferLayouts = [[new(LayoutType.Float3, LayoutSemantic.Position, 0), new(LayoutType.Byte4, LayoutSemantic.Normal, 0), new(LayoutType.Float2, LayoutSemantic.UV, 0)]],
            Meshes = [new() { BoneIndices = [0], FaceSets = [new(FLVER2.FaceSet.FSFlags.None, false, true, 0, [0, 1, 2])], VertexBuffers = [new(0)], Vertices = vertices }]
        };
    }
}
