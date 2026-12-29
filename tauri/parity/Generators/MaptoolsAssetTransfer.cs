using System.Numerics;
using System.Text;
using Andre.IO.VFS;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.MapEditor;

namespace StudioCore.Application
{
    // The scanner requests translations only for failures. Preserve their keys in fixtures.
    internal static class LOC
    {
        public static string Get(string key, params object[] values) => key;
    }
}

namespace Smithbox.Parity
{
    public sealed class MaptoolsAssetTransfer : IFixtureGenerator
    {
        public string Crate => "ed-maptools";
        private const Binder.Format Full = Binder.Format.IDs | Binder.Format.Names1 | Binder.Format.Names2 | Binder.Format.Compression;
        private const string Old = "m10_00_00_00_000007";
        private const string New = "m12_00_00_00_000123";
        private const string From = "m10_00_00_00";
        private const string To = "m12_00_00_00";
        private static BinderFile Entry(int id, string path, byte[] bytes) => new(Binder.FileFlags.Flag1, id, path, bytes);

        public void Generate(Fixtures fixtures)
        {
            void Rename(string name, byte[] data)
            {
                fixtures.Bytes("transfer/" + name + ".before", data);
                fixtures.Bytes("transfer/" + name + ".after", MapPieceRename.Rename(data, Old, New, From, To));
            }

            var text = $@"{Old}_{Old.ToUpperInvariant()}.flver,Ö{Old}A {Old}2 a{Old} /{Old}\";
            byte[] raw = [.. Encoding.ASCII.GetBytes(text), 0, .. Encoding.Unicode.GetBytes(text)];
            Rename("loose", raw);
            var name = $@"N:\map\{From}\{Old}.flver";
            Rename("bnd3", new BND3 { Version = "07D7R6", Format = Full, Files = [Entry(2, name, raw)] }.Write());
            Rename("bnd4", new BND4 { Version = "07D7R6", Format = Full, Unicode = true, Files = [
                Entry(7, name.ToUpperInvariant(), raw), Entry(9, "extra.bin", [1, 2, 3])
            ] }.Write());

            string[] paths = ["/map/m10/m10_0000.tpfbhd", "/map/m11/m11_0000.tpfbhd", "/map/m12/m12_0001.tpfbhd"];
            var tpf = new TPF().Write();
            void Packed(int index, params string[] names)
            {
                var files = names.Select((s, i) => Entry(12 + i, $@"N:\map\m1{index}\{s}.tpf", tpf)).ToList();
                new BXF4 { Version = "07D7R6", Format = Full, Unicode = true, Files = files }.Write(out var bhd, out byte[] bdt);
                fixtures.Bytes("transfer" + paths[index], bhd);
                fixtures.Bytes("transfer" + paths[index][..^3] + "bdt", bdt);
            }

            Packed(0, "in_place");
            Packed(1, "floor_a", "brick", "brick_l");
            Packed(2, "floor_a", "other");
            FLVER2.Texture Tex(string path) => new("g_Diffuse", path, Vector2.One,
                FLVER2.Texture.TilingType.Repeat, FLVER2.Texture.TilingType.Repeat, 0, 0, 0);
            var model = new FLVER2 { Materials = [new() { Name = "Stone", MTD = "stone.mtd", GXIndex = -1,
                Textures = [Tex(@"N:\Map\m12\FLOOR_A.tga"), Tex("brick.tga"), Tex("BRICK.TGA"), Tex("in_place.tga"), Tex("absent.tga")] }] };
            fixtures.Bytes("transfer/model.flver", model.Write());
            using var fs = new RealVirtualFileSystem(Path.Join(fixtures.Directory, "transfer"), true);
            var scan = MapTextureTransferScan.Run(new(ProjectType.DS3, fs, "m10", [.. paths],
                [new("m000007", false, "/model.flver", null, ["p0", "p1"])]), CancellationToken.None, (_, _, _) => {});
            if (scan.Problems.Count != 0 || scan.Missing.Count != 2) throw new Exception(string.Join(", ", scan.Problems));
            fixtures.Json("transfer/scan.json", new { scan.ModelCount, scan.UsedCount, scan.PresentCount, scan.OwnTpfCount,
                scan.TargetBinders, Missing = scan.Missing.Select(m => new { m.Name, m.Sources, m.TexturePaths, m.UsedBy }), scan.NotFound });
        }
    }
}
