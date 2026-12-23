using SoulsFormats;

namespace Smithbox.Parity.Generators;

public sealed class MsbNrFixtures : IFixtureGenerator
{
    public string Crate => "sb-msb";

    public void Generate(Fixtures fixtures)
    {
        var maps = Maps(80);
        maps.WriteNew(fixtures, "nr/new");
        maps.Write(fixtures, "nr/empty", new MSB_NR());
        maps.Write(fixtures, "nr/names", maps.Duplicates());

        var full = maps.Full();
        // Other routes keep the number they were read with
        MsbFixtures<MSB_NR>.Set(full.Routes.Others[1], "OtherID", 1234);
        maps.Write(fixtures, "nr/full", full);

        // Team fights have more fields from versions 78 and 80 on
        foreach (var version in new[] { 77, 78, 79 })
            maps.Write(fixtures, $"nr/v{version}", Maps(version).Full(kind => kind.List == "TeamFights"));

        var versions = new MSB_NR();
        versions.Models.Version = 1;
        versions.Events.Version = -2;
        versions.Regions.Version = 3;
        versions.Routes.Version = 4;
        MsbFixtures<MSB_NR>.Set(versions.Layers, "Version", 5);
        versions.Parts.Version = 6;
        versions.Events.Add(new MSB_NR.Event.TeamFight { ItemLot_DeepNight = -1 });
        versions.Events.Add(new MSB_NR.Event.TeamFight());
        versions.Regions.Add(new MSB_NR.Region.Other { Shape = new MSB.Shape.Composite() });
        maps.Write(fixtures, "nr/versions", versions);

        Optional(fixtures);
        byte[] none = new byte[8], eight = [8, 0, 0, 0, 0, 0, 0, 0], one = [1, 0, 0, 0];
        MsbFixtures<MSB_NR>.WriteDamaged(fixtures, "nr", 400, ["full", "names", "v79", "versions"],
        [
            // The offsets in the type data of parts
            ("Enemies b", 0x68, 0x70, eight), ("Enemies b", 0x68, 0x78, none),
            ("DummyEnemies b", 0x68, 0x70, eight), ("DummyEnemies b", 0x68, 0x78, none),
            ("Assets b", 0x68, 0x68, eight), ("Assets b", 0x68, 0x70, eight), ("Assets b", 0x68, 0x78, eight), ("Assets b", 0x68, 0x80, eight),
            // The offset of the type data of regions that must have it, can have it and don't have it
            ("EntryPoints b", null, 0x58, none), ("FastTravelOverrides a", null, 0x58, none), ("MufflingPlanes a", null, 0x58, eight),
            // Values of the last struct of regions that are always 0
            ("EntryPoints b", 0x60, 0x08, one), ("EntryPoints b", 0x60, 0x14, one), ("EntryPoints b", 0x60, 0x18, one), ("EntryPoints b", 0x60, 0x1C, one),
            ("MufflingPortalLinks b", null, 0, none),
        ]);
    }

    private static MsbFixtures<MSB_NR> Maps(int version) => new()
    {
        New = () =>
        {
            var msb = new MSB_NR();
            msb.Events.Version = version;
            return msb;
        },
    };

    /// <summary>Regions that can have no type data, which the C# only reads and never writes: with it, without it, and what
    /// it then writes.</summary>
    private static void Optional(Fixtures fixtures)
    {
        MSB_NR.Region[] regions = [new MSB_NR.Region.RollingObjectOverride(), new MSB_NR.Region.FastTravelOverride(), new MSB_NR.Region.MapPlaceNameOverride()];
        var msb = new MSB_NR();
        foreach (var region in regions)
            msb.Regions.Add(region);
        var bytes = msb.Write();
        foreach (var region in regions)
        {
            var name = System.Text.Encoding.Unicode.GetBytes(region.Name + "\0");
            // The name follows the entry's 0x68 bytes, the last offsets of which are those of the type data and struct 98
            var start = bytes.AsSpan().IndexOf(name) - 0x68;
            if (BitConverter.ToInt64(bytes, start) != 0x68 || BitConverter.ToInt64(bytes, start + 0x58) == 0)
                throw new InvalidDataException($"{region.Name} isn't where it should be");
            bytes.AsSpan(start + 0x58, 8).Clear();
        }
        fixtures.Bytes("nr/optional.msb", bytes);
        fixtures.Bytes("nr/optional-written.msb", MSB_NR.Read(bytes).Write());
    }
}
