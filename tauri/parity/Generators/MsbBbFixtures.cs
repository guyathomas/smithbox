using SoulsFormats;

namespace Smithbox.Parity.Generators;

public sealed class MsbBbFixtures : IFixtureGenerator
{
    public string Crate => "sb-msb";

    public void Generate(Fixtures fixtures)
    {
        var maps = new MsbFixtures<MSBB> { CompositeShapes = false };
        maps.WriteNew(fixtures, "bb/new");
        maps.Write(fixtures, "bb/empty", new MSBB());
        maps.Write(fixtures, "bb/names", maps.Duplicates());
        maps.Write(fixtures, "bb/full", maps.Full());
        maps.Write(fixtures, "bb/branches", Branches());
        Patrols(fixtures);
        MsbFixtures<MSBB>.WriteDamaged(fixtures, "bb", 400, "full", "names", "branches");
    }

    /// <summary>Parts with texts of every length around the smallest size of their block, and every flag on its own.</summary>
    private static MSBB Branches()
    {
        var msb = new MSBB();
        msb.Events.Add(new MSBB.Event.PatrolInfo { Name = "巡回" });
        for (var length = 0; length < 36; length++)
        {
            var name = $"{length:00}";
            // The three terminators are part of the block
            var (path, description) = length % 3 == 0 ? (new string('s', length), "") : ("", new string('d', length));
            MSBB.Part part = (length % 4) switch
            {
                0 => new MSBB.Part.MapPiece(),
                1 => new MSBB.Part.Other(),
                2 => new MSBB.Part.Enemy { PatrolInfoName = "巡回" },
                _ => new MSBB.Part.Collision(),
            };
            (part.Name, part.SibPath, part.Description) = (name, path, description);
            part.PointLightShadowSource = length % 9 == 1;
            part.ShadowSource = length % 9 == 2;
            part.ShadowDest = length % 9 == 3;
            part.IsShadowOnly = length % 9 == 4;
            part.DrawByReflectCam = length % 9 == 5;
            part.DrawOnlyReflectCam = length % 9 == 6;
            part.UseDepthBiasFloat = length % 9 == 7;
            part.DisablePointLightEffect = length % 9 == 8;
            msb.Parts.Add(part);
        }
        return msb;
    }

    /// <summary>Enemies whose patrols have the same names. The C# gives them other ones when it saves, so the names are
    /// only made the same in the bytes. Every name has as many characters.</summary>
    private static void Patrols(Fixtures fixtures)
    {
        (string Unique, string Name)[] names = [("p000", "path"), ("p001", "path"), ("p002", "PATH"), ("p003", "last"), ("p004", "path")];
        var msb = new MSBB();
        msb.Events.Add(new MSBB.Event.Sound { Name = "path" });
        foreach (var (unique, _) in names)
        {
            msb.Events.Add(new MSBB.Event.PatrolInfo { Name = unique, PatrolType = msb.Events.PatrolInfo.Count });
            msb.Parts.Add(new MSBB.Part.Enemy { Name = $"enemy {unique}", PatrolInfoName = unique });
        }
        var bytes = msb.Write();
        foreach (var (unique, name) in names)
        {
            var at = bytes.AsSpan().IndexOf(System.Text.Encoding.Unicode.GetBytes("\0" + unique + "\0")[1..]);
            // The name of the event comes before those of the parts
            System.Text.Encoding.Unicode.GetBytes(name).CopyTo(bytes, at + 1);
        }
        fixtures.Bytes("bb/patrols.msb", bytes);
        fixtures.Bytes("bb/patrols.saved.msb", MSBB.Read(bytes).Write());
    }
}
