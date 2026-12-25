using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.ParamEditor;
using StudioCore.Editors.TextureViewer;
using StudioCore.Renderer;
using System.Runtime.CompilerServices;
using System.Text;

namespace Smithbox.Parity.RendererIconsFixtures;

/// <summary>
/// Which cell of a sheet an icon is, and which cells it hides: with random layouts in the binders of the menus (binders.json), and
/// with those that come with Smithbox, one of the project over them, and sheets that none describes (grids.json).
/// </summary>
public sealed class RendererIcons : IFixtureGenerator
{
    public string Crate => "ed-texture";

    private const string Hi = "/menu/hi/01_common", Low = "/menu/low/01_common";
    private static readonly string[] Prefixes = ["MENU_ItemIcon_", "ICON_", "WP_A_", "WP_R_", "WP_L_"];

    public void Generate(Fixtures fixtures)
    {
        fixtures.Json("icons/binders.json", Enumerable.Range(0, 6).Select(seed => Binders(new Random(seed))).ToList());
        fixtures.Json("icons/grids.json", new[] { Grids(ProjectType.DS3, "DS3"), Grids(ProjectType.BB, "BB") });
    }

    private static T New<T>()
    {
        var made = (T)RuntimeHelpers.GetUninitializedObject(typeof(T));
        GC.SuppressFinalize(made);
        return made;
    }

    private static FileDictionaryEntry Entry(string path, string extension) => new()
    {
        Path = $"{path}.{extension}.dcx",
        Folder = path[..path.LastIndexOf('/')],
        Filename = path[(path.LastIndexOf('/') + 1)..],
        Extension = extension,
    };

    private static ProjectEntry Project(ProjectType game, IEnumerable<(FileDictionaryEntry, Dictionary<string, string>)> containers, params string[] tpfs)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectType = game } };
        project.Locator = New<ProjectFileLocator>();
        project.Locator.TextureFiles = new() { Entries = [.. tpfs.Select(tpf => Entry(tpf, "tpf"))] };
        project.Handler = New<ProjectEditorHandler>();
        project.Handler.TextureData = New<TextureData>();
        var bank = project.Handler.TextureData.PrimaryBank = New<TextureBank>();
        bank.ShoeboxEntries = new();
        foreach (var (entry, layouts) in containers)
        {
            var container = New<ShoeboxLayoutContainer>();
            container.Layouts = layouts.ToDictionary(l => l.Key, l => new ShoeboxLayout(l.Key, Encoding.UTF8.GetBytes(l.Value), null, null));
            bank.ShoeboxEntries.Add(entry, container);
        }
        return project;
    }

    private static string Cell(string name, int x, int y, int size) =>
        $"<SubTexture name=\"{name}\" x=\"{x}\" y=\"{y}\" width=\"{size}\" height=\"{size}\" half=\"0\"/>";

    private static string Line(IconSource s) => $"{s.Sheet}|{s.Layout}|{s.SubTexture.Name}|{s.SubTexture.X}|{s.SubTexture.Y}|{s.SubTexture.Width}|{s.SubTexture.Height}";

    private static object Found(IconSource source) =>
        source == null ? null : new { Tpf = source.Tpf?.Path, Cell = Line(source), Hidden = source.Shadowed.Select(Line).ToList() };

    private static object Group(IconConfigurationEntry g) =>
        new { g.Name, g.File, Prefix = g.SubTexturePrefix, Sheets = g.InternalFiles, Restrict = g.RestrictToInternalFiles };

    private static object Binders(Random random)
    {
        Dictionary<string, string> Layouts() => Enumerable.Range(0, 6).ToDictionary(sheet => $@"N:\GR\data\Menu\Sheet_{sheet}.layout", sheet =>
        {
            var type = random.Next(3) == 0 ? $" type=\"Other, group_{random.Next(3)}\"" : "";
            var cells = Enumerable.Range(0, 10).Select(_ =>
            {
                var number = $"{random.Next(12)}".PadLeft(random.Next(1, 6), '0');
                var end = random.Next(8) switch { 0 => "d", 1 => "_073", 2 => "_Name", _ => "" };
                var start = random.Next(12) == 0 ? "KG_" : "";
                return Cell($"{start}{Prefixes[random.Next(Prefixes.Length)]}{number}{end}{(random.Next(4) == 0 ? "" : ".png")}", random.Next(4) * 32, random.Next(4) * 32, 32);
            });
            // Slashes, because this can run where a backslash separates nothing
            return $"<TextureAtlas imagePath=\"W:/Menu/Sheet_{sheet}.tif\"{type}>{string.Concat(cells)}</TextureAtlas>";
        });
        var (hi, low) = (Layouts(), Layouts());
        var project = Project(ProjectType.ER, [(Entry(Hi, "sblytbnd"), hi), (Entry(Low, "sblytbnd"), low)], Hi, Low);
        var index = new IconIndex(project);
        var groups = Enumerable.Range(0, 5).Select(group => new IconConfigurationEntry
        {
            Name = $"Group_{group}",
            File = random.Next(2) == 0 ? "01_common" : "other",
            SubTexturePrefix = group == 4 ? "AC6-Weapon" : Prefixes[group % 2],
            InternalFiles = [.. Enumerable.Range(0, 6).OrderBy(_ => random.Next()).Take(random.Next(4)).Select(sheet => random.Next(2) == 0 ? $"Sheet_{sheet}" : $"sheet_{sheet}")],
            RestrictToInternalFiles = random.Next(3) switch { 0 => null, 1 => false, _ => true },
        }).ToList();
        return new
        {
            Hi = hi,
            Low = low,
            Groups = groups.Select(Group).ToList(),
            Icons = groups.Select(g => Enumerable.Range(0, 13).Select(id => Found(index.Find(g, IconIndex.GetPrefixes(g, null), id))).ToList()).ToList(),
        };
    }

    private static object Grids(ProjectType game, string folder)
    {
        var assets = Path.Join(AppContext.BaseDirectory, "Assets", "PARAM", folder);
        var layouts = Directory.GetFiles(Path.Join(assets, "Icon Layouts"), "*.layout").Order(StringComparer.Ordinal)
            .ToDictionary(path => Path.GetFileName(path), File.ReadAllText);
        var own = $"<TextureAtlas imagePath=\"MENU_Mine.png\" type=\"Item, Status\">{Cell("ICON_90001.png", 0, 0, 40)}{Cell("ICON_90002.png", 40, 0, 40)}</TextureAtlas>";
        var name = game == ProjectType.BB ? "common" : "01_common";
        var project = Project(game, [(new FileDictionaryEntry { Filename = "Icon Layouts" }, new Dictionary<string, string> { ["project:Mine.layout"] = own }.Concat(layouts).ToDictionary())], $"/menu/{name}");
        var index = new IconIndex(project);
        var groups = Directory.GetFiles(Path.Join(assets, "Icon Configurations"), "*.json").Order(StringComparer.Ordinal)
            .Select(path => System.Text.Json.JsonSerializer.Deserialize<IconConfigurationEntry>(File.ReadAllText(path))).ToList();

        (string Name, int Width, int Height)[] sheets =
        [
            ("MENU_Mine", 80, 40), ("MENU_Icon_00009", 500, 330), ("MENU_Icon_03015", 480, 160), ("MENU_Icon_99001", 320, 320), ("MENU_Icon_99002", 60, 60),
            ("menu_icon_99003", 320, 320), ("MENU_Icon_00001", 160, 160), ("MENU_Other", 320, 320),
        ];
        var tpf = new TPF { Platform = TPF.TPFPlatform.PC };
        foreach (var (sheet, width, height) in sheets)
        {
            var dds = new byte[128];
            "DDS "u8.CopyTo(dds);
            BitConverter.TryWriteBytes(dds.AsSpan(12), height);
            BitConverter.TryWriteBytes(dds.AsSpan(16), width);
            tpf.Textures.Add(new TPF.Texture { Name = sheet, Bytes = dds });
        }
        foreach (var group in groups)
        {
            if (index.NeedsSheetScan(group, out var entry))
                index.AddGeneratedSheets(entry, tpf, groups);
        }

        var icons = groups.ToDictionary(g => g.Name, g => Enumerable.Range(0, 100000)
            .Select(id => (Id: id, Source: index.Find(g, IconIndex.GetPrefixes(g, null), id)))
            .Where(i => i.Source != null && (i.Source.Layout == "generated grid" || i.Source.Shadowed.Count > 0 || i.Id % 97 == 0 || i.Id > 90000))
            .ToDictionary(i => $"{i.Id}", i => Found(i.Source)));
        return new { Game = $"{game}", Own = own, Tpf = $"/menu/{name}.tpf.dcx", Sheets = sheets.Select(s => new { s.Name, s.Width, s.Height }).ToList(), Icons = icons };
    }
}
