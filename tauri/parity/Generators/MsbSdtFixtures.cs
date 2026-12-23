using SoulsFormats;

namespace Smithbox.Parity.Generators;

public sealed class MsbSdtFixtures : IFixtureGenerator
{
    public string Crate => "sb-msb";

    public void Generate(Fixtures fixtures)
    {
        var maps = new MsbFixtures<MSBS>();
        maps.WriteNew(fixtures, "sdt/new");
        maps.Write(fixtures, "sdt/empty", new MSBS());
        maps.Write(fixtures, "sdt/names", maps.Duplicates());
        maps.Write(fixtures, "sdt/full", maps.Full());

        var versions = new MSBS();
        versions.Models.Version = 1;
        versions.Events.Version = -2;
        versions.Regions.Version = 3;
        versions.Routes.Version = 4;
        versions.Layers.Version = 5;
        versions.Parts.Version = 6;
        versions.PartsPoses.Version = 7;
        versions.BoneNames.Version = 8;
        versions.Regions.Add(new MSBS.Region.Other { Shape = new MSB.Shape.Composite() });
        maps.Write(fixtures, "sdt/versions", versions);
        MsbFixtures<MSBS>.WriteDamaged(fixtures, "sdt", 400, "full", "names", "versions");
    }
}
