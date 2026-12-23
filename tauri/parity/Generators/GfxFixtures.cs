using System.Drawing;
using System.Numerics;
using System.Reflection;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.Json.Serialization.Metadata;
using SoulsFormats;
using SoulsFormats.Utilities;
using TagCode = SoulsFormats.GFX.TagCode;

namespace Smithbox.Parity;

/// <summary>
/// Scaleform movies.
///
/// Each movie is a .bin with a .json of what C# reads from it. When C# writes something else than it read, that is a
/// .written, and .edited is what it writes after <see cref="Edit"/>.
/// </summary>
public sealed class GfxFixtures : IFixtureGenerator
{
    public string Crate => "sb-gfx";

    private static readonly JsonSerializerOptions Options = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        TypeInfoResolver = new DefaultJsonTypeInfoResolver { Modifiers = { DropComputed } },
        Converters =
        {
            new Values<GFX.Tag>(Describe),
            new Values<Color>(c => new { c.R, c.G, c.B, c.A }),
            new Values<byte[]>(b => b.Select(v => (int)v)),
            new Values<GFX.FilterType>(t => t.ToString()),
            new Values<GFX.FillKind>(k => k.ToString())
        }
    };

    private Fixtures _fixtures;
    private Random _random;
    private readonly List<(string Name, byte[] Data)> _movies = [];

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        _random = new Random(8);

        Placements();
        Texts();
        Shapes();
        Others();
        Codes();
        Fallbacks();
        Headers();
        Matrices();
        SetBytes();
        Damaged();
        LargeCompressed();
        // What is taken for a movie, from no bytes at all to 16
        _fixtures.Bytes("matches.json", JsonSerializer.SerializeToUtf8Bytes(
            Enumerable.Range(0, 17).Select(length => GFX.Is([.. "GFX\v"u8.ToArray().Concat(new byte[12]).Take(length)]))));
    }

    #region Helpers

    /// <summary>Leaves out the properties that are worked out from others.</summary>
    private static void DropComputed(JsonTypeInfo type)
    {
        if (type.Kind != JsonTypeInfoKind.Object || type.Type.DeclaringType != typeof(GFX))
            return;
        for (int i = type.Properties.Count - 1; i >= 0; i--)
        {
            if (type.Properties[i].Set == null)
                type.Properties.RemoveAt(i);
        }
    }

    private sealed class Values<T>(Func<T, object> convert) : JsonConverter<T>
    {
        public override bool CanConvert(Type type) => type.IsAssignableTo(typeof(T));

        public override T Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options) =>
            throw new NotSupportedException();

        public override void Write(Utf8JsonWriter writer, T value, JsonSerializerOptions options) =>
            JsonSerializer.Serialize(writer, convert(value), options);
    }

    /// <summary>A tag as the Rust enum has it: the fields that its class adds, by the name of the class.</summary>
    private static object Describe(GFX.Tag tag)
    {
        object body = tag.Data ?? [];
        var type = tag.GetType();
        if (type != typeof(GFX.Tag))
        {
            body = type.GetProperties(BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly)
                .Where(p => p.CanWrite)
                .ToDictionary(p => JsonNamingPolicy.SnakeCaseLower.ConvertName(p.Name), p => p.GetValue(tag));
        }

        var name = type == typeof(GFX.Tag) ? "Raw" : type.Name;
        return new { Code = (int)tag.Code, tag.LongHeader, Body = new Dictionary<string, object> { [name] = body } };
    }

    private static GFX NewMovie(params GFX.Tag[] tags) => new()
    {
        FrameSize = new GFX.Rect { XMax = 38400, YMax = 21600 },
        FrameRate = 30 * 256,
        FrameCount = 1,
        Tags = [.. tags, new GFX.Tag { Code = TagCode.End, Data = [] }]
    };

    private void Movie(string name, params GFX.Tag[] tags) => Movie(name, NewMovie(tags).Write());

    private void Movie(string name, byte[] data, bool tooDeep = false)
    {
        var movie = GFX.Read(data);
        var tags = movie.AllTags().ToList();
        var value = new
        {
            movie.Signature, movie.Version, movie.FrameSize, movie.FrameRate, movie.FrameCount, movie.Tags,
            movie.AfterEnd, movie.PaddingAlignment, movie.Trailing,
            TypedFallbacks = (object)movie.TypedFallbacks.Select(t => t)
        };
        _fixtures.Bytes(name + ".bin", data);
        _fixtures.Bytes(name + ".json", JsonSerializer.SerializeToUtf8Bytes(new
        {
            Matches = GFX.Is(data),
            // JSON has its limits
            Value = tooDeep ? null : value,
            Extra = new
            {
                Compressed = movie.IsCompressed,
                Frames = movie.FramesPerSecond,
                movie.FrameSize.Width,
                movie.FrameSize.Height,
                Names = tags.Select(t => t.ToString()),
                Characters = movie.GetCharacters().OrderBy(c => c.Key)
                    .Select(c => new[] { c.Key, tags.FindIndex(t => ReferenceEquals(t, c.Value)) }),
                Fills = tags.OfType<GFX.DefineShape>().Select(GFX.ReadFirstFill)
                    .Select(f => f == null ? null : new { Fill = f, f.Repeats }),
                Matrices = tags.OfType<GFX.PlaceObject>().Where(p => p.Matrix != null)
                    .Select(p => Floats(p.Matrix.ToMatrix3x2()))
            }
        }, Options));

        var written = movie.Write();
        if (!written.AsSpan().SequenceEqual(data))
            _fixtures.Bytes(name + ".written", written);
        else // One from an earlier run would be taken for what C# writes now
            File.Delete(Path.Join(_fixtures.Directory, name + ".written"));
        Edit(movie);
        _fixtures.Bytes(name + ".edited", movie.Write());
        _movies.Add((name, data));
    }

    /// <summary>Changes that make bit fields wider and narrower, and headers shorter. The tests make the same.</summary>
    private static void Edit(GFX movie)
    {
        movie.FrameSize.Bits = 0;
        int n = 0;
        foreach (var tag in movie.AllTags())
        {
            n++;
            tag.LongHeader = n % 5 == 0;
            switch (tag)
            {
                case GFX.PlaceObject place:
                    if (n % 2 == 0)
                    {
                        place.Matrix ??= new GFX.Matrix();
                        place.Matrix.ScaleBits = place.Matrix.RotateBits = place.Matrix.TranslateBits = 0;
                    }
                    place.Matrix?.Translate(n * 1000, n * -777);
                    if (n % 3 == 0)
                        place.Matrix?.FromMatrix3x2(new Matrix3x2(n / 7f, n / -9f, 0, 1, n * 1.025f, n * -3.3f));
                    if (place.ColorTransform != null)
                    {
                        place.ColorTransform.Bits = n % 4;
                        place.ColorTransform.HasAdd = n % 3 != 0;
                        place.ColorTransform.RedAdd = n % 256;
                    }
                    if (n % 4 == 0)
                        place.Name = "Größe 大";
                    break;
                case GFX.DefineEditText text:
                    text.Bounds.Bits = 0;
                    text.InitialText = n % 2 == 0 ? null : "x";
                    text.FontId = null;
                    break;
                case GFX.DefineShape shape:
                    shape.Bounds.XMax += n * 100;
                    break;
                case GFX.DefineExternalImage2 image:
                    image.FileName = "new.tga";
                    break;
            }
        }
    }

    private static float[] Floats(Matrix3x2 m) => [m.M11, m.M12, m.M21, m.M22, m.M31, m.M32];

    private int Signed(int bits) => bits == 0 ? 0 : (int)(_random.NextInt64(1L << bits) - (1L << (bits - 1)));

    private byte[] RandomBytes(int length)
    {
        var data = new byte[length];
        _random.NextBytes(data);
        return data;
    }

    private Color RandomColor() => Color.FromArgb(_random.Next());

    private bool Coin() => _random.Next(2) == 0;

    /// <summary>With extra bits half of the time, as Flash wrote them.</summary>
    private GFX.Rect RandomRect()
    {
        int bits = _random.Next(32);
        return new GFX.Rect
        {
            XMin = Signed(bits), XMax = Signed(bits), YMin = Signed(bits), YMax = Signed(bits),
            Bits = Coin() ? 0 : Math.Min(31, bits + _random.Next(4))
        };
    }

    private GFX.Matrix RandomMatrix()
    {
        int Width() => _random.Next(4) == 0 ? 31 : _random.Next(24);
        int scale = Width(), rotate = Width(), translate = Width();
        return new GFX.Matrix
        {
            HasScale = Coin(), ScaleX = Signed(scale), ScaleY = Signed(scale), ScaleBits = Coin() ? 0 : scale,
            HasRotate = Coin(), RotateSkew0 = Signed(rotate), RotateSkew1 = Signed(rotate), RotateBits = Coin() ? 0 : rotate,
            TranslateX = Signed(translate), TranslateY = Signed(translate), TranslateBits = Coin() ? 0 : translate
        };
    }

    private GFX.ColorTransform RandomTransform()
    {
        int bits = _random.Next(16);
        return new GFX.ColorTransform
        {
            HasMult = Coin(), RedMult = Signed(bits), GreenMult = Signed(bits), BlueMult = Signed(bits), AlphaMult = Signed(bits),
            HasAdd = Coin(), RedAdd = Signed(bits), GreenAdd = Signed(bits), BlueAdd = Signed(bits), AlphaAdd = Signed(bits),
            Bits = Coin() ? 0 : bits
        };
    }

    private GFX.Filter RandomFilter(GFX.FilterType type)
    {
        byte colors = (byte)_random.Next(4), x = (byte)_random.Next(4), y = (byte)_random.Next(4);
        return new GFX.Filter
        {
            Type = type,
            Data = type switch
            {
                GFX.FilterType.DropShadow => RandomBytes(23),
                GFX.FilterType.Blur => RandomBytes(9),
                GFX.FilterType.Glow => RandomBytes(15),
                GFX.FilterType.Bevel => RandomBytes(27),
                GFX.FilterType.ColorMatrix => RandomBytes(80),
                GFX.FilterType.Convolution => [x, y, .. RandomBytes(8 + 4 * x * y + 5)],
                _ => [colors, .. RandomBytes(colors * 5 + 19)]
            }
        };
    }

    private static readonly string[] Texts1 = ["", "AP_Gauge", "ソウル", "a\"b\\c", "\U0001F525", new string('n', 80)];

    private string RandomText() => Texts1[_random.Next(Texts1.Length)];

    #endregion

    #region Movies

    private GFX.PlaceObject Placement(TagCode code, int flags, int flags3)
    {
        T? If<T>(int flag, T value) where T : struct => (flags & flag) != 0 ? value : null;
        T? If3<T>(int flag, T value) where T : struct => (flags3 & flag) != 0 ? value : null;
        return new GFX.PlaceObject
        {
            Code = code,
            Move = (flags & 0x01) != 0,
            HasImage = (flags3 & 0x10) != 0,
            Reserved = (flags3 & 0x80) != 0,
            Depth = (ushort)_random.Next(0x10000),
            ClassName = (flags3 & 0x08) != 0 ? RandomText() : null,
            CharacterId = If(0x02, (ushort)_random.Next(0x10000)),
            Matrix = (flags & 0x04) != 0 ? RandomMatrix() : null,
            ColorTransform = (flags & 0x08) != 0 ? RandomTransform() : null,
            Ratio = If(0x10, (ushort)_random.Next(0x10000)),
            Name = (flags & 0x20) != 0 ? RandomText() : null,
            ClipDepth = If(0x40, (ushort)_random.Next(0x10000)),
            ClipActions = (flags & 0x80) != 0 ? RandomBytes(_random.Next(8)) : null,
            Filters = (flags3 & 0x01) != 0
                ? [.. Enumerable.Range(0, _random.Next(4)).Select(_ => RandomFilter((GFX.FilterType)_random.Next(8)))]
                : null,
            BlendMode = If3(0x02, (byte)_random.Next(256)),
            BitmapCache = If3(0x04, (byte)_random.Next(256)),
            Visible = If3(0x20, (byte)_random.Next(256)),
            BackgroundColor = If3(0x40, RandomColor())
        };
    }

    private void Placements()
    {
        // Every kind of value alone, all at once, and mixed
        int[] sets = [0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0xFF, .. Enumerable.Range(0, 70).Select(_ => _random.Next(256))];
        Movie("place_object2", [.. sets.Select(s => Placement(TagCode.PlaceObject2, s, 0))]);
        // What the tag has no place for isn't written
        Movie("place_object2_extra", Placement(TagCode.PlaceObject2, 0x26, 0xFF));
        Movie("place_object3",
        [
            .. sets.Select(s => Placement(TagCode.PlaceObject3, 0, s)),
            .. sets.Select(s => Placement(TagCode.PlaceObject3, s, 0)),
            .. sets.Select(s => Placement(TagCode.PlaceObject3, s, _random.Next(256)))
        ]);
        Movie("filters",
        [
            .. Enum.GetValues<GFX.FilterType>().Select(t => new GFX.PlaceObject
                { Code = TagCode.PlaceObject3, Depth = 1, Filters = [RandomFilter(t), RandomFilter(t)] }),
            new GFX.PlaceObject
            {
                Code = TagCode.PlaceObject3,
                Filters =
                [
                    new GFX.Filter { Type = GFX.FilterType.Convolution, Data = [9, 9, .. RandomBytes(8 + 4 * 81 + 5)] },
                    new GFX.Filter { Type = GFX.FilterType.GradientBevel, Data = [255, .. RandomBytes(255 * 5 + 19)] }
                ]
            },
            new GFX.PlaceObject
            {
                Code = TagCode.PlaceObject3, Filters = [.. Enumerable.Range(0, 255).Select(_ => RandomFilter(GFX.FilterType.Blur))]
            }
        ]);
    }

    private GFX.DefineEditText Text(int flags1, int flags2) => new()
    {
        Code = TagCode.DefineEditText,
        Id = (ushort)_random.Next(0x10000),
        Bounds = RandomRect(),
        FontId = (flags1 & 0x01) != 0 ? (ushort)_random.Next(0x10000) : null,
        MaxLength = (flags1 & 0x02) != 0 ? (ushort)_random.Next(0x10000) : null,
        TextColor = (flags1 & 0x04) != 0 ? RandomColor() : null,
        ReadOnly = (flags1 & 0x08) != 0,
        Password = (flags1 & 0x10) != 0,
        Multiline = (flags1 & 0x20) != 0,
        WordWrap = (flags1 & 0x40) != 0,
        InitialText = (flags1 & 0x80) != 0 ? RandomText() : null,
        UseOutlines = (flags2 & 0x01) != 0,
        Html = (flags2 & 0x02) != 0,
        WasStatic = (flags2 & 0x04) != 0,
        Border = (flags2 & 0x08) != 0,
        NoSelect = (flags2 & 0x10) != 0,
        Layout = (flags2 & 0x20) != 0
            ? new GFX.EditTextLayout
            {
                // Values that have no name are kept as well
                Align = (GFX.TextAlign)_random.Next(6), LeftMargin = (ushort)_random.Next(0x10000),
                RightMargin = (ushort)_random.Next(0x10000), Indent = (ushort)_random.Next(0x10000), Leading = (short)Signed(16)
            }
            : null,
        AutoSize = (flags2 & 0x40) != 0,
        FontClass = (flags2 & 0x80) != 0 ? RandomText() : null,
        // Not written without a font
        FontHeight = (ushort)_random.Next(0x10000),
        VariableName = Coin() ? "" : RandomText()
    };

    private void Texts()
    {
        int[] sets = [0, 1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0xFF];
        Movie("edit_text",
        [
            .. sets.Select(s => Text(s, 0)), .. sets.Select(s => Text(0, s)),
            .. Enumerable.Range(0, 80).Select(_ => Text(_random.Next(256), _random.Next(256)))
        ]);
    }

    private GFX.DefineShape Shape(int version, byte[] records) => new()
    {
        Code = version switch { 1 => TagCode.DefineShape, 2 => TagCode.DefineShape2, 3 => TagCode.DefineShape3, _ => TagCode.DefineShape4 },
        Id = (ushort)_random.Next(0x10000),
        Bounds = RandomRect(),
        EdgeBounds = version == 4 ? RandomRect() : null,
        Shape4Flags = (byte)(version == 4 ? _random.Next(256) : 0),
        Records = records
    };

    private void Shapes()
    {
        // Scale and translation, then only a translation of no bits
        byte[] matrix = [0b1_00100_01, 0b00_0010_0_0, 0b0011_0110, 0b01_000000];
        byte[][] records =
        [
            [], [0], [1], [1, 0, 10, 20, 30, 40, 50], [1, 0, 10, 20], [2, 0, 1, 2, 3, 4, 0, 5, 6, 7, 8],
            [1, 0x10, .. matrix, 2, 0, 9, 8, 7, 6, 255, 5, 4, 3, 2], [1, 0x12, 0, 0x53, 1, 11, 12, 13, 14], [1, 0x13, 0, 0xF0],
            [1, 0x40, 5, 1, .. matrix, 0], [1, 0x41, 6, 1, 0, 0], [1, 0x42, 7, 1, .. matrix], [1, 0x43, 8, 1, 0x02, 0xA0],
            [1, 0x43, 8, 1], [1, 0x77, 1, 2, 3], [0xFF, 1, 0, 0, 21, 22, 23, 24], [0xFF, 0, 0, 21, 22, 23, 24], [0xFF, 0],
            RandomBytes(100)
        ];
        for (int version = 1; version <= 4; version++)
            Movie($"shape{version}", [.. records.Select(r => Shape(version, r))]);
    }

    private static GFX.Tag Raw(TagCode code, params byte[] data) => new() { Code = code, Data = data };

    private static GFX.Tag Raw(int code, params byte[] data) => Raw((TagCode)code, data);

    private static GFX.DefineSprite Sprite(ushort id, params GFX.Tag[] tags) => new()
    {
        Code = TagCode.DefineSprite, Id = id, FrameCount = (ushort)tags.Length, Tags = [.. tags]
    };

    private void Others()
    {
        var end = Raw(TagCode.End);
        var frame = Raw(TagCode.ShowFrame);
        Movie("images",
            new GFX.DefineExternalImage2
            {
                Code = TagCode.GfxDefineExternalImage2, Id = 7, BitmapFormat = 13, TargetWidth = 512, TargetHeight = 40000,
                ExportName = "ICON", FileName = "Icon.tga", Extra = []
            },
            new GFX.DefineExternalImage2
            {
                Code = TagCode.GfxDefineExternalImage2, Id = 0xFFFFFFFE, ExportName = "", FileName = new string('é', 127),
                Extra = [1, 2, 3], LongHeader = true
            });
        Movie("labels",
            new GFX.FrameLabel { Code = TagCode.FrameLabel, Name = "Start", Extra = [] },
            new GFX.FrameLabel { Code = TagCode.FrameLabel, Name = "", Extra = [1] },
            new GFX.FrameLabel { Code = TagCode.FrameLabel, Name = "表示", Extra = [], LongHeader = true },
            new GFX.RemoveObject2 { Code = TagCode.RemoveObject2, Depth = 0x1234 },
            new GFX.RemoveObject2 { Code = TagCode.RemoveObject2, Depth = 1, LongHeader = true });

        // The end tag can be missing. Sprites aren't meant to be in sprites, but C# reads them
        GFX.Tag Nested(int depth) =>
            depth == 0 ? frame : Sprite((ushort)depth, frame, Nested(depth - 1), frame, end);
        Movie("sprites",
            Sprite(1), Sprite(2, end), Sprite(3, frame), new GFX.DefineSprite { Code = TagCode.DefineSprite, LongHeader = true },
            Sprite(4, Placement(TagCode.PlaceObject2, 0x3E, 0), Placement(TagCode.PlaceObject3, 0xFF, 0xFF), frame, end),
            Sprite(5, Shape(4, [0, 0, 0]), Raw(TagCode.DefineFont2, 3, 0), Sprite(3, Text(0xFF, 0xFF), end), end),
            Nested(8));
        Movie("nested_sprites", NewMovie(Nested(60)).Write(), tooDeep: true);
        Movie("empty", new GFX { FrameSize = new GFX.Rect() }.Write());
        Movie("no_end", new GFX { FrameSize = RandomRect(), FrameRate = 0x1980, FrameCount = 65535, Tags = [frame, frame] }.Write());
    }

    private void Codes()
    {
        var tags = new List<GFX.Tag>();
        foreach (int code in Enumerable.Range(1, 95).Concat(Enumerable.Range(995, 29)))
        {
            // Too short for the ID that some of them start with
            tags.Add(Raw(code));
            tags.Add(Raw(code, 7));
            tags.Add(Raw(code, (byte)code, (byte)(code >> 8), 3));
        }
        // Both sides of where headers have to be long
        foreach (int length in new[] { 61, 62, 63, 64, 300 })
        {
            tags.Add(Raw(TagCode.DoABC, RandomBytes(length)));
            tags.Add(new GFX.Tag { Code = TagCode.DoABC, LongHeader = true, Data = RandomBytes(length) });
        }
        // The last one with an ID counts
        tags.Add(Raw(TagCode.DefineFont3, 48, 0, 5));
        Movie("codes", [.. tags]);
    }

    private void Fallbacks()
    {
        var place = new List<GFX.Tag>
        {
            // Nothing, too little, too much
            Raw(TagCode.PlaceObject2), Raw(TagCode.PlaceObject2, 0, 1), Raw(TagCode.PlaceObject2, 0, 1, 0, 9), Raw(TagCode.PlaceObject3, 0),
            // A name without an end, one that isn't UTF-8, and one that is cut in the middle of a character
            Raw(TagCode.PlaceObject2, 0x20, 1, 0, 65, 66), Raw(TagCode.PlaceObject2, 0x20, 1, 0, 0xFF, 66, 0),
            Raw(TagCode.PlaceObject2, 0x20, 1, 0, 0xE3, 0x82, 0),
            // A matrix with something in the unused bits, and one that is cut
            Raw(TagCode.PlaceObject2, 0x04, 1, 0, 0x01), Raw(TagCode.PlaceObject2, 0x04, 1, 0, 0x3E), Raw(TagCode.PlaceObject2, 0x08, 1, 0, 0x01),
            // Unknown and cut filters
            Raw(TagCode.PlaceObject3, 0, 1, 1, 0, 1, 8), Raw(TagCode.PlaceObject3, 0, 1, 1, 0, 1, 1, 1), Raw(TagCode.PlaceObject3, 0, 1, 1, 0, 1, 4, 255, 0),
            Raw(TagCode.PlaceObject3, 0, 1, 1, 0, 1, 5, 255, 255, 0),
            Raw(TagCode.RemoveObject2), Raw(TagCode.RemoveObject2, 1), Raw(TagCode.RemoveObject2, 1, 0, 0),
            Raw(TagCode.FrameLabel), Raw(TagCode.FrameLabel, 65), Raw(TagCode.FrameLabel, 0xC0, 0),
            Raw(TagCode.DefineEditText), Raw(TagCode.DefineEditText, 1, 0, 0, 0, 0, 0, 1), Raw(TagCode.DefineEditText, 1, 0, 0, 0, 0),
            Raw(TagCode.DefineEditText, 1, 0, 7, 0, 0, 0), Raw(TagCode.DefineEditText, 1, 0, 0, 0, 0x20, 9, 9),
            Raw(TagCode.DefineShape, 1), Raw(TagCode.DefineShape, 1, 0, 1), Raw(TagCode.DefineShape4, 1, 0, 0, 0),
            Raw(TagCode.GfxDefineExternalImage2, 1, 0, 0), Raw(TagCode.GfxDefineExternalImage2, 1, 0, 0, 0, 1, 0, 2, 0, 3, 0, 9, 65, 65),
            Raw(TagCode.GfxDefineExternalImage2, 1, 0, 0, 0, 1, 0, 2, 0, 3, 0, 1, 0x80, 0)
        };
        // Sprites that stay raw: too short, with a cut tag or something after the end. What is noted for their tags stays.
        GFX.Tag[] sprites =
        [
            Raw(TagCode.DefineSprite), Raw(TagCode.DefineSprite, 1, 0), Raw(TagCode.DefineSprite, 1, 0, 1), Raw(TagCode.DefineSprite, 1, 0, 1, 0, 0),
            Raw(TagCode.DefineSprite, 1, 0, 1, 0, 0x45, 0, 1), Raw(TagCode.DefineSprite, 1, 0, 1, 0, 0x7F, 0, 1),
            Raw(TagCode.DefineSprite, 1, 0, 1, 0, 0x7F, 0, 0xFF, 0xFF, 0xFF, 0xFF), Raw(TagCode.DefineSprite, 1, 0, 1, 0, 0x7F, 0, 0xFF, 0xFF, 0xFF, 0x7F),
            Raw(TagCode.DefineSprite, 1, 0, 1, 0, 0, 0, 0), Raw(TagCode.DefineSprite, 1, 0, 1, 0, 0x80, 6, 0, 0, 0)
        ];
        // The sprite itself is fine
        Movie("fallbacks", [.. place, .. sprites, Sprite(9, Raw(TagCode.PlaceObject2), Sprite(10, Raw(TagCode.FrameLabel)))]);
    }

    private void Headers()
    {
        GFX Small(int length)
        {
            var movie = NewMovie(Raw(TagCode.FileAttributes, 8, 0, 0, 0), Raw(TagCode.Metadata, RandomBytes(length)));
            movie.Version = 43;
            return movie;
        }

        // Every size of padding. A movie that needs none is read as one that has none
        for (int i = 0; i < 16; i++)
        {
            var movie = Small(i);
            movie.PaddingAlignment = 16;
            Movie($"padding_{i:00}", movie.Write());
        }

        void Trailing(string name, int length, byte[] trailing)
        {
            var movie = Small(length);
            movie.Trailing = trailing;
            Movie(name, movie.Write());
        }

        int needed = 16 - Small(0).Write().Length % 16;
        Trailing("trailing", 0, [1, 2, 3]);
        Trailing("trailing_unaligned", 0, new byte[needed == 1 ? 2 : needed - 1]);
        Trailing("trailing_nonzero", 0, [.. new byte[needed - 1], 1]);
        Trailing("trailing_long", 0, new byte[needed + 16]);

        var after = Small(3);
        after.AfterEnd = [0, 0, 5];
        after.PaddingAlignment = 16;
        Movie("after_end", after.Write());

        foreach (var signature in new[] { "FWS", "CFX", "CWS", "ABC" })
        {
            var movie = NewMovie(Placement(TagCode.PlaceObject2, 0xFF, 0), Sprite(1, Raw(TagCode.ShowFrame), Raw(TagCode.End)));
            movie.Signature = signature;
            Movie($"signature_{signature}", movie.Write());
        }

        // Real text and shapes compress to about a half
        var large = NewMovie([.. Enumerable.Range(0, 60).Select(i => Raw(TagCode.DoABC, [.. RandomBytes(150).Select(b => (byte)(b % (i + 2)))]))]);
        large.Signature = "CFX";
        var compressed = large.Write();
        Movie("compressed", compressed);
        // Nothing checks the length, and what comes after the data is lost
        compressed[4] ^= 0xFF;
        Movie("compressed_trailing", [.. compressed, 1, 2, 3]);
    }

    #endregion

    private void Matrices()
    {
        float[] values =
        [
            0, 1, -1, 0.5f, 1.5f / 65536, 2.5f / 65536, -0.5f / 65536, 0.025f, 0.075f, 0.125f, 1e20f, -1e20f,
            float.NaN, float.PositiveInfinity, float.NegativeInfinity, 32767.9f
        ];
        var results = new List<object>();
        for (int i = 0; i < 100; i++)
        {
            float Next() => _random.Next(3) == 0 ? (float)(_random.NextDouble() * 100 - 50) : values[_random.Next(values.Length)];
            var input = i < values.Length
                ? new Matrix3x2(values[i], values[i], values[i], values[i], values[i], values[i])
                : new Matrix3x2(Next(), Coin() ? 0 : Next(), Coin() ? 0 : Next(), Next(), Next(), Next());
            var matrix = i % 2 == 0 ? new GFX.Matrix() : RandomMatrix();
            var before = matrix.Clone();
            matrix.FromMatrix3x2(input);
            var after = matrix.Clone();
            matrix.Translate(1 << 30, -5);
            results.Add(new
            {
                Bits = Floats(input).Select(BitConverter.SingleToUInt32Bits), Before = before, After = after,
                Pixels = Floats(after.ToMatrix3x2()).Select(BitConverter.SingleToUInt32Bits), Translated = matrix
            });
        }
        _fixtures.Bytes("matrices.json", JsonSerializer.SerializeToUtf8Bytes(results, Options));
    }

    private static string Hex(byte[] data) => Convert.ToHexString(data);

    /// <summary>What becomes of tags whose bytes are replaced by those of others, whole and damaged.</summary>
    private void SetBytes()
    {
        var results = new List<object>();
        foreach (var name in new[] { "place_object3", "edit_text", "shape4", "images", "labels", "fallbacks" })
        {
            var tags = GFX.Read(_movies.Find(m => m.Name == name).Data).Tags;
            for (int i = 0; i < 40; i++)
            {
                var tag = tags[_random.Next(tags.Count)];
                var others = tags.Where(t => t.GetType() == tag.GetType()).ToList();
                var data = others[_random.Next(others.Count)].GetBytes();
                if (data.Length > 1500)
                    continue;
                if (i % 4 == 1)
                    data = data[..^Math.Min(data.Length, 1 + _random.Next(3))];
                else if (i % 4 == 2)
                    data = [.. data, (byte)_random.Next(256)];
                else if (i % 4 == 3 && data.Length > 0)
                    data[_random.Next(data.Length)] = (byte)_random.Next(256);

                var index = tags.IndexOf(tag);
                string after;
                var readable = false;
                try
                {
                    tag.SetBytes(data);
                    readable = true;
                    after = Hex(tag.GetBytes());
                }
                catch (Exception)
                {
                    after = null;
                }
                results.Add(new { Movie = name, Index = index, Data = Hex(data), Readable = readable, After = after });
                // C# leaves a tag it can't read half changed
                tags = GFX.Read(_movies.Find(m => m.Name == name).Data).Tags;
            }
        }
        _fixtures.Bytes("set_bytes.json", JsonSerializer.SerializeToUtf8Bytes(results, Options));
    }

    /// <summary>
    /// Files that are cut short or changed: "position (new value | cut) (hash of what is written | unreadable) count of
    /// tags kept raw".
    /// </summary>
    private void Damaged()
    {
        var text = new StringBuilder();
        foreach (var (name, data) in _movies)
        {
            text.Append($">{name}\n");
            for (int i = 0; i < 60; i++)
            {
                int position = _random.Next(i % 3 == 0 ? Math.Min(data.Length, 0x40) : data.Length);
                var damaged = (byte[])data.Clone();
                damaged[position] = _random.Next(4) switch
                {
                    0 => 0, 1 => 0xFF, 2 => (byte)(damaged[position] ^ 1 << _random.Next(8)), _ => (byte)_random.Next(256)
                };
                var cut = i % 6 == 5;
                string outcome;
                try
                {
                    var movie = GFX.Read(cut ? data[..position] : damaged);
                    outcome = $"{Hash(movie.Write()):X8} {movie.TypedFallbacks.Count}";
                }
                catch (Exception)
                {
                    outcome = "unreadable";
                }
                text.Append($"{position:X} {(cut ? "cut" : damaged[position].ToString("X"))} {outcome}\n");
            }
        }
        _fixtures.Bytes("damaged.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    /// <summary>
    /// Movies of more than about 200 KB, where the size of the buffer that .NET compresses into matters. They have no JSON,
    /// as it would be many times larger.
    /// </summary>
    private void LargeCompressed()
    {
        var random = new Random(9);
        var data = new byte[300_000];
        for (int i = 0; i < data.Length; i++)
            data[i] = (byte)random.Next(i % 50_000 < 25_000 ? 4 : 2);
        var movie = NewMovie(Raw(TagCode.DoABC, data));
        movie.Signature = "CFX";
        _fixtures.Bytes("large.cfx", movie.Write());
    }

    private static uint Hash(byte[] data) => data.Aggregate(2166136261, (hash, b) => (hash ^ b) * 16777619);
}
