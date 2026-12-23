using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Serialization;
using SoulsFormats;

namespace Smithbox.Parity;

/// <summary>
/// The files of one format, in a folder of its own: a .bin with a .json of the values C# reads from it, and a .written
/// if C# writes something else than it read.
/// </summary>
public sealed class FormatFixtures<T>(Fixtures fixtures, string folder, Func<T, object> values) where T : SoulsFile<T>, new()
{
    private static readonly JsonSerializerOptions Options = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        IncludeFields = true,
        Converters = { new JsonStringEnumConverter() }
    };

    private readonly List<(string Name, byte[] Data)> _files = [];

    public static int[] Ints(IEnumerable<byte> bytes) => bytes.Select(b => (int)b).ToArray();

    public byte[] Save(string name, T file)
    {
        var data = file.Write();
        Save(name, data);
        return data;
    }

    /// <summary>Set canWrite to false for a format, or a file, that C# only reads.</summary>
    public void Save(string name, byte[] data, bool canWrite = true)
    {
        fixtures.Bytes($"{folder}/{name}.bin", data);
        var read = SoulsFile<T>.Read(data);
        fixtures.Bytes($"{folder}/{name}.json", JsonSerializer.SerializeToUtf8Bytes(values(read), Options));
        _files.Add((name, data));

        // One from an earlier run would be taken for what C# writes now
        File.Delete(Path.Join(fixtures.Directory, folder, $"{name}.written"));
        if (canWrite && read.Write() is var written && !written.AsSpan().SequenceEqual(data))
        {
            Console.WriteLine($"{folder}/{name}: C# writes it differently than it was read");
            fixtures.Bytes($"{folder}/{name}.written", written);
        }
    }

    /// <summary>What C# writes after a change that the test makes as well.</summary>
    public void SaveEdited(string source, Action<T> edit)
    {
        var file = SoulsFile<T>.Read(_files.First(f => f.Name == source).Data);
        edit(file);
        fixtures.Bytes($"{folder}/edited.{source}", file.Write());
    }

    /// <summary>
    /// Changes a byte of each file, or cuts it short, many times over: damaged.txt has the position, the new value and a
    /// hash of what C# makes of the file.
    /// </summary>
    public void SaveDamaged(Random random, int changes, Func<T, byte[]> result = null)
    {
        // Lists get the capacity a damaged count says, which could be all the memory there is.
        // Running out counts as unreadable: such a file ends before its list does.
        AppContext.SetData("GCHeapHardLimit", 1UL << 30);
        GC.RefreshMemoryLimit();

        var text = new StringBuilder();
        foreach (var (name, data) in _files.OrderBy(f => f.Name, StringComparer.Ordinal))
        {
            text.Append($">{name}\n");
            for (int i = 0; i < changes; i++)
            {
                // Most counts and offsets are at the start
                int position = random.Next(i % 2 == 0 ? Math.Min(data.Length, 0x180) : data.Length);
                var cut = i % 8 == 7;
                var damaged = cut ? data[..position] : (byte[])data.Clone();
                if (!cut)
                {
                    byte old = data[position];
                    damaged[position] = random.Next(6) switch
                    {
                        0 => 0,
                        1 => 1,
                        2 => 0xFF,
                        3 => (byte)(old + 4),
                        4 => (byte)(old ^ 1 << random.Next(8)),
                        _ => (byte)random.Next(256)
                    };
                }

                BinaryReaderEx.IgnoreAsserts = i % 5 == 4;
                var change = cut ? "cut" : damaged[position].ToString("X");
                var outcome = Outcome(damaged, result ?? (file => file.Write()));
                text.Append($"{position:X} {change} {outcome}{(BinaryReaderEx.IgnoreAsserts ? " lenient" : "")}\n");
                BinaryReaderEx.IgnoreAsserts = false;
            }
        }
        fixtures.Bytes($"{folder}/damaged.txt", Encoding.ASCII.GetBytes(text.ToString()));
    }

    private static string Outcome(byte[] data, Func<T, byte[]> result)
    {
        try
        {
            // Not Read, which would take the file for a compressed one if it looks like that
            var written = result(SoulsFile<T>.ReadIgnoreCompression(data));
            return written.Aggregate(2166136261u, (hash, b) => (hash ^ b) * 16777619).ToString("X8");
        }
        catch (Exception)
        {
            return "error";
        }
    }
}
