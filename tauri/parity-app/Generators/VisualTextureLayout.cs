using StudioCore.Editors.TextureViewer;
using System.Text;

namespace Smithbox.Parity.VisualTextureLayoutFixtures;

/// <summary>
/// Random layouts of icon sheets (layouts.json): what C# finds free on them, how it names new cells, what it says is wrong with them,
/// how large a cell gets on the low sheet, and the text of the files after edits and after those are undone.
/// </summary>
public sealed class VisualTextureLayout : IFixtureGenerator
{
    public string Crate => "ed-texture";

    private static readonly string[] Families = ["MENU_ItemIcon_", "MENU_MAP_", "WP_A_", "KG_a1_b", "Title"];

    public void Generate(Fixtures fixtures)
    {
        fixtures.Json("layouts/layouts.json", Enumerable.Range(0, 24).Select(seed => Case(new Random(seed))).ToList());
        string[] names = ["MENU_ItemIcon_00123.png", "a1b2.png", "a1b2c", "none.png", ".hidden", "009", "", "a.b3.png", "x_1_2_3.tif", "Ü7ß.png", "a.dds2"];
        fixtures.Json("layouts/names.json", names.Select(name => new
        {
            Name = name,
            Next = LayoutGeometry.NextName(Atlas(Text([(name, 0, 0, 1, 1)], new Random(1), false)), null),
            Like = Like(name),
            Family = LayoutGeometry.NamePrefix(name),
        }).ToList());
    }

    private static string Like(string name)
    {
        var atlas = Atlas(Text([(name, 0, 0, 1, 1)], new Random(1), false));
        return LayoutGeometry.NextName(atlas, atlas.SubTextures[0]);
    }

    private static TextureAtlas Atlas(string text) => new(LayoutDocument.Parse(Encoding.UTF8.GetBytes(text)).Elements.First());

    private static string Text(List<(string Name, int X, int Y, int W, int H)> cells, Random random, bool extra)
    {
        var text = new StringBuilder("<?xml version=\"1.0\"?>\r\n<TextureAtlas imagePath=\"W:\\x\\SB_Icon.tif\"");
        if (random.Next(2) == 0)
            text.Append($" width=\"{256 << random.Next(2)}\" height=\"256\"");
        text.Append('>');
        foreach (var (name, x, y, w, h) in cells)
        {
            text.Append(random.Next(8) == 0 ? "\r\n  <!-- a cell -->" : "").Append(random.Next(12) == 0 ? "" : "\r\n\t");
            text.Append($"<SubTexture name=\"{name}\" x=\"{x}\" y='{y}'  width=\"{w}\" height=\"{h}\"");
            if (extra)
                text.Append(random.Next(2) == 0 ? $" half=\"1\" originalWidth=\"{w * 2}\" originalHeight=\"{h * 2}\"" : $" half=\"0\" originalWidth=\"{w}\" originalHeight=\"{h}\"");
            text.Append(random.Next(2) == 0 ? "/>" : " ></SubTexture>");
        }
        return text.Append("\r\n</TextureAtlas>\r\n").ToString();
    }

    private static object Case(Random random)
    {
        int[] sizes = [20, 32, 40, 64];
        var size = sizes[random.Next(sizes.Length)];
        var gap = random.Next(3) * 2;
        var cells = new List<(string, int, int, int, int)>();
        foreach (var i in Enumerable.Range(0, random.Next(40)))
        {
            var isOdd = random.Next(6) == 0;
            var w = isOdd ? random.Next(-1, 90) : size;
            var h = isOdd ? random.Next(0, 90) : size;
            var x = isOdd ? random.Next(-10, 250) : random.Next(6) * (size + gap);
            var y = isOdd ? random.Next(-10, 250) : random.Next(6) * (size + gap);
            cells.Add(($"{Families[random.Next(Families.Length)]}{random.Next(60):D3}{(random.Next(8) == 0 ? "" : ".png")}", x, y, w, h));
        }
        var low = cells.Where(_ => random.Next(4) != 0).Select(c => (c.Item1, c.Item2 / 2, c.Item3 / 2, random.Next(3) == 0 ? c.Item4 : c.Item4 / 2, c.Item5 / 2)).ToList();
        var isExtra = random.Next(2) == 0;
        var text = Text(cells, random, isExtra);
        var lowText = Text(low, random, isExtra);
        var (atlas, lowAtlas) = (Atlas(text), Atlas(lowText));
        var templates = Enumerable.Range(0, Math.Min(cells.Count, 5)).Select(_ => random.Next(cells.Count)).Append(-1).ToList();
        var spots = Enumerable.Range(0, 5).Select(_ => (random.Next(120), random.Next(120))).Append((300, 4)).ToList();
        return new
        {
            Text = text,
            Low = lowText,
            Next = templates.Select(i =>
            {
                var template = i < 0 ? null : atlas.SubTextures[i];
                return new { Template = i, Name = LayoutGeometry.NextName(atlas, template), Slot = Show(LayoutGeometry.NextSlot(atlas, template, 256, 256)) };
            }).ToList(),
            Spots = spots.Select(s => new { W = s.Item1, H = s.Item2, Spot = Show(LayoutGeometry.FindFreeSpot(atlas.SubTextures.Select(CellRect.Of), s.Item1, s.Item2, 256, 256)) }).ToList(),
            Scale = LayoutGeometry.TwinScale(atlas, lowAtlas),
            Scales = Families.Select(f => $"{f}001.png").Concat(cells.Take(3).Select(c => c.Item1)).Select(n => new { Name = n, Scale = LayoutGeometry.TwinScaleFor(atlas, lowAtlas, n) }).ToList(),
            Issues = LayoutGeometry.Check(atlas, 256, 256).Select(i => new { i.Kind, i.Message, Cells = i.Cells.Select(cell => atlas.SubTextures.IndexOf(cell)).ToList() }).ToList(),
            Edits = Edits(text, random),
        };
    }

    private static int[] Show(CellRect? r) => r is { } rect ? [rect.X, rect.Y, rect.W, rect.H] : null;

    /// <summary>Random edits with the text of the file after each. The actions of the editor do the same with these.</summary>
    private static List<object> Edits(string text, Random random)
    {
        var document = LayoutDocument.Parse(Encoding.UTF8.GetBytes(text));
        var atlas = new TextureAtlas(document.Elements.First());
        var edits = new List<object>();
        foreach (var step in Enumerable.Range(0, 6))
        {
            var count = atlas.SubTextures.Count;
            var index = random.Next(count + 1);
            var kind = count == 0 ? "Insert" : new[] { "Insert", "Remove", "PutBack", "Set" }[random.Next(4)];
            index = kind == "Insert" ? index : Math.Min(index, count - 1);
            var template = count == 0 ? -1 : random.Next(count);
            var name = $"New & \"{step}\"";
            switch (kind)
            {
                case "Insert":
                    atlas.Insert(atlas.CreateLike(template < 0 ? null : atlas.SubTextures[template], name, step, 1, 30, 31), index);
                    break;
                case "Remove":
                    atlas.Remove(atlas.SubTextures[index]);
                    break;
                case "PutBack":
                    var cell = atlas.SubTextures[index];
                    atlas.Remove(cell);
                    atlas.Insert(cell, index);
                    break;
                case "Set":
                    atlas.SubTextures[index].Name = name;
                    atlas.SubTextures[index].Half = "1";
                    break;
            }
            edits.Add(new { Kind = kind, Index = index, Template = template, Name = name, X = step, Text = Encoding.UTF8.GetString(document.ToBytes()) });
        }
        return edits;
    }
}
