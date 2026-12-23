using SoulsFormats;

namespace Smithbox.Parity.Generators;

public sealed class MsbDs1Fixtures : IFixtureGenerator
{
    public string Crate => "sb-msb";

    public void Generate(Fixtures fixtures)
    {
        foreach (var bigEndian in new[] { false, true })
        {
            var end = bigEndian ? "-be" : "";
            var maps = new MsbFixtures<MSB1>
            {
                CompositeShapes = false,
                Unicode = false,
                New = () => new() { BigEndian = bigEndian },
                // A new generator has no indices, which are only filled in when it is written
                Complete = entry =>
                {
                    if (entry is MSB1.Event.Generator generator)
                        (generator.SpawnPointIndices, generator.SpawnPartIndices) = (new int[4], new int[32]);
                },
                // They follow the names
                Skip = property => property.Name.EndsWith("Index") || property.Name.EndsWith("Indices"),
            };
            if (!bigEndian)
                maps.WriteNew(fixtures, "ds1/new");
            maps.Write(fixtures, $"ds1/empty{end}", new MSB1 { BigEndian = bigEndian });
            maps.Write(fixtures, $"ds1/names{end}", maps.Duplicates());
            maps.Write(fixtures, $"ds1/full{end}", maps.Full());
            maps.Write(fixtures, $"ds1/branches{end}", Branches(bigEndian));
        }
        MsbFixtures<MSB1>.WriteDamaged(fixtures, "ds1", 250, "full", "names", "branches", "full-be", "names-be", "branches-be");
    }

    /// <summary>Parts with texts of every length around the smallest size of their block.</summary>
    private static MSB1 Branches(bool bigEndian)
    {
        var msb = new MSB1 { BigEndian = bigEndian };
        msb.Models.Add(new MSB1.Model.MapPiece { Name = "地形", SibPath = "N:\\モデル.sib" });
        msb.Events.Add(new MSB1.Event.Light { Name = "環境" });
        msb.Events.Add(new MSB1.Event.Environment { Name = "空" });
        msb.Events.Add(new MSB1.Event.Environment { Name = "環境" });
        for (var length = 0; length < 24; length++)
            msb.Parts.Add(new MSB1.Part.MapPiece { Name = $"{length:00}", SibPath = new string('s', length), ModelName = "地形" });
        msb.Parts.Add(new MSB1.Part.Collision { Name = "ソ表", SibPath = "", EnvLightMapSpotName = "環境" });
        return msb;
    }
}
