using System.Buffers.Binary;
using System.Text;
using Andre.Core;
using Andre.Formats.GameRead;

namespace Smithbox.Parity;

/// <summary>The game file check: graphics settings, in each version of the format.</summary>
public sealed class GameReadGparam : IFixtureGenerator
{
    private static readonly Game[] Games = [Game.ER, Game.NR, Game.AC6, Game.SDT, Game.DS3, Game.DS2S, Game.DS2];

    public string Crate => "sb-gameread";

    public void Generate(Fixtures fixtures)
    {
        var group = new GameReadFixtures(fixtures, "gparam");
        var settings = new[] { 2, 3, 4, 5, 6 }.ToDictionary(version => version, version => new Settings(version));
        var files = settings.ToDictionary(s => s.Key, s => group.File($"v{s.Key}.gparam", s.Value.Data));

        foreach (var game in Games)
        {
            var versions = GameReadProfile.For(game).GparamVersions;
            var own = settings[versions[^1]];
            void Add(string name, int version, Action<byte[]> edit) => group.Add<GparamGameReader>(name, game, "m10_00_0000.gparam", files[version], edit);
            void Version(int version) =>
                Add($"version {version}", versions.Contains(version) ? version : versions[^1], d => Put(d, own.Header(8), version));

            for (var version = versions[0] - 1; version <= versions[^1] + 1; version++) Version(version);
            Add("another header", versions[^1], d => d[2]++);
            if (game == Game.DS2) continue;

            var file = game == Game.NR ? 6 : versions[0];
            Add("groups that do not fit", file, d => Put(d, settings[file].Header(0x10), d.Length / 4));
            if (game is Game.ER or Game.NR or Game.DS2S) Broken(settings[file], (name, edit) => Add(name, file, edit));
            if (GameReadProfile.For(game).GparamIdLists != null) Add("IDs that are not in the list", file, d => Unlisted(settings[file], d));
            if (game == Game.ER) Lists(settings[file], (name, edit) => Add(name, file, edit));
            // Two values with one ID, and from version 4 at one time
            foreach (var version in versions.Where(v => v > 3 && (v == versions[^1] || game == Game.ER)))
                Add($"values that share an ID in version {version}", version, d => Share(settings[version], d));
        }

        group.Add<GparamGameReader>("values that end with the file", Game.NR, "m10.gparam", files[6], d => EndWithFile(settings[6], d, 0));
        group.Add<GparamGameReader>("values that end a byte after the file", Game.NR, "m10.gparam", files[6], d => EndWithFile(settings[6], d, 1));
        group.Add<GparamGameReader>("fields in another order", Game.ER, "m10.gparam", files[3], d => AnotherOrder(settings[3], d));
        group.Add<GparamGameReader>("no IDs up to the end", Game.AC6, "m10.gparam", files[3], d => NoValues(settings[3], d));
        group.Add<GparamGameReader>("the settings of Dark Souls II", Game.ER, "m10.gparam", files[2]);
        group.Add<GparamGameReader>("the settings of Elden Ring", Game.DS2S, "m10.fltparam", files[5]);
        group.Add<GparamGameReader>("a file of 79 bytes", Game.ER, "m10.gparam", files[5], d => d[..0x4F]);
        group.Add<GparamGameReader>("a game whose settings are not known", Game.DS1R, "m10.gparam", files[3], d => { d[0] = 0; });
        group.Add<GparamGameReader>("another name", Game.ER, "m10.gparam.bak", files[5]);
        group.Add<GparamGameReader>("a table the game's own file has like this", Game.DS3, "S_template.gparam", files[3], d => Put(d, 0x14, 1000));

        foreach (var (game, version) in new[] { (Game.ER, 3), (Game.ER, 5), (Game.NR, 6), (Game.AC6, 4), (Game.SDT, 5), (Game.DS3, 3), (Game.DS2S, 2), (Game.DS2, 2) })
            group.Fuzz<GparamGameReader>(game, "m10.gparam", files[version], 60);
        foreach (var (game, name) in new[] { (Game.ER, "V5"), (Game.NR, "V6"), (Game.SDT, "V3"), (Game.DS2S, "V2") })
            group.Fuzz<GparamGameReader>(game, "m10.gparam", $"sb-scripts/gparam/{name}.bin", 40);
        group.Save();
    }

    private static void Broken(Settings s, Action<string, Action<byte[]>> add)
    {
        add("a negative number of groups", d => Put(d, s.Header(0x10), -1));
        add("groups outside, and one twice", d =>
        {
            Put(d, s.Groups[0].Slot, d.Length);
            d[s.Groups[2].At + 8 + (s.Version == 2 ? 1 : 2)] = (byte)'2';
            Put(d, s.Groups[2].At, int.MaxValue);
        });
        // The last text of the file loses its end
        add("a group without the end of its name", d =>
        {
            Put(d, s.Groups[0].Slot, d.Length - 12 - Read(d, s.Header(0x1C)));
            d.AsSpan(d.Length - 4).Fill((byte)'a');
        });
        add("fields that do not work", d =>
        {
            var fields = s.Groups[0].Fields;
            Put(d, fields[0].Slot, d.Length);
            d[fields[1].At + s.TypeAt] = 0;
            d[fields[2].At + s.TypeAt] = 16;
            Put(d, fields[3].At, d.Length);
            Put(d, fields[4].At + 4, d.Length);
        });
        add("values that share an ID", d => Share(s, d));
        add("more values than the count can say", d => More(s, d));
    }

    /// <summary>256 values where the count is 0, and 259 where it is 3.</summary>
    private static void More(Settings s, byte[] d)
    {
        var fields = s.Groups[2].Fields;
        var start = Read(d, fields[0].At);
        d[fields[0].At + (s.Version < 6 ? 9 : 8)] = 0;
        Put(d, fields[1].At, start + 256);
        Put(d, fields[2].At, start + 256 + 259);
    }

    private static void Lists(Settings s, Action<string, Action<byte[]>> add)
    {
        add("lists that do not fit", d => Put(d, 0x34, d.Length));
        add("a list outside, and none for a group", d => { Put(d, s.Lists[0] + 4, -1); Put(d, s.Lists[2], 9); });
        add("two lists for a group", d => Put(d, s.Lists[1], 0));
        add("a list without IDs before the one of a group", d => Put(d, s.Lists[1], 2));
        add("a table of IDs for more groups", d => Put(d, 0x14, 1000));
        add("no table of IDs", d => { Put(d, 0x14, 0); Put(d, 0x30, Read(d, 0x38)); Put(d, s.Lists[1] + 8, d.Length - Read(d, 0x3C)); });
        add("a negative table of IDs", d => Put(d, 0x14, -1));
        // The game takes 20 bytes of the table: two rows for three groups
        foreach (var past in new[] { 0, 1 })
            add(past == 0 ? "a list and a table that just fit" : "a list and a table that are a byte too far", d =>
            {
                Put(d, 0x30, Read(d, 0x38) - 20 + past);
                Put(d, s.Lists[1] + 4, 2);
                Put(d, s.Lists[1] + 8, d.Length - 8 + past - Read(d, 0x3C));
            });
    }

    /// <summary>
    /// Values of each type, 300 values of one field, and the ID of the last one that end with the file, or this many bytes after it.
    /// </summary>
    private static void EndWithFile(Settings s, byte[] d, int past)
    {
        var (values, ids) = (Read(d, s.Header(0x28)), Read(d, s.Header(0x2C)));
        foreach (var (field, size) in s.Groups[0].Fields.Zip(Settings.Sizes)) Put(d, field.At, d.Length - 2 * size + past - values);
        var fields = s.Groups[2].Fields;
        BinaryPrimitives.WriteUInt16LittleEndian(d.AsSpan(fields[0].At + 8), 300);
        Put(d, fields[0].At + 4, d.Length - 300 * s.IdSize + past - ids);
        Put(d, fields[2].At + 4, d.Length - s.IdSize + past - ids);
    }

    /// <summary>The second field begins before the first and ends 255 bytes before it, which are too few to be uncounted values.</summary>
    private static void AnotherOrder(Settings s, byte[] d)
    {
        var fields = s.Groups[2].Fields;
        var start = Read(d, fields[0].At);
        Put(d, fields[1].At, start);
        Put(d, fields[0].At, start + 3 + 255);
        Put(d, fields[2].At, start + 3 + 255 + 3 + 256);
    }

    /// <summary>One field without values, and IDs that would begin where the file ends.</summary>
    private static void NoValues(Settings s, byte[] d)
    {
        var field = s.Groups[2].Fields[0].At;
        Put(d, s.Header(0x10), 1);
        Put(d, s.Groups[0].Slot, Read(d, s.Groups[2].Slot));
        Put(d, s.Groups[2].At, 1);
        d[field + 9] = 0;
        Put(d, field + 4, 0);
        Put(d, s.Header(0x2C), d.Length);
    }

    private static void Unlisted(Settings s, byte[] d)
    {
        var ids = s.Groups[0].Fields[1].Ids;
        Put(d, ids, 77);
        Put(d, ids + s.IdSize, -5);
    }

    private static void Share(Settings s, byte[] d)
    {
        foreach (var (field, time) in new[] { (1, 0.1f), (2, float.NaN), (3, 1e10f) })
        {
            var ids = s.Groups[0].Fields[field].Ids;
            Put(d, ids + s.IdSize, 1);
            if (s.IdSize == 8) for (var i = 0; i < 2; i++) BinaryPrimitives.WriteSingleLittleEndian(d.AsSpan(ids + i * 8 + 4), field == 3 && i == 1 ? 2e10f : time);
        }
    }

    private static void Put(byte[] data, int at, int value) => BinaryPrimitives.WriteInt32LittleEndian(data.AsSpan(at), value);
    private static int Read(byte[] data, int at) => BinaryPrimitives.ReadInt32LittleEndian(data.AsSpan(at));

    /// <summary>Three groups. The first has a field of each type with two values, the second none, and the third three with bytes.</summary>
    private sealed class Settings
    {
        public sealed record Field(int Slot, int At, int Ids);
        public sealed record Group(int Slot, int At, List<Field> Fields);

        public int Version { get; }
        public int IdSize => Version >= 4 ? 8 : 4;
        public int TypeAt => Version >= 6 ? 10 : 8;
        /// <summary>Bytes for each value of the types from 1 on.</summary>
        public static readonly int[] Sizes = [1, 2, 4, 8, 1, 2, 4, 8, 4, 8, 1, 16, 16, 16, 4];

        public byte[] Data { get; }
        public List<Group> Groups { get; } = [];
        public List<int> Lists { get; } = [];

        /// <summary>Where a number of the header is, by its place in the later files.</summary>
        public int Header(int at) => Version == 2 ? at - 4 : at;

        public Settings(int version)
        {
            Version = version;
            (byte Type, int Count, int Size)[][] groups = [[.. Sizes.Select((size, i) => ((byte)(i + 1), 2, size))], [], [(1, 3, 1), (11, 3, 1), (1, 1, 1)]];

            Data = new byte[0x4000];
            var end = 0x50;
            int Take(int size) { var at = end; end += size + 3 & ~3; return at; }
            void Text(string text) { var bytes = version == 2 ? [.. Encoding.Latin1.GetBytes(text), 0] : Encoding.Unicode.GetBytes(text + '\0'); bytes.CopyTo(Data, Take(bytes.Length)); }

            (version == 2 ? "filt"u8.ToArray() : Encoding.Unicode.GetBytes("filt")).CopyTo(Data, 0);
            Put(Data, Header(8), version);
            Put(Data, Header(0x10), groups.Length);

            var slots = Take(groups.Length * 4);
            Put(Data, Header(0x18), slots);
            var texts = end;
            Put(Data, Header(0x1C), texts);
            for (var g = 0; g < groups.Length; g++)
            {
                Groups.Add(new(slots + g * 4, Take(8), []));
                Put(Data, slots + g * 4, Groups[g].At - texts);
                Put(Data, Groups[g].At, groups[g].Length);
                Text($"é{g + 1}");
            }

            var tables = end;
            Put(Data, Header(0x20), tables);
            foreach (var (group, fields) in Groups.Zip(groups)) Put(Data, group.At + 4, Take(fields.Length * 4) - tables);

            // Each block begins where the one before ends
            var all = groups.SelectMany((fields, g) => fields.Select((field, i) => (Group: g, Index: i, Value: field))).ToList();
            var values = 0;
            var starts = all.Select(x => { var at = values; values += x.Value.Count * x.Value.Size + 3 & ~3; return at; }).ToList();
            var idCounts = all.Select(x => x.Value.Count).ToList();

            var fieldsAt = end;
            Put(Data, Header(0x24), fieldsAt);
            var ats = new List<int>();
            foreach (var ((g, i, field), n) in all.Select((x, n) => (x, n)))
            {
                var at = Take(12);
                ats.Add(at);
                var slot = tables + Read(Data, Groups[g].At + 4) + i * 4;
                Put(Data, slot, at - fieldsAt);
                Put(Data, at, starts[n]);
                Put(Data, at + 4, idCounts.Take(n).Sum() * IdSize);
                if (version >= 6) { BinaryPrimitives.WriteUInt16LittleEndian(Data.AsSpan(at + 8), (ushort)field.Count); Data[at + 10] = field.Type; }
                else (Data[at + 8], Data[at + 9]) = (field.Type, (byte)field.Count);
                Text($"field{g}{i}");
                Groups[g].Fields.Add(new(slot, at, 0));
            }

            Put(Data, Header(0x28), Take(values));
            var ids = Take(idCounts.Sum() * IdSize);
            Put(Data, Header(0x2C), ids);
            foreach (var ((g, i, field), n) in all.Select((x, n) => (x, n)))
            {
                var at = ids + idCounts.Take(n).Sum() * IdSize;
                Groups[g].Fields[i] = Groups[g].Fields[i] with { Ids = at };
                for (var v = 0; v < field.Count; v++)
                {
                    Put(Data, at + v * IdSize, v + 1);
                    if (IdSize == 8) BinaryPrimitives.WriteSingleLittleEndian(Data.AsSpan(at + v * 8 + 4), 12.5f);
                }
            }

            if (version > 2)
            {
                var rows = 2;
                Put(Data, 0x14, rows);
                Put(Data, 0x30, Take(rows * (groups.Length + 1) * 4));
                var size = version >= 5 ? 16 : 12;
                var lists = Take(groups.Length * size);
                Put(Data, 0x34, groups.Length);
                Put(Data, 0x38, lists);
                Put(Data, 0x3C, end);
                for (var g = 0; g < groups.Length; g++)
                {
                    var count = groups[g].Length == 0 ? 0 : groups[g].Max(f => f.Count);
                    Lists.Add(lists + g * size);
                    Put(Data, Lists[g], g);
                    Put(Data, Lists[g] + 4, count);
                    var at = Take(count * 4);
                    Put(Data, Lists[g] + 8, at - Read(Data, 0x3C));
                    for (var v = 0; v < count; v++) Put(Data, at + v * 4, v + 1);
                }
            }
            // Room for fields with more values, and in version 6 for 300 IDs
            var room = Take(version < 6 ? 0x200 : 300 * IdSize);
            for (var id = 0; version >= 6 && id < 300; id++) Put(Data, room + id * IdSize, id);
            Data = Data[..end];
        }
    }
}
