using SoulsFormats;
using StudioCore.Editors.TextureViewer;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;

namespace Smithbox.Parity.VisualTextureGfxUiFixtures;

/// <summary>
/// Random Scaleform movies: what C# has on their display lists at some frames (movies.json), what edits of instances make of the
/// file, how icons of items get into the pages of a movie (icons.json), and which image is shown for which name (substitutes.json).
/// </summary>
public sealed class VisualTextureGfxUi : IFixtureGenerator
{
    public string Crate => "ed-texture";

    public void Generate(Fixtures fixtures)
    {
        fixtures.Json("movies/movies.json", Enumerable.Range(0, 12).Select(seed => Case(new Random(seed))).ToList());
        fixtures.Json("movies/icons.json", Enumerable.Range(0, 5).Select(seed => IconCase(new Random(seed))).ToList());
        fixtures.Json("movies/substitutes.json", Substitutes());
    }

    private static readonly GFX.Tag Show = new() { Code = GFX.TagCode.ShowFrame, Data = [] };
    private static readonly GFX.Tag End = new() { Code = GFX.TagCode.End, Data = [] };

    private static GFX.Rect Rect(Random random)
    {
        var (x, y) = (random.Next(-400, 400), random.Next(-400, 400));
        return new() { XMin = x, YMin = y, XMax = x + random.Next(4000), YMax = y + random.Next(2000) };
    }

    private static string Hash(byte[] bytes)
    {
        var hash = 0xcbf29ce484222325;
        foreach (var b in bytes)
            hash = (hash ^ b) * 0x100000001b3;
        return $"{hash:x16}";
    }

    private static GFX.PlaceObject Place(Random random, int characters)
    {
        var is3 = random.Next(3) == 0;
        var place = new GFX.PlaceObject
        {
            Code = is3 ? GFX.TagCode.PlaceObject3 : GFX.TagCode.PlaceObject2,
            Depth = (ushort)random.Next(1, 5),
            Move = random.Next(2) == 0,
        };
        if (!place.Move || random.Next(4) == 0)
            place.CharacterId = (ushort)random.Next(1, characters + 2);
        if (random.Next(4) != 0)
        {
            place.Matrix = new() { TranslateX = random.Next(-6000, 6000), TranslateY = random.Next(-6000, 6000) };
            if (random.Next(2) == 0)
                (place.Matrix.HasScale, place.Matrix.ScaleX, place.Matrix.ScaleY) = (true, random.Next(-0x20000, 0x30000), random.Next(0x30000));
            if (random.Next(3) == 0)
                (place.Matrix.HasRotate, place.Matrix.RotateSkew0, place.Matrix.RotateSkew1) = (true, random.Next(-0x10000, 0x10000), random.Next(-0x10000, 0x10000));
        }
        if (random.Next(3) == 0)
        {
            var color = place.ColorTransform = new() { HasMult = random.Next(3) != 0, HasAdd = random.Next(2) == 0 };
            if (color.HasMult)
                (color.RedMult, color.GreenMult, color.BlueMult, color.AlphaMult) = (random.Next(257), random.Next(257), random.Next(400), random.Next(5) * 64);
            if (color.HasAdd)
                (color.RedAdd, color.GreenAdd, color.BlueAdd, color.AlphaAdd) = (random.Next(-255, 256), random.Next(256), 0, random.Next(-60, 60));
        }
        if (random.Next(3) == 0)
            place.Name = $"Name_{random.Next(9)}";
        if (random.Next(12) == 0)
            place.ClipDepth = (ushort)(place.Depth + 1);
        if (is3 && random.Next(3) == 0)
            place.Visible = (byte)random.Next(2);
        if (is3 && random.Next(4) == 0)
            place.Filters = [new() { Type = GFX.FilterType.Blur, Data = new byte[9] }];
        return place;
    }

    private static List<GFX.Tag> Timeline(Random random, int characters, int frames)
    {
        var tags = new List<GFX.Tag>();
        foreach (var frame in Enumerable.Range(0, frames))
        {
            if (random.Next(3) == 0)
                tags.Add(new GFX.FrameLabel { Code = GFX.TagCode.FrameLabel, Name = $"label{frame}", Extra = [] });
            foreach (var _ in Enumerable.Range(0, random.Next(1, 4)))
                tags.Add(random.Next(6) == 0 ? new GFX.RemoveObject2 { Code = GFX.TagCode.RemoveObject2, Depth = (ushort)random.Next(1, 5) } : Place(random, characters));
            tags.Add(Show);
        }
        tags.Add(End);
        return tags;
    }

    private static GFX Read(GFX movie) => GFX.Read(movie.Write());

    private static GFX Movie(Random random)
    {
        const int Characters = 10;
        var movie = new GFX { FrameSize = new() { XMax = 38400, YMax = 21600 }, FrameRate = 60 << 8, FrameCount = 4, PaddingAlignment = 16 };
        foreach (var id in Enumerable.Range(1, Characters))
        {
            movie.Tags.Add(random.Next(5) switch
            {
                0 => new GFX.DefineExternalImage2 { Code = GFX.TagCode.GfxDefineExternalImage2, Id = (uint)id, BitmapFormat = 13, TargetWidth = (ushort)random.Next(300), TargetHeight = (ushort)random.Next(300), ExportName = "", FileName = $"MENU_{id}.tga", Extra = [] },
                1 => new GFX.DefineShape { Code = GFX.TagCode.DefineShape3, Id = (ushort)id, Bounds = Rect(random), Records = [1, 0, 200, 100, 50, 128, 0, 0x10, 0] },
                2 => new GFX.DefineEditText { Code = GFX.TagCode.DefineEditText, Id = (ushort)id, Bounds = Rect(random), FontId = 3, FontHeight = 400, TextColor = System.Drawing.Color.FromArgb(255, 1, 2, 3), Layout = new() { Align = GFX.TextAlign.Center }, InitialText = "Text" },
                // Some have themselves in them
                _ => new GFX.DefineSprite { Code = GFX.TagCode.DefineSprite, Id = (ushort)id, FrameCount = 3, Tags = Timeline(random, Characters, random.Next(1, 4)) },
            });
        }
        movie.Tags.AddRange(Timeline(random, Characters, 4));
        return movie;
    }

    private static float[] Values(Vector4 v) => [v.X, v.Y, v.Z, v.W];
    private static float[] Values(Matrix3x2 m) => [m.M11, m.M12, m.M21, m.M22, m.M31, m.M32];

    private static object Case(Random random)
    {
        var movie = Read(Movie(random));
        var contents = new MovieContents(new() { Path = "/menu/a.gfx" }, movie);
        var scenes = new List<object>();
        foreach (var root in Enumerable.Range(0, 5))
        {
            var scene = new MovieScene(contents) { RootFrame = root };
            foreach (var id in contents.Characters.Keys.Where(_ => random.Next(2) == 0))
                scene.SpriteFrames[id] = random.Next(4);
            scene.Update();
            var nodes = scene.Roots.SelectMany(n => n.SelfAndDescendants()).ToList();
            scenes.Add(new
            {
                Root = root,
                Sprites = scene.SpriteFrames.OrderBy(f => f.Key).ToDictionary(f => $"{f.Key}", f => f.Value),
                Nodes = nodes.Select(n => new
                {
                    Parent = n.Parent == null ? -1 : nodes.IndexOf(n.Parent),
                    n.Depth,
                    Character = n.CharacterId,
                    Path = n.NamePath,
                    ClipDepth = (int?)n.ClipDepth ?? -1,
                    n.Hidden,
                    Keyframes = n.Track?.KeyframeCount ?? 0,
                    World = Values(n.World),
                    Mult = Values(n.Mult),
                    Add = Values(n.Add),
                    Bounds = n.HasBounds ? new[] { n.BoundsMin.X, n.BoundsMin.Y, n.BoundsMax.X, n.BoundsMax.Y } : null,
                    WorldBounds = n.WorldMin.X <= n.WorldMax.X ? new[] { n.WorldMin.X, n.WorldMin.Y, n.WorldMax.X, n.WorldMax.Y } : null,
                    Drawn = n.IsDrawn,
                    Shows = n.DisplaysSomething,
                }).ToList(),
                Drawn = scene.DrawOrder.Select(n => nodes.IndexOf(n)).ToList(),
                Edits = nodes.Count == 0 ? [] : Enumerable.Range(0, 8).Select(_ => Edit(random, contents, nodes)).ToList(),
            });
        }
        return new
        {
            Movie = Convert.ToBase64String(movie.Write()),
            Uses = contents.SpriteUses.OrderBy(u => u.Key).ToDictionary(u => $"{u.Key}", u => u.Value),
            Labels = MovieScene.Labels(movie.Tags).Select(l => $"{l.Frame} {l.Label.Name}").ToList(),
            Scenes = scenes,
        };
    }

    [UnsafeAccessor(UnsafeAccessorKind.Method, Name = "set_Contents")]
    private static extern void SetContents(MovieView view, MovieContents contents);

    private static readonly MethodInfo Decompose = typeof(MovieView).GetMethod("Decompose", BindingFlags.NonPublic | BindingFlags.Static);
    private static readonly MethodInfo Compose = typeof(MovieView).GetMethod("Compose", BindingFlags.NonPublic | BindingFlags.Static);

    /// <summary>One edit as the window makes it, the hash of the file after it, and the movie as it was.</summary>
    private static object Edit(Random random, MovieContents contents, List<MovieNode> nodes)
    {
        var index = random.Next(nodes.Count);
        var node = nodes[index];
        var isWhole = random.Next(2) == 0;
        var view = new MovieView(null, null) { MoveWholeTrack = isWhole };
        SetContents(view, contents);
        var keyframe = node.MatrixSource ?? node.Origin;
        var value = random.Next(-20000, 20000) / 100f;
        var (sx, sy, rot) = ((float, float, float))Decompose.Invoke(null, [node.Local]);
        var before = contents.Movie.AllTags().Where(t => t is GFX.PlaceObject).Select(t => (Tag: t, Bytes: t.GetBytes())).ToList();

        var kind = new[] { "Move", "X", "Y", "ScaleX", "ScaleY", "Rotation", "Multiply", "Add", "Name" }[random.Next(9)];
        switch (kind)
        {
            case "Move":
            case "X":
            case "Y":
                var targets = view.MoveTargets(node);
                var (dx, dy) = kind switch
                {
                    "Move" => MovieView.ToParentTwips(node, new Vector2(value, value / 2)),
                    "X" => ((int)MathF.Round((value - node.Local.M31) * GFX.TwipsPerPixel), 0),
                    _ => (0, (int)MathF.Round((value - node.Local.M32) * GFX.TwipsPerPixel)),
                };
                if (dx != 0 || dy != 0)
                    MovieView.Translate(targets, dx, dy);
                break;
            case "ScaleX":
                value /= 50;
                Compose.Invoke(null, [keyframe.Matrix ??= new(), value, sy, rot]);
                break;
            case "ScaleY":
                value /= 50;
                Compose.Invoke(null, [keyframe.Matrix ??= new(), sx, value, rot]);
                break;
            case "Rotation":
                Compose.Invoke(null, [keyframe.Matrix ??= new(), sx, sy, value]);
                break;
            case "Multiply":
            case "Add":
                value = random.Next(-255, 256);
                var target = node.ColorSource ?? keyframe;
                target.ColorTransform ??= new();
                if (kind == "Multiply")
                    (target.ColorTransform.HasMult, target.ColorTransform.BlueMult) = (true, (int)value);
                else
                    (target.ColorTransform.HasAdd, target.ColorTransform.BlueAdd) = (true, (int)value);
                break;
            case "Name":
                node.Origin.Name = $"New {value}";
                break;
        }
        var after = Hash(contents.Movie.Write());
        foreach (var (tag, bytes) in before)
            tag.SetBytes(bytes);
        return new { Node = index, Kind = kind, Value = value, Name = $"New {value}", Whole = isWhole, After = after };
    }

    private static object IconCase(Random random)
    {
        var movie = new GFX { FrameSize = new() { XMax = 38400, YMax = 21600 }, FrameRate = 30 << 8, FrameCount = 1 };
        movie.Tags.Add(new GFX.Tag { Code = GFX.TagCode.ImportAssets2, Data = [(byte)'a', 0, 1, 0, 1, 0, 44, 1, (byte)'F', 0] });
        GFX.DefineExternalImage2 Image(int id, string name) => new() { Code = GFX.TagCode.GfxDefineExternalImage2, LongHeader = true, Id = (uint)id, BitmapFormat = 13, TargetWidth = 126, TargetHeight = 126, ExportName = name, FileName = name + ".tga", Extra = [] };
        GFX.PlaceObject Put(int depth, int character) => new() { Code = GFX.TagCode.PlaceObject2, Depth = (ushort)depth, CharacterId = (ushort)character, Matrix = new() { TranslateX = 20, TranslateY = 40 } };
        var next = 1;
        movie.Tags.Add(Image(next++, "MENU_Back"));
        foreach (var page in new[] { 1, 3 })
        {
            var tags = new List<GFX.Tag>();
            var isOpen = false;
            foreach (var frame in Enumerable.Range(0, 1000))
            {
                if (frame == 0 || frame is > 200 and < 206 || random.Next(60) == 0)
                {
                    movie.Tags.Add(Image(next, $"MENU_ItemIcon_{page * 1000 + frame:D5}{(frame == 0 ? "d" : "")}"));
                    if (isOpen)
                        tags.Add(new GFX.RemoveObject2 { Code = GFX.TagCode.RemoveObject2, LongHeader = random.Next(2) == 0, Depth = 2 });
                    if (random.Next(8) == 0)
                        tags.Add(Put(1, 1));
                    tags.Add(Put(2, next++));
                    isOpen = true;
                }
                else if (isOpen && random.Next(40) == 0)
                {
                    tags.Add(new GFX.RemoveObject2 { Code = GFX.TagCode.RemoveObject2, Depth = 2 });
                    isOpen = false;
                }
                tags.Add(Show);
            }
            tags.Add(End);
            movie.Tags.Add(new GFX.DefineSprite { Code = GFX.TagCode.DefineSprite, Id = (ushort)(next++), FrameCount = 1000, Tags = tags });
        }
        movie.Tags.AddRange([Put(1, next - 1), Show, End]);
        movie = Read(movie);
        var pages = ItemIconPages.FindPages(movie);

        var icons = new[] { 1000, 1001, 1999, 1202, 1203, 1207, 2005, 3000, 3203 }.Concat(Enumerable.Range(0, 24).Select(_ => 1000 + 2000 * random.Next(2) + random.Next(1000)));
        return new
        {
            Movie = Convert.ToBase64String(movie.Write()),
            Pages = pages.Select(p => p.Page).ToList(),
            Icons = icons.Select(id =>
            {
                var (hasPage, shown) = ItemIconPages.Describe(movie, pages, id);
                var edit = ItemIconPages.Inject(movie, id, out var problem);
                edit?.Apply();
                var after = Hash(movie.Write());
                edit?.Revert();
                return new { Id = id, HasPage = hasPage, Shows = shown, Problem = problem ?? "", IsEmpty = edit?.IsEmpty ?? true, After = after };
            }).ToList(),
        };
    }

    private static object Substitutes()
    {
        var config = new MovieConfiguration(null);
        string[][] entries = [["MENU_Icon_*", "Any"], ["MENU_Icon_00000.tga", "Exact"], ["*_00001", "One"], ["Menu_icon_0*1", "Long"], ["a.b[c]", "Odd"], ["*x*y*", "XY"], ["Empty*", ""]];
        config.Placeholders.AddRange(entries.Select(e => new MovieConfiguration.Entry { Placeholder = e[0], Substitute = e[1] }));
        string[] names = ["MENU_Icon_00000.tga", "menu_icon_00002.TGA", "W:\\menu\\MENU_Icon_00001.tif.tga", "other_00001.png", "A.B[C].dds", "axby.psd", "ayx", "Empty_1.tga", "none.tga", ".tga", "MENU_Icon_00011.txt", ""];
        return new
        {
            Entries = entries,
            Names = names.Select(name => new { Name = name, Stem = MovieImages.Stem(name), Substitute = config.FindSubstitute(name) }).ToList(),
        };
    }
}
