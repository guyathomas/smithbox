using System.Globalization;
using System.Numerics;
using System.Text;
using StudioCore.Utilities.Fbx;
using StudioCore.Utilities.Interchange;

namespace Smithbox.Parity.VisualFbx;

/// <summary>
/// FBX files, scenes, takes and exports by the app, for sb-fbx. Results are kept as text that both sides write in the
/// same way, or as its hash where there are many. Damaged files, clips and large arrays are made from seeds that the
/// Rust tests use, too (see <see cref="Rng"/>), so they aren't stored.
/// </summary>
public sealed class VisualFbx : IFixtureGenerator
{
    public string Crate => "sb-fbx";

    private Fixtures _fixtures;

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        // Damaged files ask for up to 16 GB, which should fail at once
        AppContext.SetData("GCHeapHardLimit", 1UL << 30);
        GC.RefreshMemoryLimit();
        _fixtures = fixtures;
        Documents();
        CompressedArrays();
        DamagedChecksums();
        Ascii();
        Numerics();
        MathFunctions();
        Euler();
        Scenes();
        Exports();
    }

    private void Text(string name, string text) => _fixtures.Bytes($"fbx/{name}", Encoding.UTF8.GetBytes(text));

    private void Lines(string name, IEnumerable<string> lines) => Text(name, string.Join("\n", lines) + "\n");

    // ---------------------------------------------------------------- binary files

    private void Documents()
    {
        var files = new Dictionary<string, byte[]>
        {
            ["types"] = Types().Write(),
            ["types_wide"] = Types().Write(7500),
            ["bodies"] = Bodies().Write(6100),
            ["bodies_wide"] = Bodies().Write(7700),
            ["empty"] = new FbxDocument().Write(),
            ["deep"] = Deep(500).Write(),
            ["bad_text"] = BadText(),
            ["unusual_markers"] = UnusualMarkers(),
        };

        // Any footer id is kept
        var footer = files["types"].ToArray();
        var id = footer.AsSpan().LastIndexOf(new byte[] { 0xFA, 0xBC, 0xAB, 0x09 });
        for (var i = 0; i < 16; i++)
            footer[id + i] = (byte)(i * 17);
        files["footer"] = footer;
        files["short_footer"] = files["empty"][..(27 + 13 + 10)];
        files["no_footer"] = files["empty"][..(27 + 13)];

        var written = new List<string>();
        foreach (var (name, bytes) in files)
        {
            _fixtures.Bytes($"fbx/binary/{name}.fbx", bytes);
            var doc = FbxDocument.Read(bytes);
            Text($"binary/{name}.txt", Dump.Document(doc));
            foreach (var version in new[] { doc.Version, 6100, 7499, 7500, -1 })
                written.Add($"{name} {version} kept {Hash.Of(doc.Write(version))}");
            foreach (var node in doc.Nodes)
                ForgetCompression(node);
            written.Add($"{name} {doc.Version} chosen {Hash.Of(doc.Write())}");
        }

        // Each length of the padding in the footer
        for (var length = 0; length < 18; length++)
        {
            var doc = new FbxDocument();
            doc.Nodes.Add(new FbxNode("N", FbxProperty.String(new string('x', length))));
            written.Add($"padding {length} kept {Hash.Of(doc.Write())}");
        }

        Lines("binary/written.txt", written);

        var damaged = new List<string>();
        foreach (var name in new[] { "types", "types_wide", "bodies" })
        {
            // Every byte changed in four ways, and the file cut off at every length
            var bytes = files[name];
            for (var at = 0; at < bytes.Length - 160; at++)
            {
                var results = new List<string> { Read(bytes[..at]) };
                foreach (var value in new[] { bytes[at] ^ 1, bytes[at] ^ 0x80, 0, 0xFF })
                {
                    var changed = bytes.ToArray();
                    changed[at] = (byte)value;
                    results.Add(Read(changed));
                }

                damaged.Add($"{name} {at} {string.Join(" ", results)}");
            }
        }

        Lines("binary/damaged.txt", damaged);
    }

    /// <summary>The short hash of what a file is read as, or - if it can't be read.</summary>
    private static string Read(byte[] bytes)
    {
        try
        {
            return Hash.Short(Dump.Document(FbxDocument.Read(bytes)));
        }
        catch (Exception)
        {
            return "-";
        }
    }

    private static void ForgetCompression(FbxNode node)
    {
        foreach (var p in node.Properties)
            p.Compressed = null;
        foreach (var c in node.Children)
            ForgetCompression(c);
    }

    private static FbxProperty Stored(FbxProperty p, bool? compressed)
    {
        p.Compressed = compressed;
        return p;
    }

    private static FbxDocument Types()
    {
        var doc = new FbxDocument();
        doc.Nodes.Add(new FbxNode("Scalars", FbxProperty.Bool(true), FbxProperty.Bool(false), FbxProperty.Char((byte)'T'),
            FbxProperty.Int16(-2), FbxProperty.Int32(int.MinValue), FbxProperty.Int64(long.MaxValue), FbxProperty.Float(1.5f),
            FbxProperty.Float(float.NaN), FbxProperty.Double(-0.0), FbxProperty.Double(1e300)));
        doc.Nodes.Add(new FbxNode("Texts", FbxProperty.String(""), FbxProperty.String("Käfer \u6728 \U0001F600"),
            FbxProperty.ObjectName("Hips", "Model"), FbxProperty.Raw(Array.Empty<byte>()), FbxProperty.Raw(new byte[] { 0, 255, 7 })));
        foreach (var compressed in new bool?[] { true, false })
        {
            var node = doc.Nodes[^1].Add("Arrays", FbxProperty.String(compressed.ToString()));
            foreach (var count in new[] { 0, 3, 40 })
            {
                node.Add($"Of{count}",
                    Stored(FbxProperty.BoolArrayBytes(Enumerable.Range(0, count).Select(i => (byte)(i % 3)).ToArray()), compressed),
                    Stored(FbxProperty.Int32Array(Enumerable.Range(0, count).Select(i => i * i - 5).ToArray()), compressed),
                    Stored(FbxProperty.Int64Array(Enumerable.Range(0, count).Select(i => 1L << i).ToArray()), compressed),
                    Stored(FbxProperty.FloatArray(Enumerable.Range(0, count).Select(i => i / 4f).ToArray()), compressed),
                    Stored(FbxProperty.DoubleArray(Enumerable.Range(0, count).Select(i => i / 3.0).ToArray()), compressed));
            }
        }

        return doc;
    }

    private static FbxDocument Bodies()
    {
        var doc = new FbxDocument();
        doc.Nodes.Add(new FbxNode("NoValues"));
        doc.Nodes.Add(new FbxNode("Value", FbxProperty.Int32(1)));
        doc.Nodes.Add(new FbxNode("EmptyBody", FbxProperty.Int32(1)) { EmptyBody = true });
        doc.Nodes.Add(new FbxNode("", FbxProperty.Int32(1)));
        doc.Nodes.Add(new FbxNode(new string('n', 255)));
        var parent = new FbxNode("Parent", FbxProperty.String("a"));
        parent.Add("Child").Add("Grandchild", FbxProperty.Int16(3)).EmptyBody = true;
        parent.Add("Child", FbxProperty.Int32(2));
        doc.Nodes.Add(parent);
        return doc;
    }

    private static FbxDocument Deep(int levels)
    {
        var doc = new FbxDocument();
        var node = new FbxNode("Level");
        doc.Nodes.Add(node);
        for (var i = 1; i < levels; i++)
            node = node.Add("Level");
        return doc;
    }

    /// <summary>Names and strings that aren't valid UTF-8.</summary>
    private static byte[] BadText()
    {
        var doc = new FbxDocument();
        var texts = new[]
        {
            "80", "C3", "C328", "E282", "E28228", "F09F98", "F0808080", "EDA080", "F4908080", "C080", "FF61FE", "EFBBBF61", "E2E282AC", "61E29F61F09F",
        };
        foreach (var hex in texts)
            doc.Nodes.Add(new FbxNode(new string('N', hex.Length / 2), FbxProperty.Raw(Convert.FromHexString(hex))));
        var bytes = doc.Write();
        // The values become strings, and the names the same bytes
        var at = 27;
        foreach (var hex in texts)
        {
            var text = Convert.FromHexString(hex);
            text.CopyTo(bytes, at + 13);
            bytes[at + 13 + text.Length] = (byte)'S';
            at += 13 + text.Length + 5 + text.Length;
        }

        return bytes;
    }

    /// <summary>A node with values and an end marker, and one with neither values nor marker.</summary>
    private static byte[] UnusualMarkers()
    {
        var doc = new FbxDocument();
        doc.Nodes.Add(new FbxNode("A"));
        doc.Nodes.Add(new FbxNode("B", FbxProperty.Int32(1)));
        var bytes = doc.Write().ToList();
        // The end marker of A goes, which moves what follows
        bytes.RemoveRange(27 + 14, 13);
        bytes[27] -= 13;
        bytes[27 + 14] -= 13;
        return bytes.ToArray();
    }

    /// <summary>Hashes of files with a large array, whose compressed bytes have to be the same.</summary>
    private void CompressedArrays()
    {
        var lines = new List<string>();
        foreach (var kind in new[] { "same", "squares", "noise", "bits", "wave" })
        {
            foreach (var count in new[] { 1, 31, 32, 300, 2048, 5000, 70_000, 400_000 })
            {
                var rng = new Rng((ulong)count);
                var values = new int[count];
                for (var i = 0; i < count; i++)
                {
                    values[i] = kind switch
                    {
                        "same" => 7,
                        "squares" => unchecked(i * i),
                        "noise" => (int)rng.Next(),
                        "bits" => (int)rng.Below(4),
                        _ => BitConverter.SingleToInt32Bits((i % 97 - 48) * (i % 13) / 64f),
                    };
                }

                var doc = new FbxDocument();
                doc.Nodes.Add(new FbxNode("Array", FbxProperty.Int32Array(values)));
                var bytes = doc.Write();
                lines.Add($"{kind} {count} {bytes.Length} {Hash.Of(bytes)}");
            }
        }

        Lines("binary/compressed.txt", lines);
    }

    /// <summary>
    /// Arrays whose compressed bytes just fill .NET's buffer of 8 KB, with one of the last bytes changed. It depends on
    /// where the buffer ends whether the wrong checksum is noticed.
    /// </summary>
    private void DamagedChecksums()
    {
        var lines = new List<string>();
        for (var count = 2038; count < 2052; count++)
        {
            var rng = new Rng((ulong)count);
            var doc = new FbxDocument();
            doc.Nodes.Add(new FbxNode("Array", FbxProperty.Int32Array(Enumerable.Range(0, count).Select(_ => (int)rng.Next()).ToArray())));
            var bytes = doc.Write();
            var end = BitConverter.ToInt32(bytes, 27);
            var results = Enumerable.Range(1, 8).Select(back =>
            {
                var changed = (byte[])bytes.Clone();
                changed[end - back] ^= 1;
                return Read(changed);
            });
            lines.Add($"{count} {string.Join(" ", results)}");
        }

        Lines("binary/checksums.txt", lines);
    }

    // ---------------------------------------------------------------- ASCII files

    private void Ascii()
    {
        var cases = AsciiCases.All().Select(c => new { c.Name, Bytes = Encoding.Latin1.GetString(c.Bytes), Tree = AsciiTree(c.Bytes) }).ToList();
        _fixtures.Json("fbx/ascii.json", cases);

        var lines = new List<string>();
        foreach (var (name, bytes) in AsciiCases.All().Where(c => c.Bytes.Length > 0))
        {
            var results = new List<string>();
            for (ulong seed = 0; seed < 120; seed++)
                results.Add(Read(Damage.Of(bytes, seed)));
            lines.Add($"{name} {string.Join(" ", results)}");
        }

        Lines("ascii_damaged.txt", lines);
    }

    private static string[] AsciiTree(byte[] bytes)
    {
        try
        {
            return Dump.Document(FbxDocument.Read(bytes)).TrimEnd('\n').Split('\n');
        }
        catch (Exception)
        {
            return null;
        }
    }

    // ---------------------------------------------------------------- numbers

    private void Numerics()
    {
        var rng = new Rng(1);
        var lines = new List<string>();
        for (var i = 0; i < 150; i++)
        {
            var t = Make.Transform(rng, i % 5 == 0);
            var u = Make.Transform(rng, true);
            var a = t.ToMatrix();
            var product = a * u.ToMatrix();
            Matrix4x4.Invert(product, out var inverse);
            lines.Add($"{Dump.Transform(t)} {Dump.Transform(u)} {Dump.Matrix(a)} {Dump.Matrix(product)} {Dump.Matrix(inverse)}");
        }

        // Without an inverse, and with one by a determinant of about 1e-30, 1e-39 (which has fewer digits) and 1e-48
        foreach (var scale in new[] { new Vector3(1, 0, 1), new Vector3(1e-10f), new Vector3(1e-13f), new Vector3(1e-16f) })
        {
            var small = new InterchangeTransform(Vector3.One, Quaternion.Identity, scale).ToMatrix();
            Matrix4x4.Invert(small, out var inverse);
            lines.Add($"{Dump.Transform(new InterchangeTransform(Vector3.One, Quaternion.Identity, scale))} {Dump.Transform(InterchangeTransform.Identity)} {Dump.Matrix(small)} {Dump.Matrix(small)} {Dump.Matrix(inverse)}");
        }

        Lines("numerics.txt", lines);

        // Matrices of any numbers, as only a damaged file has them
        rng = new Rng(4);
        lines.Clear();
        for (var i = 0; i < 60; i++)
        {
            Matrix4x4 a = default, b = default;
            for (var j = 0; j < 32; j++)
            {
                if (j < 16)
                    a[j / 4, j % 4] = rng.Float(2);
                else
                    b[j / 4 - 4, j % 4] = rng.Float(2);
            }

            Matrix4x4.Invert(a, out var inverse);
            lines.Add($"{Dump.Matrix(a * b)} {Dump.Matrix(inverse)}");
        }

        Lines("matrices.txt", lines);
    }

    /// <summary>
    /// What the system's math functions give here. Elsewhere they may differ in the last bit, and the Rust tests then
    /// allow the results that depend on them to differ a little.
    /// </summary>
    private void MathFunctions()
    {
        var rng = new Rng(3);
        var lines = new List<string>();
        for (var i = 0; i < 300; i++)
        {
            var angle = rng.Float(4);
            var (sin, cos) = MathF.SinCos(angle);
            lines.Add($"single {Dump.Bits(angle)} {Dump.Bits(sin)} {Dump.Bits(cos)}");
            var (y, x) = ((double)rng.Float(1), (double)rng.Float(1));
            var atan = Math.Atan2(y, x);
            var (sin2, cos2) = Math.SinCos(atan);
            lines.Add($"double {Dump.Bits(y)} {Dump.Bits(x)} {Dump.Bits(atan)} {Dump.Bits(sin2)} {Dump.Bits(cos2)}");
        }

        Lines("math_functions.txt", lines);
    }

    private void Euler()
    {
        var rng = new Rng(2);
        var lines = new List<string>();
        var special = new[] { 0f, -0f, 90f, -90f, 180f, -180f, 270f, 360f, 45f, 1e-6f, 720.5f, 1e6f, float.NaN };
        for (var i = 0; i < 400; i++)
        {
            float Angle() => rng.Below(3) == 0 ? special[rng.Below((ulong)special.Length)] : rng.Float(400);
            var degrees = new Vector3(Angle(), Angle(), Angle());
            var order = (int)rng.Below(9) - 1;
            lines.Add($"from {Dump.Vector(degrees)} {order} {Dump.Quaternion(FbxEuler.FromDegrees(degrees, order))}");
        }

        for (var i = 0; i < 400; i++)
        {
            // Every fourth is a quarter turn about Y, where X and Z can't be told apart, and some aren't normalized
            var q = i % 4 == 0 ? FbxEuler.FromXyzDegrees(new Vector3(rng.Float(180), i % 8 == 0 ? 90 : -90, rng.Float(180))) : Make.Rotation(rng);
            if (i % 5 == 0)
                q *= 3;
            var previous = new Vector3(rng.Float(900), rng.Float(900), rng.Float(900));
            lines.Add($"to {Dump.Quaternion(q)} {Dump.Vector(previous)} {Dump.Vector(FbxEuler.ToXyzDegrees(q))} {Dump.Vector(FbxEuler.ToXyzDegrees(q, previous))}");
        }

        lines.Add($"to {Dump.Quaternion(default)} {Dump.Vector(default)} {Dump.Vector(FbxEuler.ToXyzDegrees(default(Quaternion)))} {Dump.Vector(FbxEuler.ToXyzDegrees(default, default))}");

        // Zeros of either sign, in every order
        var angles = new[] { 0f, -0f, -90f };
        for (var i = 0; i < 27 * 6; i++)
        {
            var degrees = new Vector3(angles[i % 3], angles[i / 3 % 3], angles[i / 9 % 3]);
            lines.Add($"from {Dump.Vector(degrees)} {i / 27} {Dump.Quaternion(FbxEuler.FromDegrees(degrees, i / 27))}");
        }

        // Frames before that are as far from one set of angles as from another
        for (var i = 0; i < 32; i++)
        {
            var q = Make.HalfTurns[i % 4];
            var previous = new Vector3(90 * (i / 4 % 2 + 1), 90 * (i / 8 % 2 + 1), 90 * (i / 16 * 4 + 1));
            lines.Add($"to {Dump.Quaternion(q)} {Dump.Vector(previous)} {Dump.Vector(FbxEuler.ToXyzDegrees(q))} {Dump.Vector(FbxEuler.ToXyzDegrees(q, previous))}");
        }

        Lines("euler.txt", lines);
    }

    // ---------------------------------------------------------------- scenes

    private void Scenes()
    {
        var files = new Dictionary<string, byte[]>
        {
            ["ascii"] = Encoding.UTF8.GetBytes(AsciiCases.Scene),
            ["blender"] = SceneMaker.BlenderLike().Write(),
            ["version6"] = new FbxDocument { Version = 6100 }.Write(),
            ["no_objects"] = new FbxDocument().Write(),
        };
        for (var seed = 0; seed < 60; seed++)
            files[$"random{seed:D2}"] = new SceneMaker((ulong)seed).Document().Write(seed % 4 == 0 ? 7500 : 7100);

        var hashes = new List<string>();
        foreach (var (name, bytes) in files)
        {
            _fixtures.Bytes($"fbx/scenes/{name}.fbx", bytes);
            var text = SceneText(bytes);
            hashes.Add($"{name} {Hash.Of(text)}");
            if (!name.StartsWith("random") || string.CompareOrdinal(name, "random12") < 0)
                Text($"scenes/{name}.txt", text);
        }

        Lines("scenes/hashes.txt", hashes);

        var damaged = new List<string>();
        foreach (var name in new[] { "ascii", "blender", "random01", "random03", "random05", "random08", "random11" })
        {
            var results = new List<string>();
            for (ulong seed = 0; seed < 600; seed++)
                results.Add(Hash.Short(SceneText(Damage.Of(files[name], seed))));
            damaged.Add($"{name} {string.Join(" ", results)}");
        }

        Lines("scenes/damaged.txt", damaged);
    }

    /// <summary>All that a file is read as, or why it isn't.</summary>
    private static string SceneText(byte[] bytes)
    {
        FbxScene scene;
        try
        {
            scene = FbxScene.Read(FbxDocument.Read(bytes));
        }
        catch (Exception)
        {
            return "can't be read\n";
        }

        // C# runs out of stack when it evaluates these
        foreach (var model in scene.Models.Values)
        {
            var steps = 0;
            for (var m = model; m != null; m = m.Parent)
            {
                if (steps++ > scene.Models.Count)
                    return "can't be read\n";
            }
        }

        var text = new StringBuilder(Dump.Scene(scene));
        var names = scene.Stacks.Select(s => s.Name).DefaultIfEmpty(null).ToList();
        var candidates = FbxAnimationImport.RootMotionCandidates(scene);
        for (var i = 0; i < 4; i++)
        {
            var settings = new FbxImportSettings
            {
                Take = i == 3 ? "no such take" : names[i % names.Count],
                Handedness = i % 2 == 0 ? InterchangeHandedness.FlipZ : InterchangeHandedness.FlipX,
                FrameRate = new[] { 30, 24, 60, 29.97 }[i],
                RootMotionNode = i switch { 0 => FbxAnimationExport.RootMotionNodeName, 1 => candidates.LastOrDefault(), 2 => null, _ => "" },
            };
            text.Append($"sample {i}\n");
            var stack = scene.Stacks.FirstOrDefault(s => s.Name == settings.Take) ?? scene.Stacks.FirstOrDefault();
            var frames = stack == null ? 1 : (stack.Stop - (double)stack.Start) / FbxAnimationExport.FrameTicks(settings.FrameRate);
            if (frames is > 3000 and < 3e9)
                text.Append("too long\n");
            else
                text.Append(Dump.Take(FbxAnimationImport.Sample(scene, settings)));
        }

        return text.ToString();
    }

    // ---------------------------------------------------------------- exports

    private void Exports()
    {
        var lines = new List<string>();
        for (var seed = 0; seed < 120; seed++)
        {
            var (skeleton, clips, settings) = Make.Export((ulong)seed);
            var doc = FbxAnimationExport.Build(skeleton, clips, settings, out var result);
            SetTime(doc);
            var bytes = doc.Write();
            if (seed < 5)
                _fixtures.Bytes($"fbx/exports/{seed}.fbx", bytes);
            var take = FbxAnimationImport.Sample(FbxScene.Read(FbxDocument.Read(bytes)),
                new FbxImportSettings { Take = clips[^1].Name, FrameRate = clips[^1].FrameRate, Handedness = settings.Handedness });
            lines.Add($"{seed} {bytes.Length} {Hash.Of(bytes)} {Hash.Of(Dump.Take(take))} {Dump.Result(result)}");
        }

        Lines("exports/hashes.txt", lines);
    }

    /// <summary>A fixed time in place of the clock's.</summary>
    private static void SetTime(FbxDocument doc)
    {
        var stamp = doc.Find("FBXHeaderExtension").Child("CreationTimeStamp");
        var values = new[] { 1000, 2026, 12, 23, 17, 45, 9, 321 };
        for (var i = 0; i < values.Length; i++)
            stamp.Children[i].Properties[0] = FbxProperty.Int32(values[i]);
    }
}

/// <summary>SplitMix64, which the Rust tests have as well.</summary>
internal sealed class Rng(ulong seed)
{
    private ulong _state = seed;

    public ulong Next()
    {
        _state += 0x9E3779B97F4A7C15;
        var z = _state;
        z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9;
        z = (z ^ (z >> 27)) * 0x94D049BB133111EB;
        return z ^ (z >> 31);
    }

    public ulong Below(ulong n) => Next() % n;

    public bool OneIn(ulong n) => Below(n) == 0;

    /// <summary>From -range to range, in steps that a float can hold.</summary>
    public float Float(float range) => ((int)(Next() >> 40) - 0x800000) / 8388608f * range;

    public T Pick<T>(params T[] items) => items[Below((ulong)items.Length)];
}

internal static class Hash
{
    public static string Of(ReadOnlySpan<byte> data)
    {
        var hash = 0xCBF29CE484222325;
        foreach (var b in data)
            hash = (hash ^ b) * 0x100000001B3;
        return hash.ToString("X16");
    }

    public static string Of(string text) => Of(Encoding.UTF8.GetBytes(text));

    public static string Short(string text) => text == "can't be read\n" ? "-" : Of(text)[..8];
}

/// <summary>Changes a file by a seed. The Rust tests do the same.</summary>
internal static class Damage
{
    public static byte[] Of(byte[] bytes, ulong seed)
    {
        var rng = new Rng(seed);
        var data = bytes.ToList();
        for (var changes = 1 + rng.Below(3); changes > 0 && data.Count > 0; changes--)
        {
            var at = (int)rng.Below((ulong)data.Count);
            switch (rng.Below(12))
            {
                case 0:
                    data.RemoveRange(at, data.Count - at);
                    break;
                case 1:
                    data.RemoveRange(at, Math.Min(data.Count - at, 1 + (int)rng.Below(4)));
                    break;
                case 2:
                    data.Insert(at, (byte)" ,:;*{}\"\n&a-1.|"[(int)rng.Below(15)]);
                    break;
                case 3:
                case 4:
                    data[at] ^= (byte)(1 << (int)rng.Below(8));
                    break;
                case 5:
                case 6:
                    data[at] = (byte)" ,:;*{}\"\n&a-1.|"[(int)rng.Below(15)];
                    break;
                case 7:
                case 8:
                    data[at] = (byte)rng.Below(4);
                    break;
                default:
                    data[at] = (byte)rng.Next();
                    break;
            }
        }

        return data.ToArray();
    }
}

/// <summary>Results as text. Floats are their bits after a #, doubles after a $.</summary>
internal static class Dump
{
    public static string Document(FbxDocument doc)
    {
        var id = doc.Footer is { Length: >= 16 } ? Convert.ToHexString(doc.Footer.AsSpan(0, 16)) : "none";
        var s = new StringBuilder($"version {doc.Version} binary {doc.IsBinary} unusual {doc.SentinelRuleMismatches} footer {id}\n");
        foreach (var n in doc.Nodes)
            Node(s, n, 0);
        return s.ToString();
    }

    private static void Node(StringBuilder s, FbxNode n, int depth)
    {
        // Not the depth itself, which would make deep files long
        s.Append(' ', Math.Min(depth, 20)).Append(Quote(n.Name)).Append(n.EmptyBody ? " {}" : "");
        foreach (var p in n.Properties)
            s.Append(' ').Append(Property(p));
        s.Append('\n');
        foreach (var c in n.Children)
            Node(s, c, depth + 1);
        if (n.Children.Count > 0)
            s.Append(' ', Math.Min(depth, 20)).Append("}\n");
    }

    private static string Property(FbxProperty p)
    {
        var mark = p.IsArray ? p.Compressed switch { true => "+", false => "-", null => "?" } : "";
        return $"{(char)p.Type}{mark}:" + p.Value switch
        {
            string v => Quote(v),
            byte[] v => Convert.ToHexString(v),
            float v => $"#{BitConverter.SingleToInt32Bits(v):X8}",
            double v => Bits(v),
            int[] v => string.Join(",", v),
            long[] v => string.Join(",", v),
            float[] v => string.Join(",", v.Select(f => $"#{BitConverter.SingleToInt32Bits(f):X8}")),
            double[] v => string.Join(",", v.Select(Bits)),
            var v => Convert.ToString(v, CultureInfo.InvariantCulture),
        };
    }

    public static string Quote(string text)
    {
        var s = new StringBuilder("\"");
        foreach (var c in text)
            s.Append(c is >= ' ' and <= '~' and not '"' and not '\\' ? c.ToString() : $"\\u{(int)c:X4}");
        return s.Append('"').ToString();
    }

    public static string Bits(float v) => float.IsNaN(v) ? "#NaN" : $"#{BitConverter.SingleToInt32Bits(v):X8}";
    public static string Bits(double v) => $"${BitConverter.DoubleToInt64Bits(v):X16}";
    public static string Vector(Vector3 v) => $"{Bits(v.X)} {Bits(v.Y)} {Bits(v.Z)}";
    public static string Quaternion(Quaternion q) => $"{Bits(q.X)} {Bits(q.Y)} {Bits(q.Z)} {Bits(q.W)}";
    public static string Transform(InterchangeTransform t) => $"{Vector(t.Translation)} {Quaternion(t.Rotation)} {Vector(t.Scale)}";

    public static string Matrix(Matrix4x4 m) => string.Join(" ",
        Enumerable.Range(0, 16).Select(i => Bits(m[i / 4, i % 4])));

    public static string Scene(FbxScene scene)
    {
        var s = new StringBuilder();
        s.Append($"version {scene.Version} creator {Quote(scene.Creator)} comment {Quote(scene.Comment)}\n");
        s.Append($"axes {scene.UpAxis} {scene.UpAxisSign} {scene.FrontAxis} {scene.FrontAxisSign} {scene.CoordAxis} {scene.CoordAxisSign}\n");
        s.Append($"unit {Bits(scene.UnitScaleFactor)} rate {Bits(scene.FrameRate)} {Quote(scene.AxisSummary())}\n");
        s.Append($"canonical {Matrix(scene.ToCanonical())}\n");
        s.Append($"other inherit types {scene.OtherInheritTypes}\n");
        foreach (var m in scene.Models.Values)
        {
            s.Append($"model {m.Id} {Quote(m.Name)} {Quote(m.Type)} parent {(m.Parent == null ? "none" : m.Parent.Id)} ");
            s.Append($"children {string.Join(",", m.Children.Select(c => c.Id))}\n");
            foreach (var (name, value) in m.Properties)
                s.Append($" {Quote(name)} {Quote(value.Type)} {string.Join(",", value.Numbers.Select(Bits))} {(value.Text == null ? "none" : Quote(value.Text))}\n");
        }

        foreach (var (id, m) in scene.BindPose.OrderBy(p => p.Key))
            s.Append($"bind {id} {Matrix(m)}\n");
        foreach (var stack in scene.Stacks)
            s.Append($"stack {stack.Id} {Quote(stack.Name)} {stack.Start} {stack.Stop} others {stack.CurveNodesOnOtherLayers}\n");
        foreach (var name in FbxAnimationImport.RootMotionCandidates(scene))
            s.Append($"candidate {Quote(name)}\n");

        // Where the models are at a few times, between keys, too
        foreach (var stack in scene.Stacks.Take(2).Prepend(null))
        {
            foreach (var time in stack == null ? new long[] { 0 } : new[] { stack.Start, stack.Start + 1234567890, stack.Start + 2309307900, stack.Stop })
            {
                foreach (var m in scene.Models.Values)
                    s.Append($"at {time} {m.Id} {Matrix(scene.World(m, stack, time))}\n");
            }
        }

        return s.ToString();
    }

    public static string Take(FbxImportedTake take)
    {
        var s = new StringBuilder();
        s.Append($"take {Quote(take.Take)} {Bits(take.SourceFrameRate)} {Bits(take.FrameRate)} {take.FrameCount} {Quote(take.Comment)}\n");
        foreach (var note in take.Notes)
            s.Append($"note {Quote(note)}\n");
        s.Append($"animated {string.Join(" ", take.Animated.OrderBy(n => n, StringComparer.Ordinal).Select(Quote))}\n");
        s.Append($"rest from bind pose {take.RestFromBindPose}\n");
        foreach (var name in take.Joints)
            s.Append($"joint {Quote(name)} {(take.JointParent[name] is { } p ? Quote(p) : "none")} {Matrix(take.Rest[name])}\n");
        if (take.RootMotion != null)
        {
            s.Append($"root motion {Quote(take.RootMotionNode)} {take.RootMotionAnimated}\n");
            foreach (var m in take.RootMotion)
                s.Append($" {Matrix(m)}\n");
        }

        foreach (var (name, frames) in take.World)
        {
            s.Append($"world {Quote(name)}\n");
            foreach (var m in frames)
                s.Append($" {Matrix(m)}\n");
        }

        foreach (var (name, values) in take.Floats)
            s.Append($"float {Quote(name)} {string.Join(" ", values.Select(Bits))}\n");
        return s.ToString();
    }

    public static string Result(FbxExportResult r) =>
        $"{r.Joints} {r.AnimatedJoints} {r.Frames} {Bits(r.FrameRate)} {r.Curves} {r.RootMotion} {r.Takes} {r.FloatTracks} {r.Meshes} {r.MeshVertices} {r.MeshTriangles} {r.Clusters}";
}

/// <summary>Skeletons, clips and meshes by a seed. The Rust tests make the same.</summary>
internal static class Make
{
    public static Quaternion Rotation(Rng rng)
    {
        var (x, y, z, w) = (rng.Float(1), rng.Float(1), rng.Float(1), rng.Float(1));
        var length = MathF.Sqrt(x * x + y * y + z * z + w * w);
        return new Quaternion(x / length, y / length, z / length, w / length);
    }

    public static Vector3 Vector(Rng rng, float range)
    {
        var (x, y, z) = (rng.Float(range), rng.Float(range), rng.Float(range));
        return new Vector3(x, y, z);
    }

    public static InterchangeTransform Transform(Rng rng, bool scaled)
    {
        var translation = Vector(rng, 2);
        var rotation = Rotation(rng);
        return new InterchangeTransform(translation, rotation, scaled ? Vector3.One + Vector(rng, 0.5f) : Vector3.One);
    }

    /// <summary>A pose that moves a little from frame to frame.</summary>
    private static InterchangeTransform[] Track(Rng rng, int frames, bool scaled)
    {
        var track = new InterchangeTransform[frames];
        var (still, turns) = (rng.OneIn(3), !rng.OneIn(3));
        var current = Transform(rng, scaled);
        var step = Transform(rng, false);
        for (var f = 0; f < frames; f++)
        {
            track[f] = current;
            if (!still)
                current.Translation += step.Translation / 16;
            if (turns)
            {
                var q = current.Rotation;
                var r = step.Rotation;
                current.Rotation = Unit(q.X + r.X / 4, q.Y + r.Y / 4, q.Z - r.Z / 4, q.W - r.W / 4);
            }
        }

        return track;
    }

    private static Quaternion Unit(float x, float y, float z, float w)
    {
        var length = MathF.Sqrt(x * x + y * y + z * z + w * w);
        return length < 0.01f ? Quaternion.Identity : new Quaternion(x / length, y / length, z / length, w / length);
    }

    public static (InterchangeSkeleton, List<InterchangeClip>, FbxExportSettings) Export(ulong seed)
    {
        var rng = new Rng(seed);
        var skeleton = new InterchangeSkeleton { Name = "Skeleton" };
        var count = (int)rng.Below(7);
        for (var j = 0; j < count; j++)
        {
            // Every fourth skeleton has children before their parents
            var parent = rng.OneIn(5) || j == 0 ? -1 : (int)rng.Below((ulong)j);
            skeleton.Joints.Add(new InterchangeJoint { Name = $"Joint {j}", Parent = parent, Rest = Transform(rng, rng.OneIn(4)) });
        }

        if (seed % 4 == 1)
        {
            skeleton.Joints.Reverse();
            foreach (var j in skeleton.Joints)
                j.Parent = j.Parent < 0 ? -1 : count - 1 - j.Parent;
        }

        var clips = new List<InterchangeClip>();
        for (var c = 1 + rng.Below(3); c > 0; c--)
            clips.Add(Clip(rng, skeleton));

        var settings = new FbxExportSettings
        {
            Handedness = rng.OneIn(2) ? InterchangeHandedness.FlipX : InterchangeHandedness.FlipZ,
            RootMotionNode = !rng.OneIn(4),
            Creator = rng.OneIn(3) ? "Someone else" : "Smithbox",
        };
        for (var m = rng.Below(3); m > 0; m--)
            settings.Meshes.Add(Mesh(rng, count));
        if (seed >= 60)
            MakeUnusual(rng, skeleton, clips, settings);
        return (skeleton, clips, settings);
    }

    /// <summary>No turn, and half a turn about each axis.</summary>
    public static readonly Quaternion[] HalfTurns = [new(0, 0, 0, 1), new(1, 0, 0, 0), new(0, 1, 0, 0), new(0, 0, 1, 0)];

    /// <summary>What a clip or a mesh of the game wouldn't have, but the export has a case for.</summary>
    private static void MakeUnusual(Rng rng, InterchangeSkeleton skeleton, List<InterchangeClip> clips, FbxExportSettings settings)
    {
        foreach (var clip in clips)
        {
            clip.FrameRate = rng.Pick(120, 100, 50, 48, 30.0004, 30.004, 23.976, 1000);
            if (clip.Tracks.Length == skeleton.Joints.Count && rng.OneIn(2))
                clip.Tracks = [.. clip.Tracks, Track(rng, clip.FrameCount, false)];
            for (var j = 0; j < clip.Tracks.Length; j++)
            {
                var isScaled = j < skeleton.Joints.Count && skeleton.Joints[j].Rest.Scale != Vector3.One;
                var kind = rng.Below(4);
                var scale = 1 + rng.Pick(1, 8, 16) / 8388608f;
                for (var f = 0; f < (clip.Tracks[j]?.Length ?? 0); f++)
                {
                    ref var pose = ref clip.Tracks[j]![f];
                    if (kind == 0)
                        pose.Rotation = rng.Pick(HalfTurns);
                    else if (kind == 1)
                        pose.Translation.Y = f % 2 == 0 ? 0f : -0f;
                    else if (kind == 2 && !isScaled)
                        pose.Scale = new Vector3(scale, 1, 1);
                }
            }
        }

        foreach (var mesh in settings.Meshes)
        {
            for (var i = 0; i < mesh.Weights.Length; i++)
            {
                if (rng.OneIn(16))
                    mesh.Weights[i] = float.NaN;
            }

            // A matrix of zeros has no inverse
            for (var j = 0; j < mesh.JointBind.Length; j++)
            {
                if (rng.OneIn(3))
                    mesh.JointBind[j] = default(Matrix4x4);
            }
        }
    }

    private static InterchangeClip Clip(Rng rng, InterchangeSkeleton skeleton)
    {
        var frames = rng.OneIn(4) ? 1 : 2 + (int)rng.Below(20);
        var clip = new InterchangeClip
        {
            Name = rng.Pick("", "a000_003000", "a000_003000", "Läuft"),
            FrameRate = rng.Pick(30, 60, 24, 29.97, 1 / (double)(1 / 30f)),
            FrameCount = frames,
            Comment = rng.Pick("", "Smithbox clip=a; fps=30"),
            // Sometimes fewer than there are joints
            Tracks = new InterchangeTransform[]?[Math.Max(0, skeleton.Joints.Count - (int)rng.Below(2))],
        };
        for (var j = 0; j < clip.Tracks.Length; j++)
        {
            // A rest pose with scale and a track without come out wrong in C#, and are left to the Rust tests
            var scaled = rng.OneIn(4) || skeleton.Joints[j].Rest.Scale != Vector3.One;
            clip.Tracks[j] = rng.OneIn(4) ? null : Track(rng, frames, scaled);
        }

        if (rng.OneIn(2))
            clip.RootMotion = Track(rng, frames, false);
        else if (rng.OneIn(3))
            clip.RootMotion = Array.Empty<InterchangeTransform>();
        foreach (var slot in new[] { "Blink", "Jaw", "7" })
        {
            if (rng.OneIn(2))
                clip.Floats[slot] = Enumerable.Range(0, rng.OneIn(5) ? 0 : frames).Select(_ => rng.Float(1)).ToArray();
        }

        return clip;
    }

    private static InterchangeMesh Mesh(Rng rng, int joints)
    {
        var count = 3 + (int)rng.Below(20);
        var mesh = new InterchangeMesh
        {
            Name = $"mesh {rng.Below(100)}",
            Material = rng.Pick("", "Skin", "Cloth"),
            Positions = new Vector3[count],
            Normals = new Vector3[count],
            UVs = rng.OneIn(3) ? null : new Vector2[count],
            Triangles = new int[3 * rng.Below(30)],
            Joints = new int[4 * count],
            Weights = new float[4 * count],
            JointBind = new Matrix4x4?[rng.Below((ulong)joints + 1)],
        };
        for (var v = 0; v < count; v++)
        {
            mesh.Positions[v] = Vector(rng, 2);
            mesh.Normals[v] = Vector(rng, 1);
            if (mesh.UVs != null)
                mesh.UVs[v] = new Vector2(rng.Float(1), rng.Float(1));
            for (var k = 0; k < 4; k++)
            {
                mesh.Joints[4 * v + k] = (int)rng.Below((ulong)joints + 2) - 1;
                mesh.Weights[4 * v + k] = rng.OneIn(2) ? 0 : rng.Float(1);
            }
        }

        for (var i = 0; i < mesh.Triangles.Length; i++)
            mesh.Triangles[i] = (int)rng.Below((ulong)count);
        for (var j = 0; j < mesh.JointBind.Length; j++)
            mesh.JointBind[j] = rng.OneIn(2) ? null : Transform(rng, rng.OneIn(3)).ToMatrix();
        return mesh;
    }
}

internal static class AsciiCases
{
    public static List<(string Name, byte[] Bytes)> All()
    {
        var cases = new List<(string, byte[])>();
        void Add(string name, string text) => cases.Add((name, Encoding.UTF8.GetBytes(text)));

        Add("empty", "");
        Add("version_comment", "; FBX 7.5.0 project file\n; FBX 7.7.0\nA: 1");
        Add("version_comment_later", "; FBX project\n;FBX 7.4\n;FBX7.4.0\n; FBX FBX\t 6.1.0.5 x\r\nA: 1");
        Add("version_comment_end", ";FBX 7.3.12");
        Add("version_comment_overflow", "; FBX 3000000.0.0\nA: 1");
        Add("version_comment_too_large", "; FBX 99999999999.0.0\nA: 1");
        Add("version_header", "; FBX 7.5.0\nFBXHeaderExtension: {\n FBXVersion: 7300\n}");
        Add("version_header_double", "FBXHeaderExtension: {\n FBXVersion: 7400.9, 1\n}\nFBXHeaderExtension: { FBXVersion: 1 }");
        Add("version_header_text", "; FBX 7.1.0\nFBXHeaderExtension: { FBXVersion: \"7300\" }");
        foreach (var version in new[] { "4294974696", "-7400", "1e300", "2147483648.5" })
            Add($"version_header_{version}", $"FBXHeaderExtension: {{ FBXVersion: {version} }}");
        Add("numbers", "A: 1, -2, +3, 2147483647, 2147483648, -2147483649, 9223372036854775807, 9223372036854775808, 00012, -0\n" +
                       "B: 1.5, -0.0, 1e5, 1E-400, 1e999, -1e999, .5, 5., 1.5E+3, 1.e2, 0.1, 123456789012345678901234567890, 2.2250738585072011e-308");
        Add("special_numbers", "A: 1.#INF, -1.#INF, -1.#IND, 1.#QNAN, -nan, +NaN, +Infinity, -infinity, -1.#inf00, 1.#SNAN");
        foreach (var number in new[] { "1-2", "-", "+", ".", "1e", "1e+", "0x1F", "1.2.3", "1_0", "+-5", "--5", "1#", "1.5f", "1..2", "e5", "-e5", "1e5.5" })
            Add($"number_{number}", $"A: {number}\nB: 1");
        Add("words", "A: Y, T, a-b.c|d, _x, W_, Word\nB: True { C: x }\nD-e.f|g: 1");
        Add("texts", "A: \"\", \"two\nlines\", \"a &quot;b&quot; &amp;\", \"; no comment\", \"Käfer \u6728 \U0001F600\", \"{}\"");
        Add("object_names", "A: \"Model::Hips\", \"::x\", \"My Class::x\", \"A::B::C\", \"N\u00E4::x\", \"x::\", \"A_1::\", \"A:B\", \":::\", \"A:::B\", \"&quot;::x\"");
        Add("arrays", "A: *3 { a: 1,2,-3 }\nB: *2 {\n a: 1,\n 2147483648\n}\nC: *4 { a: 1, -0, 2.5, -0 }\nD: *0 { a: }\nE: *0 { }\nF: *2 { a: 1,2, }\nG: *1 { a: 1.#QNAN }\nH: *0003 { a : 5,5,5 }\nI: *2 { a: 9223372036854775808, 1 }");
        Add("array_then_values", "A: *1 { a: 1 }, 5, *1 { a: 2 } { B: 2 }");
        foreach (var (name, array) in new[]
                 {
                     ("too_few", "*3 { a: 1,2 }"), ("too_many", "*1 { a: 1,2 }"), ("no_brace", "*1 a: 1"), ("not_closed", "*1 { a: 1"), ("not_a", "*1 { b: 1 }"),
                     ("text", "*1 { a: \"x\" }"), ("word", "*1 { a: x }"), ("huge", "*2147483647 { a: 1 }"), ("over", "*2147483648 { a: 1 }"),
                     ("space", "* 1 { a: 1 }"), ("no_count", "* { a: 1 }"), ("empty", "*1 { }"), ("no_comma", "*2 { a: 1 2 }"), ("two", "*2 { a: 1 a: 2 }"),
                 })
            Add($"array_{name}", $"A: {array}\n");
        Add("bodies", "A: { }\nB: 1 { }\nC: {\n D: { E: 1, 2 { } }\n F: \"x\" { G: 1 }\n}\nH:\nI:");
        Add("not_closed", "A: { B: 1");
        Add("closed_twice", "A: { B: 1 } }");
        Add("value_at_start", "1, 2");
        Add("text_at_start", "\"A\": 1");
        Add("word_at_start", "A B: 1");
        Add("brace_at_start", "{ A: 1 }");
        Add("commas", "A: ,1,2,\nB: 3,\nC: ,\nD: 1 , 2");
        Add("two_commas", "A: 1,,2");
        Add("no_quote", "A: \"x\nB: 1");
        Add("spaces", "A : 1\nB\t \t:\t2\r\n  C:3;x\n;y\n, 4 ; z\nD:5");
        Add("name_on_two_lines", "A\n: 1");
        Add("colon", ": 1");
        Add("windows_lines", "; FBX 7.4.0 project file\r\nA: 1, \"x\r\ny\" {\r\n\tB: *2 {\r\n\t\ta: 1,2\r\n\t}\r\n}\r\n");
        Add("byte_order_mark", "\uFEFFA: 1");
        Add("two_byte_order_marks", "\uFEFF\uFEFFA: 1");
        Add("vertical_tab", "A: 1\v");
        Add("letter_outside_ascii", "\u00C4: 1");
        Add("version_6", "; FBX 6.1.0 project file\nObjects:  {\n Model: \"Model::Hips\", \"Limb\" {\n  Version: 232\n  Properties60:  {\n   Property: \"Lcl Translation\", \"Lcl Translation\", \"A+\",0,1.5,-2\n  }\n" +
                         "  MultiLayer: 0\n  Shading: T\n  Vertices: 1,2,3\n  ,4,5.5\n  Culling: \"CullingOff\"\n }\n}\nConnections:  {\n Connect: \"OO\", \"Model::Hips\", \"Model::Scene\"\n}");
        Add("deep", string.Concat(Enumerable.Repeat("A: {", 400)) + string.Concat(Enumerable.Repeat("}", 400)));
        cases.Add(("bad_utf8", [.. "A: \""u8, 0xC3, 0x28, 0xE2, 0x82, (byte)'x', 0xFF, .. "\", \"M::"u8, 0xF0, 0x9F, (byte)'"']));
        cases.Add(("bad_utf8_name", [.. "A"u8, 0xC3, .. ": 1"u8]));
        cases.Add(("zero", [.. "A: 1"u8, 0, .. "B: 2"u8]));
        return cases;
    }

    public const string Scene = """
        ; FBX 7.4.0 project file
        ; ----------------------------------------------------

        FBXHeaderExtension:  {
        	FBXHeaderVersion: 1003
        	FBXVersion: 7400
        	Creator: "FBX SDK/FBX Plugins version 2020.0"
        	SceneInfo: "SceneInfo::GlobalInfo", "UserData" {
        		MetaData:  {
        			Comment: "by hand"
        		}
        	}
        }
        GlobalSettings:  {
        	Version: 1000
        	Properties70:  {
        		P: "UpAxis", "int", "Integer", "",2
        		P: "UpAxisSign", "int", "Integer", "",1
        		P: "FrontAxis", "int", "Integer", "",1
        		P: "FrontAxisSign", "int", "Integer", "",-1
        		P: "CoordAxis", "int", "Integer", "",0
        		P: "CoordAxisSign", "int", "Integer", "",1
        		P: "UnitScaleFactor", "double", "Number", "",2.54
        		P: "TimeMode", "enum", "", "",11
        	}
        }
        Definitions:  {
        	ObjectType: "Model" {
        		Count: 2
        		PropertyTemplate: "FbxNode" {
        			Properties70:  {
        				P: "RotationActive", "bool", "", "",0
        				P: "Lcl Scaling", "Lcl Scaling", "", "A",1,1,1
        			}
        		}
        	}
        }
        Objects:  {
        	Model: 2001, "Model::root", "LimbNode" {
        		Version: 232
        		Properties70:  {
        			P: "Lcl Translation", "Lcl Translation", "", "A",0,10.5,0
        			P: "Lcl Rotation", "Lcl Rotation", "", "A",90,0,45
        		}
        		Shading: Y
        	}
        	Model: 2002, "Model::Hand", "LimbNode" {
        		Properties70:  {
        			P: "RotationOrder", "enum", "", "",4
        			P: "RotationActive", "bool", "", "",1
        			P: "PreRotation", "Vector3D", "Vector", "",10,20,30
        			P: "PostRotation", "Vector3D", "Vector", "",-5,0,7
        			P: "Lcl Translation", "Lcl Translation", "", "A",1,2,3
        		}
        	}
        	AnimationStack: 3001, "AnimStack::Take 001", "" {
        		Properties70:  {
        			P: "LocalStop", "KTime", "Time", "",9622116250
        		}
        	}
        	AnimationLayer: 3002, "AnimLayer::BaseLayer", "" {
        	}
        	AnimationCurveNode: 3003, "AnimCurveNode::R", "" {
        		Properties70:  {
        			P: "d|X", "Number", "", "A",15
        			P: "d|Z", "Number", "", "A",-20
        		}
        	}
        	AnimationCurve: 3004, "AnimCurve::", "" {
        		Default: 0
        		KeyVer: 4009
        		KeyTime: *3 {
        			a: 0,3849,9622116250
        		}
        		KeyValueFloat: *3 {
        			a: 0,-30,45.5
        		}
        		KeyAttrFlags: *2 {
        			a: 8456,2
        		}
        		KeyAttrDataFloat: *8 {
        			a: 12.5,-3,218434821,0,0,0,218434821,0
        		}
        		KeyAttrRefCount: *2 {
        			a: 1,2
        		}
        	}
        }
        Connections:  {
        	;Model::root, Model::RootNode
        	C: "OO",2001,0
        	C: "OO",2002,2001
        	C: "OO",3002,3001
        	C: "OO",3003,3002
        	C: "OP",3003,2002, "Lcl Rotation"
        	C: "OP",3004,3003, "d|Y"
        }
        """;
}

/// <summary>Scenes with everything the app reads, in ways that other programs write them and in ways they shouldn't.</summary>
internal sealed class SceneMaker(ulong seed)
{
    private const long Frame = FbxAnimationExport.TicksPerSecond / 30;

    private readonly Rng _rng = new(seed);
    private readonly FbxNode _objects = new("Objects");
    private readonly FbxNode _connections = new("Connections");

    private static FbxNode P(string name, string type, params double[] values)
    {
        var p = new FbxNode("P", FbxProperty.String(name), FbxProperty.String(type), FbxProperty.String(""), FbxProperty.String("A"));
        p.Properties.AddRange(values.Select(FbxProperty.Double));
        return p;
    }

    private void Connect(string kind, long child, long parent, string property = null)
    {
        var c = _connections.Add("C", FbxProperty.String(kind), FbxProperty.Int64(child), FbxProperty.Int64(parent));
        if (property != null)
            c.Properties.Add(FbxProperty.String(property));
    }

    private double Number(float range) => _rng.OneIn(4) ? Math.Round(_rng.Float(range)) : _rng.Float(range);

    private FbxNode Vector(string name, float range, double around = 0) =>
        P(name, name.StartsWith("Lcl ") ? name : "Vector3D", around + Number(range), around + Number(range), around + Number(range));

    public FbxDocument Document()
    {
        var doc = new FbxDocument();
        var header = new FbxNode("FBXHeaderExtension");
        header.Add("Creator", FbxProperty.String("In the header"));
        if (_rng.OneIn(2))
            header.Add("SceneInfo").Add("MetaData").Add("Comment", FbxProperty.String("A comment"));
        doc.Nodes.Add(header);
        if (_rng.OneIn(2))
            doc.Nodes.Add(new FbxNode("Creator", _rng.OneIn(3) ? FbxProperty.Raw("raw"u8.ToArray()) : FbxProperty.String("Of the file")));
        if (!_rng.OneIn(6))
            doc.Nodes.Add(GlobalSettings());
        if (!_rng.OneIn(3))
            doc.Nodes.Add(Definitions());

        var models = Models();
        Stacks(models);
        BindPose(models);
        // An object without an id, and one that nothing knows
        _objects.Add("Model", FbxProperty.String("no id"));
        _objects.Add("Video", FbxProperty.Int64(5), FbxProperty.String("x"));
        doc.Nodes.Add(_objects);
        if (!_rng.OneIn(20))
            doc.Nodes.Add(_connections);
        return doc;
    }

    private FbxNode GlobalSettings()
    {
        var settings = new FbxNode("GlobalSettings");
        var props = settings.Add("Properties70");
        var axes = _rng.OneIn(6) ? new[] { _rng.Pick(0, 1, 5, -1), 1, _rng.Pick(1, 2) } : _rng.Pick(new[] { 0, 1, 2 }, new[] { 1, 2, 0 }, new[] { 2, 1, 0 }, new[] { 2, 0, 1 }, new[] { 1, 0, 2 });
        foreach (var (name, axis) in new[] { "UpAxis", "FrontAxis", "CoordAxis" }.Zip(axes))
        {
            if (!_rng.OneIn(8))
                props.Add(P(name, "int", axis));
            if (!_rng.OneIn(3))
                props.Add(P($"{name}Sign", "int", _rng.Pick(1, -1, 0)));
        }

        if (!_rng.OneIn(4))
            props.Add(P("UnitScaleFactor", "double", _rng.Pick(1, 100, 2.54, 0, -3, 30.48, 0.0123456)));
        if (!_rng.OneIn(4))
            props.Add(P("TimeMode", "enum", _rng.Below(19)));
        if (_rng.OneIn(2))
            props.Add(P("CustomFrameRate", "double", _rng.Pick(12.5, 0, -1, 23.976)));
        // Too few values to count, and none at all
        props.Add("P", FbxProperty.String("UpAxis"), FbxProperty.Int32(7));
        if (_rng.OneIn(4))
            props.Add(P("CustomFrameRate", "double"));
        return settings;
    }

    private FbxNode Definitions()
    {
        var definitions = new FbxNode("Definitions");
        definitions.Add("ObjectType", FbxProperty.String("Geometry")).Add("PropertyTemplate", FbxProperty.String("FbxNode")).Add("Properties70").Add(P("Color", "Color", 1, 2, 3));
        var type = definitions.Add("ObjectType", FbxProperty.String("Model"));
        for (var i = 1 + _rng.Below(2); i > 0; i--)
        {
            var props = type.Add("PropertyTemplate", FbxProperty.String("FbxNode")).Add("Properties70");
            props.Add(P("InheritType", "enum", _rng.Pick(0, 1)));
            props.Add(P("RotationActive", "bool", _rng.Pick(0, 1)));
            props.Add(Vector("ScalingPivot", 0));
            props.Add(P("Lcl Scaling", "Lcl Scaling", 1, 1, 1));
            props.Add(P("MinDampRangeX", "Number", 0.5));
        }

        type.Add("PropertyTemplate", FbxProperty.String("Other")).Add("Properties70").Add(P("InheritType", "enum", 2));
        return definitions;
    }

    private List<long> Models()
    {
        var ids = new List<long>();
        var count = 1 + (int)_rng.Below(9);
        for (var i = 0; i < count; i++)
        {
            // Now and then an id twice, which replaces the first
            var id = _rng.OneIn(20) && i > 0 ? ids[0] : 1000 + i;
            var name = _rng.Pick("Hips", "mixamorig:Spine", "Armature|Arm.L", "Arm.001", "Arm.L.002", "Hand_end", "Hand_END", "root", "MyRoot", "RootMotion", "Smithbox_Floats",
                "x|RootMotion.123", "Leg", "a:Leg", "ends:", ".001", "Arm.12", "Armé.003", "Head", "Tail");
            var nameProperty = _rng.Below(14) switch
            {
                0 => FbxProperty.Double(_rng.Pick(0.1, 1e17, 1e-5, 12345678901234567, -2.5, double.NaN)),
                1 => FbxProperty.Float(_rng.Pick(0.1f, 1e9f, 123456789f, 1e-5f)),
                2 => FbxProperty.Int32Array(new[] { 1 }),
                3 => FbxProperty.String(name),
                _ => FbxProperty.ObjectName(name, "Model"),
            };
            var model = _objects.Add("Model", FbxProperty.Int64(id), nameProperty, FbxProperty.String(_rng.Pick("LimbNode", "LimbNode", "LimbNode", "Root", "Null", "Mesh")));
            Properties(model.Add("Properties70"), name);
            ids.Add(id);
        }

        foreach (var id in ids.Distinct())
        {
            if (_rng.OneIn(4))
                Connect("OO", id, 0);
            var parent = _rng.Pick(ids.ToArray());
            // Upwards, so that no model is its own ancestor
            if (parent < id)
                Connect(_rng.OneIn(8) ? "OP" : "OO", id, parent);
            if (_rng.OneIn(5))
                Connect("OO", id, id);
            if (_rng.OneIn(5) && parent < id)
                Connect("OO", id, ids[0]);
        }

        return ids.Distinct().ToList();
    }

    private void Properties(FbxNode props, string name)
    {
        foreach (var (property, range, around) in new[] { ("Lcl Translation", 10f, 0.0), ("Lcl Rotation", 200f, 0), ("Lcl Scaling", 0.5f, 1), ("PreRotation", 90f, 0), ("PostRotation", 90f, 0) })
        {
            if (!_rng.OneIn(3))
                props.Add(Vector(property, range, around));
        }

        foreach (var property in new[] { "RotationOffset", "RotationPivot", "ScalingOffset", "ScalingPivot" })
        {
            if (_rng.OneIn(4))
                props.Add(Vector(property, 3));
        }

        if (_rng.OneIn(2))
            props.Add(P("RotationActive", "bool", _rng.Pick(1, 1, 0)));
        if (_rng.OneIn(2))
            props.Add(P("RotationOrder", "enum", _rng.Below(8)));
        if (_rng.OneIn(3))
            props.Add(P("InheritType", "enum", _rng.Pick(0, 1, 2)));
        if (_rng.OneIn(6))
            props.Add(P("Lcl Translation", "Lcl Translation", 1, 2));
        if (_rng.OneIn(3))
            props.Add("P", FbxProperty.String("Note"), FbxProperty.String("KString"), FbxProperty.String(""), FbxProperty.String("U"), FbxProperty.Int32(3), FbxProperty.String("text"), FbxProperty.String("more"));
        if (name != "Smithbox_Floats")
            return;
        props.Add(P("Blink", "Number", 0.25));
        props.Add(P("Jaw", "Number"));
        props.Add(P("Tongue", "double", 0.75));
        props.Add(P("Brow", "double", 0.5));
    }

    private void Stacks(List<long> models)
    {
        var stacks = (int)_rng.Below(4);
        var layers = new List<long>();
        for (var i = 0; i < stacks; i++)
        {
            var stack = _objects.Add("AnimationStack", FbxProperty.Int64(2000 + i), FbxProperty.ObjectName(_rng.Pick("Take 001", "Armature|walk", $"Take {i}"), "AnimStack"), FbxProperty.String(""));
            if (!_rng.OneIn(4))
            {
                var props = stack.Add("Properties70");
                props.Add("P", FbxProperty.String("LocalStart"), FbxProperty.String("KTime"), FbxProperty.String("Time"), FbxProperty.String(""), FbxProperty.Int64(_rng.Pick(0, Frame, -2 * Frame)));
                props.Add("P", FbxProperty.String("LocalStop"), FbxProperty.String("KTime"), FbxProperty.String("Time"), FbxProperty.String(""), FbxProperty.Int64(Frame * (long)_rng.Below(7) + (long)_rng.Below(3) * 500_000_000));
            }

            for (var l = _rng.Below(4); l > 0; l--)
            {
                var layer = 3000 + layers.Count;
                _objects.Add("AnimationLayer", FbxProperty.Int64(layer), FbxProperty.ObjectName("Layer", "AnimLayer"), FbxProperty.String("")).EmptyBody = true;
                layers.Add(layer);
                Connect("OO", layer, 2000 + i);
            }
        }

        if (layers.Count == 0)
            return;
        var curves = 0;
        for (var n = 0; n < 4 + (int)_rng.Below(14); n++)
        {
            var node = 4000 + n;
            var props = _objects.Add("AnimationCurveNode", FbxProperty.Int64(node), FbxProperty.ObjectName("T", "AnimCurveNode"), FbxProperty.String("")).Add("Properties70");
            foreach (var axis in new[] { "d|X", "d|Y", "d|Z", "d" })
            {
                if (!_rng.OneIn(3))
                    props.Add(P(axis, "Number", Number(5)));
            }

            Connect("OO", node, _rng.Pick(layers.ToArray()));
            if (_rng.OneIn(8))
                Connect("OO", node, _rng.Pick(layers.ToArray()));
            if (!_rng.OneIn(10))
                Connect(_rng.OneIn(12) ? "OO" : "OP", node, _rng.Pick(models.ToArray()), _rng.Pick("Lcl Translation", "Lcl Rotation", "Lcl Rotation", "Lcl Scaling", "Visibility", "Blink", "Tongue"));
            foreach (var axis in new[] { "d|X", "d|Y", "d|Z", "other" })
            {
                if (_rng.OneIn(3))
                    continue;
                _objects.Children.Add(Curve(5000 + curves));
                Connect("OP", 5000 + curves, node, axis);
                // A curve can drive two channels
                if (_rng.OneIn(8))
                    Connect("OP", 5000 + curves, node, "d|Z");
                curves++;
            }
        }
    }

    private FbxNode Curve(long id)
    {
        var curve = new FbxNode("AnimationCurve", FbxProperty.Int64(id), FbxProperty.ObjectName("", "AnimCurve"), FbxProperty.String(""));
        if (!_rng.OneIn(3))
            curve.Add("Default", FbxProperty.Double(Number(5)));
        var count = (int)_rng.Below(6);
        if (_rng.OneIn(12))
            return curve;

        var times = new long[count];
        var time = Frame * (long)_rng.Below(3) - Frame;
        for (var i = 0; i < count; i++)
        {
            times[i] = time;
            // Some at the same time, and in rare cases one before the last
            time += _rng.Below(8) switch { 0 => 0, 1 => _rng.OneIn(3) ? -Frame : Frame, 2 => Frame / 3, _ => Frame * (1 + (long)_rng.Below(3)) };
        }

        var values = Enumerable.Range(0, _rng.OneIn(10) ? count + 1 : count).Select(_ => _rng.Float(3)).ToArray();
        curve.Add("KeyTime", FbxProperty.Int64Array(times));
        if (_rng.OneIn(6))
            curve.Add("KeyValueDouble", FbxProperty.DoubleArray(values.Select(v => v / 3.0).ToArray()));
        else
            curve.Add("KeyValueFloat", FbxProperty.FloatArray(values));

        // Flags for one key, for all, or for groups of them that may be too few or too many
        var groups = 1 + (int)_rng.Below(3);
        if (_rng.OneIn(8))
            return curve;
        curve.Add("KeyAttrFlags", FbxProperty.Int32Array(Enumerable.Range(0, groups).Select(_ => _rng.Pick(0x2, 0x102, 0x4, 0x8, 0x2108, 0x408, 0)).ToArray()));
        if (!_rng.OneIn(6))
            curve.Add("KeyAttrDataFloat", FbxProperty.FloatArray(Enumerable.Range(0, 4 * groups - (int)_rng.Below(4)).Select(_ => _rng.Float(20)).ToArray()));
        if (!_rng.OneIn(5))
            curve.Add("KeyAttrRefCount", FbxProperty.Int32Array(Enumerable.Range(0, groups).Select(_ => (int)_rng.Below(4) - (_rng.OneIn(9) ? 5 : 0)).ToArray()));
        return curve;
    }

    private void BindPose(List<long> models)
    {
        FbxProperty Matrix() => FbxProperty.DoubleArray(Enumerable.Range(0, 16)
            .Select(i => Convert.ToDouble(Make.Transform(_rng, false).ToMatrix()[i / 4, i % 4])).ToArray());

        if (_rng.OneIn(2))
        {
            var pose = _objects.Add("Pose", FbxProperty.Int64(6000), FbxProperty.String("x"), FbxProperty.String("BindPose"));
            pose.Add("Type", FbxProperty.String(_rng.OneIn(5) ? "RestPose" : "BindPose"));
            var all = _rng.OneIn(2);
            foreach (var id in models.Where(_ => all || !_rng.OneIn(3)))
            {
                var node = pose.Add("PoseNode");
                node.Add("Node", FbxProperty.Int64(id));
                node.Add("Matrix", _rng.OneIn(9) ? FbxProperty.DoubleArray(new double[3]) : Matrix());
            }
        }

        for (var i = 0; i < (int)_rng.Below(4); i++)
        {
            var cluster = _objects.Add("Deformer", FbxProperty.Int64(7000 + i), FbxProperty.ObjectName("", "SubDeformer"), FbxProperty.String(_rng.OneIn(5) ? "Skin" : "Cluster"));
            if (!_rng.OneIn(6))
                cluster.Add("TransformLink", Matrix());
            Connect("OO", _rng.Pick(models.ToArray()), 7000 + i);
        }
    }

    /// <summary>As Blender's exporter writes an armature: centimetres, an armature scaled by 100, and bones at the ends.</summary>
    public static FbxDocument BlenderLike()
    {
        var maker = new SceneMaker(0);
        var doc = new FbxDocument();
        doc.Nodes.Add(new FbxNode("Creator", FbxProperty.String("Blender (stable FBX IO) - 4.2.0 - 5.12.3")));
        var props = new FbxNode("GlobalSettings");
        props.Add("Properties70").Children.AddRange([
            P("UpAxis", "int", 1), P("FrontAxis", "int", 2), P("CoordAxis", "int", 0), P("UnitScaleFactor", "double", 1), P("TimeMode", "enum", 11), P("CustomFrameRate", "double", 24),
        ]);
        doc.Nodes.Add(props);

        void Model(long id, string name, string type, long parent, params FbxNode[] properties)
        {
            maker._objects.Add("Model", FbxProperty.Int64(id), FbxProperty.ObjectName(name, "Model"), FbxProperty.String(type)).Add("Properties70").Children.AddRange(properties);
            maker.Connect("OO", id, parent);
        }

        Model(1, "Armature", "Null", 0, P("Lcl Rotation", "Lcl Rotation", -90.00000933466734, 0, 0), P("Lcl Scaling", "Lcl Scaling", 100, 100, 100), P("InheritType", "enum", 1));
        Model(2, "root", "LimbNode", 1, P("Lcl Translation", "Lcl Translation", 0, 0.1, 0.9));
        Model(3, "Spine.001", "LimbNode", 2, P("Lcl Translation", "Lcl Translation", 0, 0.25, 0), P("Lcl Rotation", "Lcl Rotation", 12.5, -3, 0.25));
        Model(4, "Spine.001_end", "LimbNode", 3, P("Lcl Translation", "Lcl Translation", 0, 0.2, 0));
        var stack = maker._objects.Add("AnimationStack", FbxProperty.Int64(10), FbxProperty.ObjectName("Armature|walk", "AnimStack"), FbxProperty.String("")).Add("Properties70");
        const long frame = FbxAnimationExport.TicksPerSecond / 24;
        stack.Add(P("LocalStart", "KTime", 0));
        stack.Add(P("LocalStop", "KTime", 5 * frame));
        maker._objects.Add("AnimationLayer", FbxProperty.Int64(11), FbxProperty.ObjectName("Armature|walk", "AnimLayer"), FbxProperty.String("")).EmptyBody = true;
        maker.Connect("OO", 11, 10);
        long next = 20;
        foreach (var (model, property) in new[] { (1L, "Lcl Rotation"), (1L, "Lcl Scaling"), (2L, "Lcl Translation"), (3L, "Lcl Rotation") })
        {
            var node = next++;
            maker._objects.Add("AnimationCurveNode", FbxProperty.Int64(node), FbxProperty.ObjectName("R", "AnimCurveNode"), FbxProperty.String("")).Add("Properties70");
            maker.Connect("OO", node, 11);
            maker.Connect("OP", node, model, property);
            foreach (var (axis, k) in new[] { "d|X", "d|Y", "d|Z" }.Select((a, k) => (a, k)))
            {
                var curve = maker._objects.Add("AnimationCurve", FbxProperty.Int64(next), FbxProperty.ObjectName("", "AnimCurve"), FbxProperty.String(""));
                curve.Add("Default", FbxProperty.Double(0));
                curve.Add("KeyTime", FbxProperty.Int64Array(Enumerable.Range(0, 6).Select(i => i * frame).ToArray()));
                curve.Add("KeyValueFloat", FbxProperty.FloatArray(Enumerable.Range(0, 6).Select(i => property switch
                {
                    "Lcl Scaling" => 100f,
                    "Lcl Translation" => k * 0.3f + i * i * 0.01f,
                    _ when model == 1 => k == 0 ? -90.00001f : 0,
                    _ => 10 * k - i * 7.5f,
                }).ToArray()));
                curve.Add("KeyAttrFlags", FbxProperty.Int32Array(new[] { 24836 }));
                curve.Add("KeyAttrDataFloat", FbxProperty.FloatArray(new[] { 0, 0, 9.419963346924634e-30f, 0 }));
                curve.Add("KeyAttrRefCount", FbxProperty.Int32Array(new[] { 6 }));
                maker.Connect("OP", next++, node, axis);
            }
        }

        doc.Nodes.Add(maker._objects);
        doc.Nodes.Add(maker._connections);
        return doc;
    }
}
