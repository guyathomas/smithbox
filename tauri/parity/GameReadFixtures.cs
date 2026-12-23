using System.Buffers.Binary;
using System.Globalization;
using System.Text;
using Andre.Core;
using Andre.Formats.GameRead;

namespace Smithbox.Parity;

/// <summary>
/// What the readers of the game file check say about files, for one group of formats: <c>group.cases.json</c> with whole reports
/// of files made by hand, and <c>group.fuzz.json</c> with hashes of the reports of many damaged ones. The Rust side of this is
/// crates/sb-gameread/tests/readers.rs.
/// Set GAMEREAD_SHOW to group:entry:seed to see one report behind a hash.
/// </summary>
public sealed class GameReadFixtures
{
    private sealed record Edit(int At, string Bytes);
    private sealed record Case(string Name, string Reader, string Game, string As, string File, int Length, List<Edit> Edits, string[] Report);
    private sealed record FuzzCase(string Reader, string Game, string As, string File, string Hashes);

    private readonly Fixtures _fixtures;
    private readonly string _group;
    private readonly string[] _show;
    private readonly Dictionary<string, byte[]> _files = [];
    private readonly List<Case> _cases = [];
    private readonly List<FuzzCase> _fuzz = [];

    public GameReadFixtures(Fixtures fixtures, string group)
    {
        (_fixtures, _group) = (fixtures, group);
        CultureInfo.CurrentCulture = CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        _show = Environment.GetEnvironmentVariable("GAMEREAD_SHOW")?.Split(':');
        if (_show != null && _show[0] != group) _show = [];
    }

    /// <summary>Adds a file that only these tests have. Gives the path the others take.</summary>
    public string File(string name, byte[] data)
    {
        var path = $"sb-gameread/{_group}/{name}";
        _files[path] = data;
        if (_show == null) _fixtures.Bytes($"{_group}/{name}", data);
        return path;
    }

    /// <param name="path">A crate and a file in its tests/fixtures folder, such as sb-nav/nva/er.bin</param>
    public byte[] Load(string path)
    {
        if (!_files.TryGetValue(path, out var data))
        {
            var (crate, file) = (path[..path.IndexOf('/')], path[(path.IndexOf('/') + 1)..]);
            _files[path] = data = System.IO.File.ReadAllBytes(Path.Join(_fixtures.Directory, "..", "..", "..", crate, "tests", "fixtures", file));
        }
        return data;
    }

    /// <summary>The files of a folder in another crate's fixtures with this ending, as paths, in order.</summary>
    public string[] Find(string folder, string ending)
    {
        var (crate, inside) = (folder[..folder.IndexOf('/')], folder[(folder.IndexOf('/') + 1)..]);
        var full = Path.Join(_fixtures.Directory, "..", "..", "..", crate, "tests", "fixtures", inside);
        return Directory.GetFiles(full, $"*{ending}").Select(f => $"{folder}/{Path.GetFileName(f)}").Order(StringComparer.Ordinal).ToArray();
    }

    /// <summary>One file and its whole report. <paramref name="edit"/> changes a copy of it, or gives another one.</summary>
    /// <param name="name">What is wrong with it</param>
    /// <param name="saveAs">The name it is saved as</param>
    public void Add<T>(string name, Game game, string saveAs, string path, Func<byte[], byte[]> edit = null) where T : IGameFileReader, new()
    {
        if (_show != null) return;
        var file = Load(path);
        var data = edit == null ? file : edit([.. file]);
        _cases.Add(new(name, typeof(T).Name, game.ToString(), saveAs, path, data.Length, Edits(file, data), Report(new T(), game, saveAs, data)));
    }

    public void Add<T>(string name, Game game, string saveAs, string path, Action<byte[]> edit) where T : IGameFileReader, new() =>
        Add<T>(name, game, saveAs, path, data => { edit(data); return data; });

    /// <summary>The file with <paramref name="count"/> kinds of damage, the first being none.</summary>
    public void Fuzz<T>(Game game, string saveAs, string path, int count) where T : IGameFileReader, new()
    {
        if (_show is { Length: 0 } || _show != null && _show[1] != _fuzz.Count.ToString()) { _fuzz.Add(null); return; }
        if (_show != null)
        {
            Console.WriteLine(string.Join('\n', Report(new T(), game, saveAs, Damage(Load(path), uint.Parse(_show[2])))));
            _fuzz.Add(null);
            return;
        }

        var hashes = new StringBuilder();
        for (var seed = 0u; seed < count; seed++)
        {
            var data = Damage(Load(path), seed);
            string[] report = null;
            // A damaged count can keep a reader busy for minutes
            var reading = new Thread(() => report = Report(new T(), game, saveAs, data), 64 << 20) { IsBackground = true };
            reading.Start();
            hashes.Append(reading.Join(2000) ? Hash(string.Join('\n', report)).ToString("x8") : "--slow--");
        }
        _fuzz.Add(new(typeof(T).Name, game.ToString(), saveAs, path, hashes.ToString()));
    }

    public void Save()
    {
        if (_show != null) return;
        _fixtures.Json($"{_group}.cases.json", _cases);
        if (_fuzz.Count > 0) _fixtures.Json($"{_group}.fuzz.json", _fuzz);

        var rules = _cases.SelectMany(c => c.Report).Where(l => l.StartsWith("- ")).Select(l => l.Split(' ')[2]).Distinct().Order(StringComparer.Ordinal);
        Console.WriteLine($"{_group}: {_cases.Count} cases for {string.Join(' ', rules)}");
    }

    private static string[] Report(IGameFileReader reader, Game game, string name, byte[] data)
    {
        try
        {
            var file = new GameFile(data);
            if (!reader.Handles(name, file)) return ["not for this reader"];

            var report = new GameReadReport(name, GameReadProfile.For(game));
            try
            {
                reader.Check(name, file, report);
            }
            catch (GameReadOutOfBoundsException e)
            {
                report.Fatal("OutOfBounds", e.Offset,
                    $"The file points to data outside itself: {e.Message}. The game doesn't check this, so it will likely crash.");
            }
            return
            [
                .. report.Issues.Select(i => $"- {i.Severity} {i.Rule} {i.Offset} {i.Message}"),
                .. report.Counts.Where(c => c.Value > GameReadReport.MaxPerRule).OrderBy(c => c.Key, StringComparer.Ordinal).Select(c => $"{c.Value} of {c.Key}"),
                report.Broken ? "broken" : "loads",
            ];
        }
        catch (Exception)
        {
            return ["the check failed"];
        }
    }

    private static List<Edit> Edits(byte[] from, byte[] to)
    {
        List<Edit> edits = [];
        for (var at = 0; at < to.Length; at++)
        {
            if (at < from.Length && from[at] == to[at]) continue;
            var end = at + 1;
            while (end < to.Length && (end >= from.Length || from[end] != to[end])) end++;
            edits.Add(new(at, Convert.ToHexString(to.AsSpan(at, end - at))));
            at = end;
        }
        return edits;
    }

    /// <summary>FNV-1a, folded to 32 bits</summary>
    private static uint Hash(string text)
    {
        var hash = 0xCBF29CE484222325;
        foreach (var b in Encoding.UTF8.GetBytes(text)) hash = unchecked((hash ^ b) * 0x100000001B3);
        return (uint)(hash ^ hash >> 32);
    }

    /// <summary>The same as `damage` in crates/sb-gameread/tests/readers.rs</summary>
    private static byte[] Damage(byte[] file, uint seed)
    {
        byte[] data = [.. file];
        if (seed == 0 || data.Length < 8) return data;
        ulong state = seed;

        ulong Next(ulong below)
        {
            unchecked
            {
                var z = state += 0x9E3779B97F4A7C15;
                z = (z ^ z >> 30) * 0xBF58476D1CE4E5B9;
                z = (z ^ z >> 27) * 0x94D049BB133111EB;
                return (z ^ z >> 31) % below;
            }
        }

        for (var edits = 1 + Next(3); edits > 0; edits--)
        {
            var length = (ulong)data.Length;
            if (Next(24) == 0)
            {
                data = data[..(int)(8 + Next(length - 7))];
                continue;
            }
            var width = 1 << (int)Next(4);
            // What is near the start decides about more than the rest
            var range = Next(3) switch { 0ul => Math.Min(length, 0x80), 1ul => Math.Min(length, 0x400), _ => length };
            var at = Math.Min((int)Next(range) & -width, data.Length - width);
            var old = 0ul;
            for (var i = 0; i < width; i++) old |= (ulong)data[at + i] << 8 * i;
            ulong value = Next(12) switch
            {
                0 => 0ul,
                1 => 1ul,
                2 => ulong.MaxValue,
                3 => ulong.MaxValue >> 65 - 8 * width,
                4 => 1ul << 8 * width - 1,
                5 => unchecked(old + 1),
                6 => unchecked(old - 1),
                7 => old ^ 1ul << (int)Next((ulong)width * 8),
                8 => Next(0x100),
                9 => Next(length),
                10 => Next(length) & ~7ul,
                _ => Next(ulong.MaxValue),
            };
            for (var i = 0; i < width; i++) data[at + i] = (byte)(value >> 8 * i);
        }
        return data;
    }
}
