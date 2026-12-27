using Binder = SoulsFormats.Binder;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text.Json;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.MapEditor;

namespace Smithbox.Parity.MaptoolsWorldMapFixtures;

/// <summary>
/// Map information files before and after strokes of the brush and fills, and where the world map puts the maps.
/// </summary>
public sealed class MaptoolsWorldMap : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    private const BindingFlags Private = BindingFlags.Instance | BindingFlags.NonPublic | BindingFlags.Public;

    public void Generate(Fixtures fixtures)
    {
        var files = new Dictionary<string, byte[]>
        {
            ["m60_08_10_02"] = Tile("m60_08_10_02", 0, ["m60_08_10_02.bmp", "m60_08_10_02_01.bmp"]),
            ["m60_09_10_02"] = Tile("m60_09_10_02", 1, ["M60_09_10_02_00.bmp", "m60_09_10_02_01.bmp"]),
            ["m60_08_11_02"] = Tile("m60_08_11_02", 2, ["m60_08_11_02.bmp"]),
            ["m60_09_11_02"] = Tile("m60_09_11_02", 3, ["m60_09_11_02.bmp", "m60_09_11_02_01.bmp"], damaged: 1),
            ["m61_11_09_02"] = Tile("m61_11_09_02", 4, ["m61_11_09_02.bmp", "m61_11_09_02_01.bmp"]),
        };
        foreach (var (name, data) in files)
        {
            fixtures.Bytes($"world_map/{name}.mapinfotexbnd", data);
        }

        var bank = new MapInfoTexBank(new ProjectEntry());
        var tiles = files.ToDictionary(f => f.Key, f => MapInfoTexTile.Read(f.Key, f.Key, f.Value), StringComparer.OrdinalIgnoreCase);
        typeof(MapInfoTexBank).GetProperty("Tiles").SetValue(bank, tiles);

        var steps = new List<object>();
        void Step(MapInfoLayer layer, byte value, object change, Action run)
        {
            bank.BeginStroke();
            run();
            bank.EndStroke();
            var after = tiles.ToDictionary(t => t.Key, t => Convert.ToHexString(SHA256.HashData(t.Value.Write())));
            steps.Add(new { layer = layer.ToString(), value, change, after });
        }
        void Paint(MapInfoLayer layer, byte value, int size, params float[][] points) =>
            Step(layer, value, new { size, points }, () =>
            {
                var last = points[0];
                foreach (var point in points)
                {
                    bank.PaintLine("m60", layer, last[0], last[1], point[0], point[1], size * 0.5f, value);
                    last = point;
                }
            });
        void Fill(MapInfoLayer layer, byte value, int x, int y) =>
            Step(layer, value, new { x, y }, () => bank.Fill("m60", layer, x, y, value));

        // The corner where the four tiles meet is at (2304, -2560)
        Paint(MapInfoLayer.Weather, 9, 1, [2100.5f, -2500.25f]);
        Paint(MapInfoLayer.Weather, 9, 7, [2290.5f, -2570.1f], [2310.2f, -2540.7f], [2350f, -2540.7f]);
        Paint(MapInfoLayer.MapName, 255, 64, [2304f, -2560f]);
        Paint(MapInfoLayer.Mimicry, 3, 10, [2295.3f, -2550.9f], [2295.3f, -2580f], [2330f, -2571.5f]);
        Fill(MapInfoLayer.MapPiece, 77, 2304, -2560);
        Fill(MapInfoLayer.Weather, 8, 2310, -2540);
        Fill(MapInfoLayer.Weather, 8, 2310, -2540);
        Fill(MapInfoLayer.Mimicry, 8, 2310, -2570);
        Fill(MapInfoLayer.MapName, 5, 0, 0);

        var colors = new List<object>();
        foreach (var (name, x, y) in new[] { ("m60_08_10_02", 0, 0), ("m60_08_10_02", 255, 3), ("m60_09_11_02", 17, 200), ("m61_11_09_02", 100, 255) })
        {
            var tile = MapInfoTexTile.Read(name, name, files[name]);
            var values = MapInfoLayers.All.Select(l => tile.HasLayer(l) ? (int?)tile.Get(l, x, y) : null);
            colors.Add(new { name, x, y, values });
        }

        var all = new { steps, pixels = colors, er = Layouts(ProjectType.ER), nr = Layouts(ProjectType.NR) };
        fixtures.Bytes("world_map/cases.json", JsonSerializer.SerializeToUtf8Bytes(all, new JsonSerializerOptions { WriteIndented = true }));
    }

    private static byte[] Tile(string name, int seed, string[] files, int damaged = -1)
    {
        var binder = new BND4 { Version = "07D7R6" };
        for (var i = 0; i < files.Length; i++)
        {
            binder.Files.Add(new BinderFile(Binder.FileFlags.Flag1, i, $@"N:\GR\data\{files[i]}", Bitmap(seed + i * 7, i == damaged)));
        }
        return binder.Write();
    }

    private static byte[] Bitmap(int seed, bool damaged)
    {
        const int Offset = 0x46;
        var data = new byte[Offset + MapInfoTexTile.PixelBytes + 2];
        data[0] = (byte)'B';
        data[1] = (byte)'M';
        BitConverter.GetBytes(data.Length).CopyTo(data, 2);
        BitConverter.GetBytes(Offset).CopyTo(data, 0x0A);
        BitConverter.GetBytes(0x38).CopyTo(data, 0x0E);
        BitConverter.GetBytes(MapInfoTexTile.Size).CopyTo(data, 0x12);
        // The other way up: the game doesn't take these
        BitConverter.GetBytes(damaged ? -MapInfoTexTile.Size : MapInfoTexTile.Size).CopyTo(data, 0x16);
        BitConverter.GetBytes((short)1).CopyTo(data, 0x1A);
        BitConverter.GetBytes((short)24).CopyTo(data, 0x1C);
        for (var y = 0; y < MapInfoTexTile.Size; y++)
        {
            for (var x = 0; x < MapInfoTexTile.Size; x++)
            {
                var at = Offset + y * MapInfoTexTile.Stride + x * 3;
                data[at] = (byte)((x / 90 + y / 60) % 3);
                data[at + 1] = (byte)(x * y / 4000 % 4 + seed);
                data[at + 2] = (byte)((x / 200 + y / 200) % 2 == 0 ? 20 : 255);
            }
        }
        return data;
    }

    /// <summary>Of a project that has each map there could be.</summary>
    private static Dictionary<string, List<object>> Layouts(ProjectType game)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
        project.Handler ??= New<ProjectEditorHandler>();
        project.Handler.MapEditor = New<MapEditorScreen>();
        project.Locator ??= New<ProjectFileLocator>();
        var maps = new FileDictionary { Entries = [] };
        for (var area = 60; area < 62; area++)
        {
            foreach (var last in new[] { 0, 1, 2, 3, 10, 11, 12, 52 })
            {
                for (var x = 7; x < 62; x += 3)
                {
                    for (var y = 6; y < 66; y += 5)
                    {
                        maps.Entries.Add(new FileDictionaryEntry { Filename = $"m{area}_{x:00}_{y:00}_{last:00}" });
                    }
                }
            }
        }
        project.Locator.MapFiles = maps;

        var view = New<MapEditorView>();
        view.Project = project;
        var tool = New<WorldMapTool>();
        Set(tool, "View", view);
        Set(tool, "Project", project);
        Set(tool, "GameTiles", new WorldMapTileSet(project));
        typeof(WorldMapTool).GetMethod("BuildLayouts", Private)!.Invoke(tool, null);

        var layouts = new Dictionary<string, List<object>>();
        foreach (var name in new[] { "VanillaLayout", "SoteLayout", "LimveldLayout" })
        {
            if (Field(name).GetValue(tool) is WorldMapLayout layout)
            {
                layouts[name] = layout.Tiles
                    .Select(t => (object)new { name = t.Name, kind = t.TileType.ToString(), x = t.X, y = t.Y, size = t.Width }).ToList();
            }
        }
        return layouts;
    }

    private static T New<T>() where T : class => (T)RuntimeHelpers.GetUninitializedObject(typeof(T));
    private static FieldInfo Field(string name) => typeof(WorldMapTool).GetField(name, Private)!;
    private static void Set(WorldMapTool tool, string name, object value) => Field(name).SetValue(tool, value);
}
