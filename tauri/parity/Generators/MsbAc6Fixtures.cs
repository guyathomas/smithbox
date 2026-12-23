using SoulsFormats;

namespace Smithbox.Parity.Generators;

public sealed class MsbAc6Fixtures : IFixtureGenerator
{
    public string Crate => "sb-msb";

    public void Generate(Fixtures fixtures)
    {
        var maps = Maps(52);
        maps.WriteNew(fixtures, "ac6/new");
        maps.Write(fixtures, "ac6/empty", new MSB_AC6());
        maps.Write(fixtures, "ac6/names", maps.Duplicates());

        // The C# forgets the names of routes when it reads them, so they have none here
        var full = maps.Hidden(maps.Full(kind => kind.Param.Name != "Routes"));
        full.Routes.Routes.Add(new());
        full.Routes.Routes.Add(new() { Unk08 = 123456, Unk0C = -7 });
        // Not the name of the regions of this kind
        full.Events.Others[1].Name = "Other events b";
        maps.Write(fixtures, "ac6/full", full);

        // Assets, garage cameras and points of environment maps are other from version 52 on
        foreach (var version in new[] { 45, 51 })
        {
            var old = Maps(version);
            old.Write(fixtures, $"ac6/v{version}", old.Hidden(old.Full(kind => kind.List is "Assets" or "GarageCameras" or "EnvMapPoints")));
        }

        maps.Write(fixtures, "ac6/branches", Branches());

        var routes = new MSB_AC6();
        routes.Routes.Routes.Add(new() { Name = "route", Unk08 = 1, Unk0C = 2 });
        routes.Routes.Routes.Add(new() { Name = "ルート", Unk08 = 3, Unk0C = 4 });
        routes.Routes.Routes.Add(new() { Name = "route {2}" });
        maps.Write(fixtures, "ac6/routes", routes, rewrites: false);

        byte[] none = new byte[8], eight = [8, 0, 0, 0, 0, 0, 0, 0];
        var changes = new List<(string, int?, int, byte[])>();
        // Regions without data of their kind, those with a default that reading doesn't set among them
        foreach (var kind in maps.Kinds.Where(k => k.Param.Name == "Regions"))
            changes.Add(($"{kind.List} b", null, 0x58, none));
        // Other regions keep everything up to the next offset
        foreach (var next in new long[] { 0x40, 0xE0, 0xE8, 0xF0, 0x100 })
            changes.Add(("Others b", null, 0x60, BitConverter.GetBytes(next)));
        // A shape without its values, and events and structs of parts that are missing or shouldn't be there
        changes.AddRange([
            ("EnvMapPoints b", null, 0x48, none), ("Treasures b", null, 0x20, none), ("Generators b", null, 0x20, none), ("MapOffsets b", null, 0x20, none),
            ("Other events b", null, 0x20, eight),
            ("Enemies b", 0x68, 0x70, none), ("Enemies b", 0x68, 0x78, none), ("Enemies b", null, 0x70, none), ("Enemies b", null, 0x78, eight),
            ("MapPieces b", null, 0x80, none), ("MapPieces b", null, 0x90, none), ("Collisions b", null, 0x58, none), ("Collisions b", null, 0x78, none),
            ("Collisions b", null, 0xA0, none), ("Players b", null, 0x70, eight), ("Players b", null, 0x88, none),
        ]);
        MsbFixtures<MSB_AC6>.WriteDamaged(fixtures, "ac6", 400, ["full", "names", "v51", "branches"], [.. changes]);
    }

    private static MsbFixtures<MSB_AC6> Maps(int version) => new()
    {
        New = () =>
        {
            var msb = new MSB_AC6();
            msb.Regions.Version = version;
            msb.Parts.Version = version;
            return msb;
        },
        Complete = entry =>
        {
            // The C# writes the data of a region only if it has read some
            if (entry is MSB_AC6.Region region)
                MsbFixtures<MSB_AC6>.Set(region, "TypeOffset", 1L);
            // It makes 64, but reads 24
            if (entry is MSB_AC6.Event.PatrolRoute route)
                route.WalkRegionNames = new string[24];
        },
    };

    /// <summary>Regions without data of their kind, of a kind that keeps what it doesn't know, and with every version other than usual.</summary>
    private static MSB_AC6 Branches()
    {
        var msb = new MSB_AC6();
        msb.Models.Version = 1;
        msb.Events.Version = -2;
        msb.Regions.Version = 53;
        msb.Routes.Version = 4;
        msb.Layers.Version = 5;
        msb.Parts.Version = 53;
        // Those with a list of regions can't be read without data
        foreach (var kind in new MsbFixtures<MSB_AC6>().Kinds.Where(k => k.Param.Name == "Regions" && k.List != "Sounds"))
        {
            var region = (MSB_AC6.Region)Activator.CreateInstance(kind.Entry);
            region.Name = $"{kind.List} without";
            MsbFixtures<MSB_AC6>.List(msb, kind).Add(region);
        }
        foreach (var size in new[] { 0, 8, 24 })
        {
            var other = new MSB_AC6.Region.Other { Name = $"{size} bytes", Shape = new MSB.Shape.Composite() };
            MsbFixtures<MSB_AC6>.Set(other, "TypeOffset", 1L);
            typeof(MSB_AC6.Region).GetField("OtherTypeData", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic)
                .SetValue(other, size == 0 ? null : Enumerable.Range(1, size).Select(i => (byte)i).ToArray());
            msb.Regions.Others.Add(other);
        }
        msb.Parts.Enemies.Add(new() { Name = "without", UnkEnemyStruct70 = null });
        msb.Parts.Enemies.Add(new() { Name = "with" });
        return msb;
    }
}
