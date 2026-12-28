using SixLabors.ImageSharp.PixelFormats;
using SoulsFormats;
using StudioCore.Editors.MapEditor;

namespace Smithbox.Parity;

public sealed class MaptoolsVariantColour : IFixtureGenerator
{
    public string Crate => "ed-maptools";

    public void Generate(Fixtures fixtures)
    {
        var random = new Random(23);
        var cases = new List<object>();
        foreach (var (hue, saturation, value) in new[] { (0f,1f,1f), (-33f,1.25f,.9f), (180f,.5f,1.2f), (120f,0f,1f), (359f,2f,2f) })
        {
            for (int i = 0; i < 128; i++)
            {
                var pixel = i switch
                {
                    0 => new Rgba32(0,0,0,255),
                    1 => new Rgba32(255,255,255,255),
                    2 => new Rgba32(255,0,0,128),
                    _ => new Rgba32((byte)random.Next(256), (byte)random.Next(256), (byte)random.Next(256), (byte)random.Next(256))
                };
                var output = AssetVariantColourShift.ShiftPixel(pixel, hue, saturation, value);
                cases.Add(new { hue, saturation, value, raw = pixel.PackedValue, shifted = output.PackedValue });
            }
        }
        fixtures.Json("variant/colour.json",cases);
        var package = TPF.Read(File.ReadAllBytes(Path.Join(fixtures.Directory,"variant","tpf.before")));
        var shift = new AssetVariantShift { Hue=-33, Saturation=1.25f, Value=.9f };
        var bytes = AssetVariantColourShift.ShiftDds(package, package.Textures[0], shift, out var error);
        if (bytes == null) throw new InvalidDataException(error);
        fixtures.Bytes("variant/colour.dds", bytes);
    }
}
