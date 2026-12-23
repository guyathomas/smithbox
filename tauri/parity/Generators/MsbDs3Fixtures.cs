using System.Text;
using SoulsFormats;

namespace Smithbox.Parity.Generators;

public sealed class MsbDs3Fixtures : IFixtureGenerator
{
    public string Crate => "sb-msb";

    public void Generate(Fixtures fixtures)
    {
        var maps = new MsbFixtures<MSB3>
        {
            CompositeShapes = false,
            // A new part has none, which is written in another way than the empty one it is when read
            Complete = entry =>
            {
                if (entry is MSB3.Part part)
                    part.SibPath = "";
            },
        };
        maps.WriteNew(fixtures, "ds3/new");
        maps.Write(fixtures, "ds3/empty", new MSB3());
        maps.Write(fixtures, "ds3/names", maps.Duplicates());
        maps.Write(fixtures, "ds3/full", maps.Full());
        maps.Write(fixtures, "ds3/branches", Branches());

        var part = new MSB3();
        part.Parts.Add(new MSB3.Part.Player());
        fixtures.Bytes("ds3/part.msb", part.Write());

        MsbFixtures<MSB3>.WriteDamaged(fixtures, "ds3", 400, "full", "names", "branches");
        fixtures.Bytes("ds3/offsets/damaged.txt", Encoding.ASCII.GetBytes(Offsets(fixtures)));
    }

    /// <summary>What needs more than one entry of a kind: regions with and without data, and poses that share bones.</summary>
    private static MSB3 Branches()
    {
        var msb = new MSB3();
        msb.Regions.Add(new MSB3.Region.EnvironmentMapPoint { Name = "with", UnkT00 = 0x100 });
        msb.Regions.Add(new MSB3.Region.EnvironmentMapPoint { Name = "without", UnkT00 = 0, SaveTypeData = false });
        msb.Regions.Add(new MSB3.Region.MufflingBox { Name = "box", UnkT00 = 5, UnkA = [1, 2, 3], UnkB = [-4, 5] });
        msb.Parts.Add(new MSB3.Part.Object { Name = "a", SibPath = "" });
        msb.Parts.Add(new MSB3.Part.Object { Name = "b", SibPath = "path" });
        string[][] bones = [["Master", "Spine", "Master"], [], ["Neck", null, "Spine", null, "首"]];
        for (var i = 0; i < bones.Length; i++)
        {
            var pose = new MSB3.PartsPose { PartName = i == 1 ? null : i == 0 ? "b" : "a" };
            foreach (var bone in bones[i])
                pose.Bones.Add(new() { Name = bone, Translation = new(pose.Bones.Count, i, 0.5f), Rotation = new(i, 2, 3), Scale = new(1, i, 1) });
            msb.PartsPoses.Add(pose);
        }
        return msb;
    }

    /// <summary>What becomes of regions whose data is missing or isn't expected, in the form of WriteDamaged.</summary>
    private static string Offsets(Fixtures fixtures)
    {
        var bytes = File.ReadAllBytes(Path.Join(fixtures.Directory, "ds3/full.msb"));
        var position = 0x10L;
        for (var i = 0; i < 2; i++)
            position = BitConverter.ToInt64(bytes, (int)position + 8 + 8 * BitConverter.ToInt32(bytes, (int)position + 4));
        var count = BitConverter.ToInt32(bytes, (int)position + 4) - 1;
        var text = new StringBuilder(">ds3/full\n");
        for (var i = 0; i < count; i++)
        {
            var offset = (int)BitConverter.ToInt64(bytes, (int)position + 0x10 + 8 * i) + 0x58;
            // Nothing, then the numbers of the shape and the position, which a region without data shouldn't have
            foreach (var value in new[] { 0, 0x10 })
            {
                var damaged = bytes.ToArray();
                BitConverter.GetBytes(value).CopyTo(damaged, offset);
                foreach (var lenient in new[] { false, true })
                {
                    BinaryReaderEx.IgnoreAsserts = lenient;
                    text.Append($"{offset:X} {Convert.ToHexString(BitConverter.GetBytes(value))} {MsbFixtures<MSB3>.Outcome(damaged)}{(lenient ? " lenient" : "")}\n");
                    BinaryReaderEx.IgnoreAsserts = false;
                }
            }
        }
        return text.ToString();
    }
}
