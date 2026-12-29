using SoulsFormats;
using StudioCore.Editors.MapEditor;

namespace StudioCore.Editors.MapEditor
{
    // The layout reads a list of MSB names. It never needs the contents of an MSB or a window.
    public sealed class MapEditorView
    {
        public List<string> Project = new();
    }

    public static class MsbUtils
    {
        public static List<string> GetFullMapList(List<string> names) => names;
    }
}

namespace Smithbox.Parity
{
    public sealed class MaptoolsWorldMap : IFixtureGenerator
    {
        public string Crate => "ed-maptools";
        private const string Tile = "m60_08_10_02";

        private static byte[] Bmp(int offset)
        {
            var bytes = new byte[offset + MapInfoTexTile.PixelBytes + 7];
            bytes[0] = 66;
            bytes[1] = 77;
            BitConverter.GetBytes(bytes.Length).CopyTo(bytes, 2);
            BitConverter.GetBytes(offset).CopyTo(bytes, 10);
            BitConverter.GetBytes(40).CopyTo(bytes, 14);
            BitConverter.GetBytes(256).CopyTo(bytes, 18);
            BitConverter.GetBytes(256).CopyTo(bytes, 22);
            bytes[26] = 1;
            bytes[28] = 24;
            for (var i = offset; i < bytes.Length; i++) bytes[i] = (byte)(i % 237);
            return bytes;
        }

        public void Generate(Fixtures fixtures)
        {
            var view = new MapEditorView
            {
                Project = ["m60_32_30_00", "m60_49_54_00", "m60_58_63_00", "m60_29_29_01", "m60_24_15_01",
                    "m60_12_14_02", Tile, "m60_43_39_20", "m60_11_09_32", "m60_11_10_03", "m61_43_39_00"]
            };
            var layout = new WorldMapLayout(view, "60", 480, 55);
            layout.GenerateExactTiles([32, 49, 58], [63, 54, 30], WorldMapTileType.Small);
            layout.GenerateExactTiles([24, 29], [29, 15], WorldMapTileType.Medium);
            layout.GenerateExactTiles([8, 12], [14, 10], WorldMapTileType.Large);
            var nr = new WorldMapLayout(view, "60", 0, 0);
            nr.GenerateExactTilesFromMapList(41, 40);
            fixtures.Json("world/layout.json", new { names = view.Project, er = layout.Tiles, nr = nr.Tiles });

            var bnd = new BND4 { Version = "07D7R6", Unicode = true, Format = Binder.Format.IDs | Binder.Format.Names1 |
                Binder.Format.Names2 | Binder.Format.Compression, Files = [
                    new(Binder.FileFlags.Flag1, 11, $@"N:\map\{Tile}_01.bmp", Bmp(58)),
                    new(Binder.FileFlags.Flag1, 12, "other.bmp", new byte[] { 1, 2 }),
                    new(Binder.FileFlags.Flag1, 13, Tile.ToUpperInvariant() + ".BMP", Bmp(54))
                ] };
            var data = bnd.Write(DCX.Type.DCX_DFLT_10000_44_9);
            fixtures.Bytes("world/tile.before", data);
            var tile = MapInfoTexTile.Read(Tile, Tile, data);
            var pixels = new List<object>();
            foreach (var layer in MapInfoLayers.All)
            {
                int x = (int)layer * 43, y = 255 - (int)layer * 29;
                byte value = tile.Get(layer, x, y);
                pixels.Add(new { layer, x, y, value });
                tile.Pixels[MapInfoLayers.Slot(layer)][MapInfoTexTile.Index(layer, x, y)] = 250;
            }
            fixtures.Json("world/pixels.json", pixels);
            fixtures.Bytes("world/tile.after", tile.Write());
        }
    }
}
