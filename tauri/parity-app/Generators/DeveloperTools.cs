using System.Security.Cryptography;
using System.Text.Json;
using StudioCore.Application;

namespace Smithbox.Parity;

/// <summary>Exercise the Developer panel's exporters against a synthetic archive list.</summary>
public sealed class DeveloperTools : IFixtureGenerator
{
    public string Crate => "ed-tools";

    public void Generate(Fixtures fixtures)
    {
        const string archive = "#Data0\r\n/map/MapStudio/m10_03_00_00.msb.dcx\r\n" +
            "/map/mapstudio/m10_03_00_00.msb.dcx\n/menu/en/Item.msgbnd.dcx\n#Data1\n" +
            "/chr/c0000.anibnd.dcx\n/chr/c0001\n/chr/c0002.dcx\n#Other\n/menu/en/Item.msgbnd.dcx\n";
        var temp = Directory.CreateTempSubdirectory("smithbox-developer-");
        var source = Path.Join(temp.FullName, Path.GetRandomFileName());
        var destination = Path.Join(AppContext.BaseDirectory, Path.GetFileName(source) + ".json");
        try
        {
            File.WriteAllText(source, archive);
            new FileDictionaryGenerator().GenerateFileDictionaryFromUXM(source);
            var entries = JsonSerializer.Deserialize<JsonElement>(File.ReadAllText(destination));
            var layout = new WorldMapLayoutGenerator { _folderPath = temp.FullName };
            var layouts = new[] { false, true }.Select(dlc =>
            {
                layout.GenerateDLC = dlc;
                layout.GenerateMap();
                var path = Path.Join(temp.FullName, "layout_export.txt");
                var lines = File.ReadAllLines(path);
                return new
                {
                    Dlc = dlc, Count = lines.Length, First = lines.First(), Last = lines.Last(),
                    Hash = Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(path)))
                };
            }).ToArray();
            fixtures.Json("developer/exports.json", new { Source = archive, Dictionary = entries, Layouts = layouts });
        }
        finally
        {
            if (File.Exists(destination))
                File.Move(destination, Path.Join(temp.FullName, "output.json"));
            temp.Delete(true);
        }
    }
}
