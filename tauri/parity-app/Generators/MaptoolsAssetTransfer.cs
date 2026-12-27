using System.Globalization;
using System.Reflection;
using System.Text;
using Andre.IO.VFS;
using SoulsFormats;
using Binder = SoulsFormats.Binder;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.MapEditor;
using StudioCore.Interface;

namespace Smithbox.Parity.MaptoolsAssetTransferFixtures;

/// <summary>
/// Made-up map pieces, objects and map texture binders of Dark Souls III and II: which textures a scan finds missing, and what
/// a map piece is under another name.
/// </summary>
public sealed class MaptoolsAssetTransfer : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(MaptoolsAssetTransfer).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = assets;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(assets, "Assets"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        LOC.Setup();
        LOC.Load();

        Scan(fixtures, "ds3", ProjectType.DS3, "m30", Ds3Files(), [
            Piece("m30_00_00_00", "000500", 3), Piece("m30_00_00_00", "000501", 1), Piece("m30_00_00_00", "000599", 1),
            new("o000100", true, "/obj/o000100.objbnd.dcx", "o000100", ["o000100_0000"]),
            new("o000199", true, null, "o000199", ["o000199_0000", "o000199_0001"]),
        ]);
        Scan(fixtures, "ds2", ProjectType.DS2S, "m10_02_00_00", Ds2Files(), [
            new("m0001", false, "/model/map/m10_02_00_00.mapbhd", "m0001", ["a"]),
            new("m0002", false, "/model/map/m10_02_00_00.mapbhd", "m0002", ["b"]),
            new("m0009", false, "/model/map/m10_02_00_00.mapbhd", "m0009", ["c"]),
        ]);
        Rename(fixtures);
    }

    private static TextureTransferModel Piece(string map, string number, int parts) =>
        new($"m{number}", false, $"/map/{map}/{map}_{number}.mapbnd.dcx", $"{map}_{number}", [.. Enumerable.Range(0, parts).Select(i => $"m{number}_{i:0000}")]);

    private static void Scan(Fixtures fixtures, string name, ProjectType game, string key, Dictionary<string, byte[]> files, List<TextureTransferModel> models)
    {
        var folder = Directory.CreateTempSubdirectory("asset-transfer").FullName;
        foreach (var (path, data) in files)
        {
            var target = Path.Join(folder, path);
            Directory.CreateDirectory(Path.GetDirectoryName(target)!);
            File.WriteAllBytes(target, data);
            fixtures.Bytes($"asset_transfer/{name}{path}", data);
        }
        var fs = new RealVirtualFileSystem(folder, true);
        // One without its file
        var binders = files.Keys.Where(path => path.EndsWith("tpfbhd")).Order(StringComparer.Ordinal).Append(game == ProjectType.DS3 ? "/map/m30/m30_0003.tpfbhd" : null).Where(path => path != null).ToList();
        var result = MapTextureTransferScan.Run(new(game, fs, key, binders, models), CancellationToken.None, (_, _, _) => { });
        fixtures.Json($"asset_transfer/{name}.json", new
        {
            Binders = binders,
            Models = models.Select(m => new { m.ModelName, m.ContainerPath, m.InnerName, Parts = m.PartNames.Count }),
            result.TargetKey, result.TargetBinders, result.ModelCount, result.UsedCount, result.PresentCount, result.OwnTpfCount,
            Missing = result.Missing.Select(m => new { m.Name, m.Sources, TexturePaths = m.TexturePaths.ToList(), m.UsedBy }),
            NotFound = result.NotFound.Select(m => new { m.Name, m.TexturePath, m.UsedBy }),
            result.Problems,
        });
        Directory.Delete(folder, true);
    }

    private static Dictionary<string, byte[]> Ds3Files()
    {
        var files = new Dictionary<string, byte[]>();
        void Pack(string path, params string[] names)
        {
            var binder = new BXF4 { Version = "07D7R6" };
            foreach (var name in names)
                binder.Files.Add(new BinderFile(Binder.FileFlags.Flag1, binder.Files.Count, $"{name}.tpf.dcx", Tpf(DCX.Type.DCX_DFLT_10000_44_9, name)));
            binder.Write(out var bhd, out var bdt);
            files[$"{path}.tpfbhd"] = bhd;
            files[$"{path}.tpfbdt"] = bdt;
        }
        Pack("/map/m30/m30_0000", "m30_wall_a", "m30_wall_n");
        Pack("/map/m30/m30_0001", "m30_roof_a");
        Pack("/map/m30/m30_0002");
        Pack("/map/m31/m31_0000", "m31_Tree_a", "m31_Tree_a_l", "m_shared_a", "m31_tree_n");
        Pack("/map/m32/m32_0000", "m_shared_a", "m_shared_a_l", "m32_z_a");
        files["/map/m32/m32_0001.tpfbhd"] = "nothing"u8.ToArray();
        files["/map/m30_00_00_00/m30_00_00_00_000500.mapbnd.dcx"] = Bnd("m30_00_00_00_000500",
            Flver(@"N:\FDP\data\Model\map\m30\tex\m30_wall_a.tif", @"N:\FDP\data\Model\map\M31\tex\M31_Tree_a.tif", "", @"N:\FDP\data\Model\map\m32\tex\m_shared_a.tif", @"N:\FDP\data\Other\tex\SYSTEX_DummyLight.tif"));
        files["/map/m30_00_00_00/m30_00_00_00_000501.mapbnd.dcx"] = Bnd("m30_00_00_00_000501",
            Flver(@"N:\FDP\data\Model\map\m31\tex\m_shared_a.dds", @"n:\fdp\data\model\map\m31\tex\m31_tree_a.tif", "m32_Z_a.tga", @"N:\FDP\data\Model\map\m30\tex\m30_wall_n.tif", @"N:\x\lightmap_01.tif"));
        files["/obj/o000100.objbnd.dcx"] = Bnd("o000100",
            Flver(@"N:\FDP\data\Model\obj\o00\o000100\tex\o000100_a.tif", @"N:\FDP\data\Model\map\m31\tex\m31_tree_n.tif", @"N:\FDP\data\Model\map\m31\tex\m31_tree_a.tif"),
            Tpf(DCX.Type.None, "o000100_a", "m31_Tree_n"));
        // For copies of parts from another map
        files["/map/m31_00_00_00/m31_00_00_00_000500.mapbnd.dcx"] = Bnd("m31_00_00_00_000500",
            Flver(@"N:\FDP\data\Model\map\m31\tex\M31_Tree_a.tif", @"N:\FDP\data\Model\map\m31\tex\m31_tree_n.tif", @"N:\x\lightmap_02.tif"));
        return files;
    }

    private static Dictionary<string, byte[]> Ds2Files()
    {
        var files = new Dictionary<string, byte[]>();
        void Pack(string path, string extension, params (string Name, byte[] Data)[] entries)
        {
            var binder = new BXF4 { Version = "07D7R6" };
            foreach (var (name, data) in entries)
                binder.Files.Add(new BinderFile(Binder.FileFlags.Flag1, binder.Files.Count, name, data));
            binder.Write(out var bhd, out var bdt);
            files[$"{path}.{extension}bhd"] = bhd;
            files[$"{path}.{extension}bdt"] = bdt;
        }
        Pack("/model/map/t10_02_00_00", "tpf", ("a.tpf", Tpf(DCX.Type.None, "a")));
        Pack("/model/map/t10_04_00_00", "tpf", ("b.tpf", Tpf(DCX.Type.None, "b")), ("c.tpf", Tpf(DCX.Type.None, "c")));
        Pack("/model/map/t10_10_00_00", "tpf", ("b.tpf", Tpf(DCX.Type.None, "b")));
        Pack("/model/map/m10_02_00_00", "map",
            ("m0001.flv.dcx", DCX.Compress(Flver(@"N:\x\map\m10_10_00_00\tex\b.tif", "a.tif"), DCX.Type.DCX_DFLT_10000_44_9)),
            ("m0002.flv", Flver(@"N:\x\map\m10\tex\b.tif", "c.tif", "d.tif")));
        return files;
    }

    private static void Rename(Fixtures fixtures)
    {
        const string stem = "m30_00_00_00_000500";
        var text = $"x{stem} {stem}_S {stem.ToUpperInvariant()}. {stem}0 {stem}é {stem}";
        var flver = Flver($@"N:\FDP\data\Model\map\m30_00_00_00\{stem}\tex\a.tif", $"{stem}_1.tif");
        var plain = Encoding.ASCII.GetBytes(text).Concat(Encoding.Unicode.GetBytes(text)).Append((byte)'0').ToArray();
        byte[] Old()
        {
            var binder = new BND3 { Version = "07D7R6" };
            binder.Files.Add(new BinderFile(Binder.FileFlags.Flag1, 0, $@"N:\map\M30_00_00_00\{stem.ToUpperInvariant()}.flver", flver));
            binder.Files.Add(new BinderFile(Binder.FileFlags.Flag1, 1, $"{stem}_{stem}.txt", plain));
            return binder.Write();
        }
        var cases = new Dictionary<string, byte[]>
        {
            ["loose"] = plain,
            ["flver"] = DCX.Compress(flver, DCX.Type.DCX_DFLT_10000_44_9),
            ["bnd4"] = Bnd(stem, flver, DCX.Compress(plain, DCX.Type.DCX_DFLT_10000_44_9)),
            ["bnd3"] = Old(),
        };
        foreach (var (name, data) in cases)
        {
            foreach (var (what, to) in new[] { ("same", "m31_00_00_00_ABCDEF"), ("longer", "m31_00_00_00_00000500") })
            {
                var renamed = MapPieceRename.Rename(data, stem, to, "m30_00_00_00", "m31_00_00_00");
                fixtures.Bytes($"asset_transfer/rename/{name}.bin", data);
                // Without the compression, which other libraries do otherwise
                fixtures.Bytes($"asset_transfer/rename/{name}.{what}.bin", DCX.Is(renamed) ? DCX.Decompress(renamed).ToArray() : renamed);
            }
        }
    }

    private static byte[] Bnd(string name, params byte[][] contents)
    {
        var binder = new BND4 { Version = "07D7R6", Compression = DCX.Type.DCX_DFLT_10000_44_9 };
        foreach (var data in contents)
        {
            var extension = contents[0] == data ? "flver" : "tpf";
            binder.Files.Add(new BinderFile(Binder.FileFlags.Flag1, binder.Files.Count, $@"N:\FDP\data\INTERROOT_win64\map\{name[..Math.Min(12, name.Length)]}\{name}\{name}.{extension}", data));
        }
        return binder.Write();
    }

    private static byte[] Flver(params string[] textures)
    {
        var flver = new FLVER2 { Skeletons = new FLVER2.SkeletonSet() };
        flver.Header.Version = 0x20014;
        flver.Header.Unk68 = 4;
        foreach (var half in new[] { textures.Take(2), textures.Skip(2) })
        {
            var material = new FLVER2.Material { Name = "a", MTD = "a.mtd", GXIndex = -1 };
            foreach (var path in half)
                material.Textures.Add(new FLVER2.Texture { ParamName = "g_DiffuseTexture", Path = path });
            flver.Materials.Add(material);
        }
        return flver.Write();
    }

    private static byte[] Tpf(DCX.Type compression, params string[] names)
    {
        var tpf = new TPF { Compression = compression, Encoding = 1, Flag2 = 3 };
        foreach (var name in names)
            tpf.Textures.Add(new TPF.Texture(name, 0, 0, Dds((byte)name.Length), TPF.TPFPlatform.PC));
        return tpf.Write();
    }

    /// <summary>One pixel of R8G8B8A8.</summary>
    private static byte[] Dds(byte red)
    {
        var dds = new byte[132];
        foreach (var (at, value) in new (int, uint)[]
                 { (4, 124), (8, 0x1007), (12, 1), (16, 1), (76, 32), (80, 0x41), (88, 32), (92, 0xFF), (96, 0xFF00), (100, 0xFF0000), (104, 0xFF000000), (108, 0x1000) })
            BitConverter.GetBytes(value).CopyTo(dds, at);
        "DDS "u8.CopyTo(dds);
        dds[128] = red;
        return dds;
    }
}
