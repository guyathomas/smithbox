using SoulsFormats;

namespace Smithbox.Parity.Generators;

public sealed class MsbDesFixtures : IFixtureGenerator
{
    public string Crate => "sb-msb";

    public void Generate(Fixtures fixtures)
    {
        var maps = new MsbFixtures<MSBD> { CompositeShapes = false, Unicode = false };
        maps.WriteNew(fixtures, "des/new");
        maps.Write(fixtures, "des/empty", new MSBD());
        maps.Write(fixtures, "des/names", maps.Duplicates());
        maps.Write(fixtures, "des/full", maps.Full());
        maps.Write(fixtures, "des/branches", Branches());
        MsbFixtures<MSBD>.WriteDamaged(fixtures, "des", 400, "full", "names", "branches");
    }

    /// <summary>Parts with texts of every length around the smallest size of their block, and trees of every padding.</summary>
    private static MSBD Branches()
    {
        var msb = new MSBD();
        msb.Models.Add(new MSBD.Model.MapPiece { Name = "地形", SibPath = "N:\\モデル.sib" });
        for (var length = 0; length < 20; length++)
            msb.Parts.Add(new MSBD.Part.MapPiece { Name = $"{length:00}", SibPath = new string('s', length), ModelName = "地形" });
        msb.Parts.Add(new MSBD.Part.Player { Name = "ソ表", SibPath = "" });
        for (var count = 0; count < 9; count++)
        {
            var tree = new MSBD.Tree
            {
                Unk00 = count, Unk04 = 1.5f, Unk08 = -2, Unk0C = count + 1, Unk10 = 3, Unk14 = 4, Unk18 = 5, Unk1C = -1,
                Unk20 = 6, Unk24 = 7, Unk28 = 8, Unk2C = 0x01020304, Unk30 = float.MaxValue,
            };
            for (var i = 0; i < count; i++)
                tree.UnkShorts.Add((short)(i * 0x102 - 1));
            msb.Trees.Add(tree);
        }
        return msb;
    }
}
