using StudioCore.Application;
using StudioCore.Editors.ParamEditor;
using System.IO.Compression;
using System.Reflection;
using System.Text.Encodings.Web;
using System.Text.Json;

namespace Smithbox.Parity.ParamReloaderFixtures;

/// <summary>
/// The Param Reloader: every offset file as the program reads it, the slots of some params, and the memory and code that
/// giving an item needs in each game. Writing itself needs a running game.
/// </summary>
public sealed class ParamReloader : IFixtureGenerator
{
    public string Crate => "ed-param";

    private const BindingFlags Hidden = BindingFlags.NonPublic | BindingFlags.Static;

    private static readonly string[] Names =
    [
        "NpcParam", "ThrowParam", "Nothing", "", "generatorparam_m10_02_00_00", "generatorparam_m99_99_99_99",
        "generatorparam_m10_02_00", "generatorparam_m10_02_00_0x", "nothing_m10_02_00_00", "generatorparam",
    ];

    public void Generate(Fixtures fixtures)
    {
        var root = typeof(ParamReloader).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data", "Assets", "PARAM"));
        var files = new List<object>();
        foreach (var game in Directory.GetDirectories(assets).Order(StringComparer.Ordinal))
        {
            var folder = Path.Join(game, "Param Reloader");
            if (!Directory.Exists(folder))
                continue;
            foreach (var file in Directory.GetFiles(folder, "*.json").Order(StringComparer.Ordinal))
            {
                var data = JsonSerializer.Deserialize<ParamReloaderOffsetEntry>(File.ReadAllText(file));
                files.Add(new
                {
                    Game = Path.GetFileName(game),
                    File = Path.GetFileName(file),
                    ExeName = data.exeName,
                    ExeVersion = data.exeVersion,
                    Bases = data.bases.Select(Base).ToArray(),
                });
            }
        }

        var json = JsonSerializer.SerializeToUtf8Bytes(files, new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping });
        using var packed = new MemoryStream();
        using (var gzip = new GZipStream(packed, CompressionLevel.SmallestSize, true))
            gzip.Write(json);
        fixtures.Bytes("reloader.json.gz", packed.ToArray());
    }

    private static object Base(GameOffsetBase data)
    {
        var entry = new GameOffsetBaseEntry();
        entry.Fill(data);
        return new
        {
            Repository = Place(entry.ParamBaseAobPattern, entry.ParamBaseAobRelativeOffsets, entry.ParamBaseOffset),
            OuterPath = entry.paramOuterPath,
            InnerPath = entry.paramInnerPath,
            Count = entry.paramCountOffset,
            Rows = entry.paramDataOffset,
            RowPointer = entry.rowPointerOffset,
            RowSize = entry.rowHeaderSize,
            MapId = entry.MapIdOffset,
            Params = entry.paramOffsets,
            MapParams = entry.mapParamOffsets,
            Categories = entry.itemIDCategories,
            Slots = Names.ToDictionary(n => n, n => entry.TryGetParamOffset(n, out var offset, out var map)
                ? new { Offset = offset, Map = map, MapName = map is { } id ? GameOffsetBaseEntry.FormatMapId(id) : null }
                : null),
            Items = entry.SupportsItemGive ? Items(entry) : null,
            SpEffects = entry.SpEffectGive is { } give
                ? new { give.Param, Func = Place(give.Func), Manager = Place(give.ChrManager), give.PlayerPath, give.Flag, give.Xmm2 }
                : null,
        };
    }

    private static object Place(ItemGiveAddress address) => Place(address.Aob, address.AobRelativeOffsets, address.Offset);

    private static object Place(string aob, List<(int, int)> relatives, int? offset) => new
    {
        // As GenerateAobPattern reads it: -1 is any byte
        Pattern = aob?.Split(',').Select(b => b.Replace("0x", "")).Select(b => b == "??" ? -1 : Convert.ToInt32(b, 16)).ToArray(),
        Relatives = relatives.Select(r => new[] { r.Item1, r.Item2 }).ToArray(),
        Offset = offset,
    };

    private static object Items(GameOffsetBaseEntry entry)
    {
        var layout = entry.ItemGiveLayout.Value;
        var batch = Enumerable.Range(0, Math.Min(3, entry.ItemGiveMaxEntries))
            .Select(i => new ItemGiveEntry(0x40000000 + 1000 * i + 7, i == 1 ? 999 : 1 + i, 50 * i - 1, i == 0 ? -1 : 100 * i)).ToArray();
        var table = (byte[])typeof(SoulsMemoryHandler).GetMethod("BuildItemTable", Hidden)
            .Invoke(null, [layout, entry.ItemGiveMaxEntries, entry.ItemGiveSource, batch]);

        // The addresses are made up. The scratch blocks are 0x40 apart, as in PlayerItemGive
        var scratch = 0;
        long Resolve(ItemGiveArg a) => a.Scratch ? 0x5_0000_0000 + 0x40 * scratch++ : a.Value;
        var r9 = Resolve(entry.ItemGiveR9);
        var stack = entry.ItemGiveStackArgs.Select(Resolve).ToArray();
        byte[] Code(List<ItemGiveStep> steps) => (byte[])typeof(SoulsMemoryHandler).GetMethod("BuildCallStub", Hidden)
            .Invoke(null, [(nint)0x1_4000_1000, (nint)0x1_4300_0008, (nint)0x2_0000_0000, (nint)0x3_0000_0000, r9, stack, steps]);
        return new
        {
            Layout = layout.ToString(),
            Most = entry.ItemGiveMaxEntries,
            Source = entry.ItemGiveSource,
            Func = Place(entry.ItemGiveFunc),
            Manager = Place(entry.ItemGiveManager),
            Prepares = entry.ItemGivePrepares.Select(p => new
            {
                p.Param,
                Lookup = Place(p.Lookup),
                Prepare = Place(p.Prepare),
                Slots = p.Slots.Select(s => new { s.Field, s.Offset, s.Kind, s.Number }).ToArray(),
                p.SlotPoolParam,
                p.SlotPoolField,
                p.SlotPoolWeightField,
                p.SlotValueParam,
                p.HasSlots,
            }).ToArray(),
            Table = Convert.ToHexString(table),
            R9 = r9,
            Stack = stack,
            Code = Convert.ToHexString(Code(null)),
            CodeWithSteps = Convert.ToHexString(Code([ItemGiveStep.Call(0x1_4000_2000, 0x4_0000_0000, 1234), ItemGiveStep.Write(0x2_0000_0010, -5)])),
        };
    }
}
