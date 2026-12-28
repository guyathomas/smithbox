using System.Numerics;
using SoulsFormats;
using StudioCore.Editors.MapEditor;

namespace Smithbox.Parity;

public sealed class MaptoolsLightShell : IFixtureGenerator
{
    public string Crate => "ed-maptools";
    private const string OldMap = "m30_00_00_00";
    private const string OldStem = OldMap + "_999992";
    private const string Texture = "m99_light";
    private static BinderFile Entry(int id, string name, byte[] data) => new(Binder.FileFlags.Flag1, id, name, data);

    public void Generate(Fixtures fixtures)
    {
        byte[] Asset(string path) => File.ReadAllBytes(Path.Combine(fixtures.Directory, "../../../sb-assets/tests/fixtures", path));
        void Record(string name, byte[] data) => fixtures.Bytes("light-shell/" + name, data);
        List<Vector3> triangles =
        [
            new(-1, 4, 3), new(1, 4, 3), new(1, 2, 3),
            new(0, 1, 2), new(0, 1, 2), new(0, 1, 2),
            new(-3, 5, 3), new(-3, 5, 1), new(-3, 0, 3)
        ];

        void Build(string file, byte[] input, string area, bool albedo, bool plain)
        {
            Record(file + ".before", input);
            var shell = LightShellFiles.Open(input);
            if (shell == null || LightShellFiles.HasPlainMaterial(shell) != plain)
                throw new InvalidDataException("Unexpected material choice in " + file);
            Record(file + ".after", LightShellFiles.Build(shell, triangles, OldStem, area + "_100001", OldMap, area,
                albedo ? Texture : null));
        }

        var old = FLVER0.Read(Asset("flver0/14_be.bin"));
        old.Meshes[0].Dynamic = 0;
        old.Nodes[0].Name = OldStem.ToUpperInvariant();
        Build("legacy", old.Write(), "m99_00_00_00", true, true);

        FLVER2.Texture Tex(string param, string path) => new(param, path, Vector2.One,
            FLVER2.Texture.TilingType.Repeat, FLVER2.Texture.TilingType.Repeat, 0, 0, 0);

        byte[] Modern(string version, string name, bool second)
        {
            var modern = FLVER2.Read(Asset($"flver2/{version}_le.bin"));
            modern.Meshes[0].UseBoneWeights = second;
            modern.Nodes[0].Name = OldStem + "_root";
            var mat = modern.Materials[modern.Meshes[second ? 1 : 0].MaterialIndex];
            mat.Name = name;
            mat.MTD = "rock.matxml";
            mat.Textures =
            [
                Tex("g_Albedo", @"N:/data/Model/MAP/m30/tex/shell.dds"),
                Tex("g_Diffuse", @"N:\data\Model\map\m30\tex\mask.tif"),
                Tex("g_Normal", @"N:\data\Model\map\Common\tex\flat.tif")
            ];
            return modern.Write();
        }

        const Binder.Format format = Binder.Format.IDs | Binder.Format.Names1 | Binder.Format.Names2 | Binder.Format.Compression;
        List<BinderFile> Entries(byte[] data) =>
        [
            Entry(10, OldStem + "_S.flver", [0, 1]),
            Entry(20, $@"N:\map\{OldMap}\{OldStem}.flver", data),
            Entry(30, "other.bin", [1])
        ];

        Build("bnd3", new BND3 { Version = "07D7R6", Format = format, Files = Entries(Modern("20010", "tree", true)) }.Write(),
            "m30_99_00_00", false, false);
        Build("bnd4", new BND4 { Version = "07D7R6", Format = format, Unicode = true, Files = Entries(Modern("2001A", "stone", false)) }.Write(),
            "m99_00_00_00", true, true);
        // A DS3 shell for the game-file guard in the end-to-end test. The
        // newer 2001A mesh exercises the bounds field the older game lacks.
        Build("ds3", new BND4 { Version = "07D7R6", Format = format, Unicode = true, Files = Entries(Modern("20014", "stone", false)) }.Write(),
            "m99_00_00_00", true, true);
        Build("loose", Modern("20010", "cloth[Alp01]", false), "m30_99_00_00", true, false);

        void Black(string file, byte[] input)
        {
            Record(file + ".before", input);
            var bytes = LightShellFiles.MakeBlackTpf([Entry(0, "bad.tpf", [0]), Entry(1, "ok.tpf", input)], Texture, out var pattern);
            if (pattern?.ID != 1)
                throw new InvalidDataException("No texture donor for " + file);
            Record(file + ".after", bytes);
        }
        var empty = new TPF();
        Black("fallback", empty.Write());
        var black = LightShellFiles.MakeBlackTpf([Entry(1, "ok.tpf", empty.Write())], "donor", out _);
        var bc1 = TPF.Read(black);
        Array.Fill(bc1.Textures[0].Bytes, (byte)0x77, 128, 8);
        Black("bc1", bc1.Write());
    }
}
