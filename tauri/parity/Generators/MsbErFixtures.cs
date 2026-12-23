using System.Runtime.InteropServices;
using SoulsFormats;

namespace Smithbox.Parity.Generators;

public sealed class MsbErFixtures : IFixtureGenerator
{
    public string Crate => "sb-msb";

    public void Generate(Fixtures fixtures)
    {
        var maps = new MsbFixtures<MSBE>();
        maps.WriteNew(fixtures, "er/new");
        maps.Write(fixtures, "er/empty", new MSBE());
        maps.Write(fixtures, "er/names", maps.Duplicates());

        var full = maps.Full();
        // Other routes and models keep the number they were read with
        MsbFixtures<MSBE>.Set(full.Routes.Others[1], "OtherID", 1234);
        MsbFixtures<MSBE>.Set(full.Events.Others[1], "OtherID", 5678);
        maps.Write(fixtures, "er/full", full);

        var versions = new MSBE();
        versions.Models.Version = 1;
        versions.Events.Version = -2;
        versions.Regions.Version = 3;
        versions.Routes.Version = 4;
        MsbFixtures<MSBE>.Set(versions.Layers, "Version", 5);
        versions.Parts.Version = 6;
        versions.Regions.Add(new MSBE.Region.Other { Shape = new MSB.Shape.Composite() });
        maps.Write(fixtures, "er/versions", versions);
        MsbFixtures<MSBE>.WriteDamaged(fixtures, "er", 400, "full", "names", "versions");

        // C# only writes entries grouped by kind, so the order of the file is changed afterwards
        var shuffled = Shuffled(maps.Duplicates().Write());
        fixtures.Bytes("er/shuffled.msb", shuffled);
        fixtures.Bytes("er/shuffled.saved.msb", MSBE.Read(shuffled).Write());
    }

    /// <summary>Puts the entries of every param in another order.</summary>
    private static byte[] Shuffled(byte[] bytes)
    {
        var random = new Random(1);
        for (var param = 0x10; param != 0;)
        {
            var count = BitConverter.ToInt32(bytes, param + 4) - 1;
            var offsets = MemoryMarshal.Cast<byte, long>(bytes.AsSpan(param + 0x10, count * 8));
            random.Shuffle(offsets);
            param = (int)BitConverter.ToInt64(bytes, param + 0x10 + count * 8);
        }
        return bytes;
    }
}
