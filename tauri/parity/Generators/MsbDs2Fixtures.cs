using SoulsFormats;

namespace Smithbox.Parity.Generators;

public sealed class MsbDs2Fixtures : IFixtureGenerator
{
    public string Crate => "sb-msb";

    public void Generate(Fixtures fixtures)
    {
        Maps(MSB2.MSBFormat.DarkSouls2Scholar).WriteNew(fixtures, "ds2/new");
        foreach (var (format, name) in new[]
            { (MSB2.MSBFormat.DarkSouls2Scholar, "scholar"), (MSB2.MSBFormat.DarkSouls2LE, "le"), (MSB2.MSBFormat.DarkSouls2BE, "be") })
        {
            var maps = Maps(format);
            maps.Write(fixtures, $"ds2/{name}/empty", new MSB2 { Format = format });
            maps.Write(fixtures, $"ds2/{name}/names", maps.Duplicates());
            maps.Write(fixtures, $"ds2/{name}/full", maps.Hidden(maps.Full()));
            maps.Write(fixtures, $"ds2/{name}/branches", Branches(format));
            MsbFixtures<MSB2>.WriteDamaged(fixtures, $"ds2/{name}", 400, "full", "names", "branches");
        }
    }

    private static MsbFixtures<MSB2> Maps(MSB2.MSBFormat format) => new()
    {
        CompositeShapes = false,
        New = () => new MSB2 { Format = format },
        Complete = entry =>
        {
            if (entry is MSB2.Event.Light light)
            {
                MsbFixtures<MSB2>.Set(light, "Dummy00", new byte[2]);
                MsbFixtures<MSB2>.Set(light, "Dummy0", new uint[2]);
                MsbFixtures<MSB2>.Set(light, "Dummy1", new uint[2]);
            }
            // A new one has 0, which can't be read
            if (entry is MSB2.Part.Collision collision)
                collision.HitFilterID = MSB2.HitFilterType.Automatic;
        },
    };

    /// <summary>Names of parts around the size they are filled up to, and poses that share bones.</summary>
    private static MSB2 Branches(MSB2.MSBFormat format)
    {
        var msb = new MSB2 { Format = format };
        for (var length = 14; length < 24; length++)
            msb.Parts.Objects.Add(new() { Name = new string((char)('a' + length), length) });
        string[][] bones = [["Master", "Spine", "Master"], [], ["Neck", "", "Spine", "首"]];
        for (var i = 0; i < bones.Length; i++)
        {
            var pose = new MSB2.PartPose { PartName = i == 1 ? null : msb.Parts.Objects[i + 1].Name };
            foreach (var bone in bones[i])
                pose.Bones.Add(new() { Name = bone, Translation = new(pose.Bones.Count, i, 0.5f), Rotation = new(i, 2, 3), Scale = new(1, i, 1) });
            msb.PartPoses.Add(pose);
        }
        return msb;
    }
}
