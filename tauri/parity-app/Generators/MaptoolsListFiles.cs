using System.Text;
using System.Text.Json;
using SoulsFormats;
using StudioCore.Editors.MapEditor;

namespace Smithbox.Parity.MaptoolsListFilesFixtures;

/// <summary>
/// Load lists before and after an edit of each line, part token lists, and the rows that are made for the enemies of maps.
/// </summary>
public sealed class MaptoolsListFiles : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    private static readonly string[] Texts =
    [
        "",
        "map:/a",
        "#Maps\r\nmap:/MapStudio/m10_00_00_00.msb\t# first\r\n\r\n#map:/MapStudio/m11_00_00_00.msb # off\r\n",
        "map:/a\nmap:/b#x\n \n# map:/c\n#map:/d#e\n#map:/\n#a b:/c\n\n",
        "other:/a.bin   \r\n#other:/b.bin\r\n  #x\r\n",
        "map:/a\r\nmap:/b\n#\r\n",
        "map:/日本\r\n# 日本\r\n\0\0\0\0\0\0\0\0",
        "map:/a\0\0\0\0\0\0\0\0\0\0",
    ];

    public void Generate(Fixtures fixtures)
    {
        Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
        var encoding = Encoding.GetEncoding("shift-jis");
        var cases = new List<object>();
        foreach (var text in Texts)
        {
            var data = encoding.GetBytes(text);
            var edits = new List<object>();
            var count = LoadList.Read(data).Lines.Count;
            for (var line = 0; line < count; line++)
            {
                edits.Add(Edit(data, line, "off", x => x.SetEnabled(false)));
                edits.Add(Edit(data, line, "on", x => x.SetEnabled(true)));
                edits.Add(Edit(data, line, "comment", x => x.SetComment("new")));
                edits.Add(Edit(data, line, "clear", x => x.SetComment("")));
            }
            cases.Add(new { data = Convert.ToBase64String(data), same = Convert.ToBase64String(LoadList.Read(data).Write()), edits });
        }

        var tokens = new PartsTokenIdList { IDs = [5, 0, -3, 2_000_000_000] };
        List<(AiThreadInfoBuilder.MapRef Map, int EnemyCount)> maps =
            [(new("m01_02_30_00", 0x12), 14), (new("m09_00_00_01", 0xFF), 0), (new("m50_10_99_00", 0), 3)];
        var aith = new AITH();
        aith.Entries.AddRange(AiThreadInfoBuilder.Build(maps));

        var all = new
        {
            loadLists = cases,
            tokens = Convert.ToBase64String(tokens.Write()),
            threads = Convert.ToBase64String(aith.Write()),
        };
        fixtures.Bytes("list_files/cases.json", JsonSerializer.SerializeToUtf8Bytes(all, new JsonSerializerOptions { WriteIndented = true }));
    }

    private static object Edit(byte[] data, int line, string what, Action<LoadListLine> edit)
    {
        var list = LoadList.Read(data);
        edit(list.Lines[line]);
        return new { line, what, data = Convert.ToBase64String(list.Write()) };
    }
}
