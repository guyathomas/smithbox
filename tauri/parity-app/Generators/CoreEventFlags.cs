using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Interface;
using System.IO.Compression;
using System.Reflection;
using System.Text.Encodings.Web;
using System.Text.Json;

namespace Smithbox.Parity.CoreEventFlagsFixtures;

/// <summary>
/// Which event flags Elden Ring stores by lists made up here and the program's table of tiles, what it says about them, and
/// where flags are in a layout. Watching itself needs a running game.
/// </summary>
public sealed class CoreEventFlags : IFixtureGenerator
{
    public string Crate => "sb-process";

    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Instance;

    /// <summary>In the order of the game. With lines for one map twice, of other areas, too late for a slot, and damaged ones.</summary>
    private static readonly string[] Lists =
    [
        "0,m10_00_00_00,0\r\n1,m10_01_00_00,0\r\n2,m11_00_00_00,0\r\n2,m11_00_00_00,0\r\n3,m12_01_00_00,0\r\n4,m12_02_01_00,0\r\n5,m13_00_00_00,1\r\n" +
        "  6,m14_00_00_00,0  \r\n\r\n# a comment\r\nm15_00_00_00,0\r\n7,m16_00_00_00\r\n8,M16_00_00_00,0\r\n9,m16_00_00,0\r\n-9,m18_00_00_00,0\r\n",
        "20,m60_30_30_00,0\n21,m60_30_30_00,1\n22,m60_44_52_00,1\n23,m60_10_10_00,0\n24,m60_10_10_00,2\n25,m80_40_40_00,3\n26,m50_10_10_00,0\n" +
        "27,m60_99_00_00,1\n400,m30_00_00_00,0\n399,m30_01_00_00,0\n5000,m31_00_00_00,0\n28,m90_00_00_00,0\n29,m00_03_00_00,0\n30,m05_00_00_00,0\n31,m89_00_00_00,0",
        "40,m20_00_00_00,0\n41,m10_00_00_00,0\n42,m22_00_00_01,0\n43,m28_00_00_00,0",
        "50,m61_44_44_00,0\n51,m61_41_45_00,0\n52,m61_44_44_00,1\n53,m61_12_12_00,2\n54,m60_24_25_00,0\n55,m60_24_25_00,1",
    ];

    public void Generate(Fixtures fixtures)
    {
        var root = typeof(CoreEventFlags).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var program = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        AppContext.SetData("APP_CONTEXT_BASE_DIRECTORY", program + Path.DirectorySeparatorChar);
        Startup.Current ??= new Startup();
        Startup.Current.Program_Language = "English";
        Startup.Current.SetProgramLanguage = true;
        LOC.Setup();
        LOC.Load();
        var allocation = Allocation();
        var blocks = ((HashSet<int>)typeof(ErEventFlagAllocation).GetField("Blocks", Hidden).GetValue(allocation)).Order().ToArray();
        var data = new
        {
            Lists,
            Blocks = blocks,
            Flags = Flags(blocks).Select(flag =>
            {
                var info = allocation.Describe(flag);
                var tooltip = EventFlagDisplay.Tooltip(info);
                return new object[] { flag, info.Validity.ToString(), info.Range ?? "", info.Usage, info.Reason, tooltip };
            }).ToArray(),
            Layouts = Enumerable.Range(0, 40).Select(Layout).ToArray(),
        };
        var json = JsonSerializer.SerializeToUtf8Bytes(data, new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping });
        using var packed = new MemoryStream();
        using (var gzip = new GZipStream(packed, CompressionLevel.SmallestSize, true))
            gzip.Write(json);
        fixtures.Bytes("event_flags.json.gz", packed.ToArray());
    }

    /// <summary>As TryBuild, which needs a whole project</summary>
    private static ErEventFlagAllocation Allocation()
    {
        var type = typeof(ErEventFlagAllocation);
        var allocation = new ErEventFlagAllocation();
        foreach (var list in Lists)
            type.GetMethod("ReadAlloc", Hidden).Invoke(allocation, [list]);

        var tile = type.GetNestedType("Tile", BindingFlags.NonPublic);
        object Read(JsonElement e) => Activator.CreateInstance(tile, e.GetProperty("T").GetInt32(), e.GetProperty("B").GetInt32(),
            e.GetProperty("X").GetInt32(), e.GetProperty("Y").GetInt32());
        var excluded = type.GetField("Excluded", Hidden).GetValue(allocation);
        var donors = type.GetField("DlcDonor", Hidden).GetValue(allocation);
        var table = Path.Join(AppContext.BaseDirectory, "Assets", "EVENTFLAG", "ER", "Tile Table.json");
        using var doc = JsonDocument.Parse(File.ReadAllText(table));
        foreach (var row in doc.RootElement.GetProperty("Rows").EnumerateArray())
        {
            var donor = Read(row);
            excluded.GetType().GetMethod("Add").Invoke(excluded, [donor]);
            if (row.TryGetProperty("Dlc", out var dlc))
                donors.GetType().GetMethod("TryAdd").Invoke(donors, [Read(dlc), donor]);
        }
        type.GetMethod("Build", Hidden).Invoke(allocation, null);
        return allocation;
    }

    private static IEnumerable<long> Flags(int[] blocks)
    {
        var flags = new SortedSet<long> { -5, 0, 1, 999, 1000, 5000, 8000, 9999, 59999, 60000, 100000, 100999, 101000, 999999, 1000000, 5000000,
            5005000, 9999999, 99999999, 100000000, 999999999, 2999999999, 3000000000, 4294967295, 4294967296, 10000000000 };
        for (var flag = 500L; flag < 130000; flag += 1000)
            flags.Add(flag);
        var random = new Random(20);
        foreach (var start in new long[] { 10000000, 10010000, 11000000, 12010000, 12020000, 13000000, 14000000, 15000000, 16000000, 18000000,
            20000000, 22000000, 28000000, 30000000, 30010000, 31000000, 89000000, 90000000, 1030300000, 1130300000, 1144520000, 1010100000,
            1210100000, 1340400000, 1099000000, 1199000000, 1024250000, 1124250000, 1025250000, 1063300000, 2044440000, 2144440000,
            2041450000, 2041460000, 2212120000, 2045450000, 2150500000, 1099990000 })
        {
            for (var digit = 0; digit < 10; digit++)
                flags.Add(start + digit * 1000 + random.Next(1000));
        }
        foreach (var _ in Enumerable.Range(0, 60))
            flags.Add(blocks[random.Next(blocks.Length)] * 1000L + random.Next(1000));
        return flags;
    }

    private static object Layout(int seed)
    {
        var random = new Random(seed);
        var isByte = seed % 3 != 0;
        var perChunk = seed % 3 == 2 ? 10_000 : 1000;
        var bytes = isByte ? perChunk / 8 : 128;
        var address = 0x10000L;
        var source = new List<(long, nint, int)>();
        foreach (var _ in Enumerable.Range(0, random.Next(1, 30)))
        {
            // Beside the last one, near it, exactly at the limit, far away, in the last one, or the same again
            address += random.Next(8) switch
            {
                0 => 0, 1 => 40, 2 => bytes + 4096, 3 => bytes + 4097, 4 => 100_000, 5 => bytes + random.Next(4096), _ => bytes
            };
            var length = random.Next(5) == 0 ? random.Next(-1, bytes) : random.Next(6) == 0 ? bytes + 50 : bytes;
            source.Add((random.Next(12) * (long)perChunk, random.Next(20) == 0 ? 0 : (nint)address, length));
        }
        source = source.OrderBy(_ => random.Next()).ToList();
        var layout = new EventFlagLayout(isByte ? EventFlagLayout.BitOrder.ByteMsb : EventFlagLayout.BitOrder.DwordMsb, perChunk, bytes, source, [], 0);

        var located = Enumerable.Range(0, 60).Select(_ => (long)random.Next(-5, 13 * perChunk)).Select(flag =>
            layout.Locate(flag, out var index, out var mask) ? new long[] { flag, index, mask, layout.AddressOf(index) } : new long[] { flag }).ToArray();
        var places = Enumerable.Range(0, 60).Select(_ => random.Next(layout.Size + 10)).Select(index =>
        {
            var bit = random.Next(8);
            var chunk = layout.ChunkAt(index);
            return new long[] { index, bit, chunk == null ? -2 : layout.FlagAt(chunk, index, bit) };
        }).ToArray();
        return new
        {
            IsByte = isByte,
            PerChunk = perChunk,
            Bytes = bytes,
            Source = source.Select(s => new long[] { s.Item1, s.Item2, s.Item3 }).ToArray(),
            layout.Size,
            Chunks = layout.Chunks.Select(c => new long[] { c.BaseFlag, c.Offset, c.Address, c.Length }).ToArray(),
            Regions = layout.Regions.Select(r => new long[] { r.Address, r.Offset, r.Length }).ToArray(),
            Located = located,
            Places = places,
        };
    }
}
