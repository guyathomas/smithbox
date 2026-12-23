using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using StudioCore.Editors.SoundEditor;

namespace Smithbox.Parity.SoundFormats;

/// <summary>
/// The files the Sound Editor reads (Sound Editor/Formats).
///
/// C# has no writer for them, so they are put together here, field by field. Each is a .bin with a .json of what C# reads
/// from it, null if it can't. A bank also has what C# writes when some of its sounds are replaced (.written).
/// </summary>
public sealed class ScriptSoundFormats : IFixtureGenerator
{
    public string Crate => "sb-sound";

    private static readonly JsonSerializerOptions Options = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    private Fixtures _fixtures;
    private Random _random;
    private readonly List<(string Name, byte[] Data)> _files = [];

    public void Generate(Fixtures fixtures)
    {
        _fixtures = fixtures;
        _random = new Random(1987);

        FsbFiles();
        FevFiles();
        BankFiles();
        WemFiles();
        InfoFiles();
        Damaged();
        Changed();
        Names();
    }

    #region Helpers

    /// <summary>Writes little-endian data.</summary>
    private sealed class Data : BinaryWriter
    {
        public Data() : base(new MemoryStream(), Encoding.Latin1) { }

        public int Length => (int)BaseStream.Length;

        public Data I(params int[] values) => Each(values, Write);
        public Data U(params uint[] values) => Each(values, Write);
        public Data L(params long[] values) => Each(values, Write);
        public Data S(params int[] values) => Each(values, v => Write((ushort)v));
        public Data B(params int[] values) => Each(values, v => Write((byte)v));
        public Data F(params float[] values) => Each(values, Write);

        public Data T(string text)
        {
            Write(Encoding.Latin1.GetBytes(text));
            return this;
        }

        public Data D(byte[] data)
        {
            Write(data);
            return this;
        }

        public Data Zeros(int count) => D(new byte[count]);

        /// <summary>u32 length with the terminator, characters, terminator</summary>
        public Data Inline(string text) => I(text.Length + 1).T(text).B(0);

        /// <summary>ID, size, body</summary>
        public Data Chunk(string id, byte[] body) => T(id).I(body.Length).D(body);

        private Data Each<T>(T[] values, Action<T> write)
        {
            foreach (var value in values)
                write(value);
            return this;
        }

        public byte[] Bytes => ((MemoryStream)BaseStream).ToArray();
    }

    private byte[] Junk(int count)
    {
        var data = new byte[count];
        _random.NextBytes(data);
        return data;
    }

    private static object Try(Func<object> read)
    {
        try
        {
            return read();
        }
        catch (Exception)
        {
            return null;
        }
    }

    private void File(string name, byte[] data)
    {
        _files.Add((name, data));
        _fixtures.Bytes($"{name}.bin", data);
        _fixtures.Json($"{name}.json", Read(name, data));
    }

    /// <summary>What C# reads, in the form the Rust types have.</summary>
    private static object Read(string name, byte[] data) => name.Split('/')[0] switch
    {
        "fsb" => Try(() => Fsb(FsbFile.Read(data))),
        "fev" => new { file = Try(() => Fev(FevFile.Read(data))), bank_names = FevFile.ReadBankNames(data), strings = Try(() => SoundBanksInfo.FevStrings(data)) },
        "bank" => Bank(data),
        "wem" => Wem(data),
        "info" => Try(() => Info(SoundBanksInfo.Read(data))),
        _ => throw new ArgumentException(name),
    };

    private static object OrNone(long value) => value == -1 ? null : value;

    #endregion

    #region FSB

    private static object Fsb(FsbFile f) => new
    {
        version = f.Version,
        codec = f.Codec,
        was_encrypted = f.WasEncrypted,
        samples = f.Samples.Select((s, i) => s.Index != i ? throw new Exception("index") : new
        {
            name = s.Name,
            sample_rate = s.SampleRate,
            channels = s.Channels,
            sample_count = s.SampleCount,
            loop_start = OrNone(s.LoopStart),
            loop_end = OrNone(s.LoopEnd),
            codec = s.Codec,
            data_size = OrNone(s.DataSize),
            has_data = s.HasData,
            seconds = BitConverter.DoubleToInt64Bits(s.Seconds),
        }),
        bytes = Hash(f.Bytes),
    };

    private static uint Hash(IEnumerable<byte> data) => data.Aggregate(2166136261u, (h, b) => (h ^ b) * 16777619);

    private sealed class Fsb5Sample
    {
        public int Rate = 8, Channels = 1, Offset, Count = 1000;
        public string Name = "";
        public List<(int Type, byte[] Data)> Extra = [];
    }

    private static byte[] Fsb5(int version, int codec, bool names, params Fsb5Sample[] samples)
    {
        var headers = new Data();
        foreach (var s in samples)
        {
            headers.L((s.Extra.Count > 0 ? 1L : 0) | (long)s.Rate << 1 | (long)s.Channels << 5 | (long)s.Offset << 7 | (long)s.Count << 34);
            for (int i = 0; i < s.Extra.Count; i++)
                headers.U((i + 1 < s.Extra.Count ? 1u : 0) | (uint)s.Extra[i].Data.Length << 1 | (uint)s.Extra[i].Type << 25).D(s.Extra[i].Data);
        }
        var table = new Data();
        int at = samples.Length * 4;
        foreach (var s in samples)
        {
            table.I(at);
            at += s.Name.Length + 1;
        }
        foreach (var s in samples)
            table.T(s.Name).B(0);

        var d = new Data().T("FSB5").I(version, samples.Length, headers.Length, names ? table.Length : 0, 0x4000, codec).Zeros(version == 0 ? 36 : 32);
        d.D(headers.Bytes);
        if (names)
            d.D(table.Bytes);
        return d.Zeros(24).Bytes;
    }

    private static byte[] Encrypt(byte[] data, string key) =>
        data.Select((b, i) => (byte)(Convert.ToByte(new string(Convert.ToString((byte)(b ^ key[i % key.Length]), 2).PadLeft(8, '0').Reverse().ToArray()), 2))).ToArray();

    private void FsbFiles()
    {
        var samples = Enumerable.Range(0, 16).Select(i => new Fsb5Sample
        {
            Rate = i, Channels = i % 4, Offset = i * 0x20, Count = i == 5 ? 0 : _random.Next(1, 0x3FFFFFFF), Name = i == 3 ? "" : $"c1070{i:D5}{(i % 2 == 0 ? ".wav" : "b")}",
        }).ToArray();
        samples[7].Offset = samples[8].Offset;
        samples[9].Offset = 0x1F0;
        File("fsb/5_full", Fsb5(1, 15, true, samples));
        File("fsb/5_version_0", Fsb5(0, 15, true, samples[..3]));
        File("fsb/5_no_names", Fsb5(1, 11, false, samples[..4]));
        File("fsb/5_empty", Fsb5(1, 2, true));
        for (int codec = -1; codec < 20; codec++)
            File($"fsb/5_codec_{codec}", Fsb5(1, codec, true, samples[..1]));

        samples[0].Extra = [(1, [6]), (2, new Data().I(12345).Bytes), (3, new Data().I(100, 900).Bytes)];
        samples[1].Extra = [(3, new Data().I(77).Bytes), (11, Junk(30)), (7, [])];
        samples[2].Extra = [(11, Junk(5))];
        samples[4].Extra = [(3, new Data().U(0xFFFFFFFE, 0xFFFFFFFD).Bytes), (1, [255]), (2, new Data().I(-5).Bytes)];
        File("fsb/5_extra", Fsb5(1, 15, true, samples[..6]));
        samples[1].Name = "caf\u00E9 \u0001";
        File("fsb/5_encrypted_ds3", Encrypt(Fsb5(1, 15, true, samples[..6]), "FDPrVuT4fAFvdHJYAgyMzRF4EcBAnKg"));
        File("fsb/5_encrypted_sdt", Encrypt(Fsb5(1, 15, true, samples[..6]), "G0KTrWjS9syqF7vVD6RaVXlFD91gMgkC"));

        Data Sample4(int size, string name, uint mode, int start, int end) => new Data().S(size).T(name.PadRight(30, '\0'))
            .I(_random.Next(100000), _random.Next(100000), start, end).U(mode).I(22050).S(255, 128, 128, name.Length % 3 + 1).Zeros(size - 0x40);
        Data Header4(int count, int mode) => new Data().T("FSB4").I(count, 0x500, 0x1000, 0x40000, mode).Zeros(24);

        uint[] modes = [0x200, 0x400000, 0x1000000, 0x2000000, 0x10, 0x20, 0x200 | 0x10, 0x3000000, 0x400010];
        var full = Header4(modes.Length, 0x20);
        for (int i = 0; i < modes.Length; i++)
            full.D(Sample4(i % 2 == 0 ? 0x50 : 0x68, $"s{i:D9}", modes[i], i % 3, i % 4 * 100).Bytes);
        File("fsb/4_full", full.Zeros(16).Bytes);
        // Several codecs in one: which of them counts
        var flags = Header4(6, 0);
        foreach (uint mode in new uint[] { 0x400200, 0x1400000, 0x3000000, 0x2000010, 0x1000010, 0x2000200 })
            flags.D(Sample4(0x50, "a", mode, 0, 0).Bytes);
        File("fsb/4_flags", flags.Zeros(16).Bytes);
        File("fsb/4_names", Header4(4, 0).D(Sample4(0x50, new string('x', 30), 0x200, 0, 0).Bytes).D(Sample4(0x50, "a\0b", 0x200, 0, 5).Bytes)
            .D(Sample4(0x50, "", 0x200, 5, 0).Bytes).D(Sample4(0x50, "\u00E9.wav", 0x200, 0, 0).Bytes).Zeros(16).Bytes);
        File("fsb/4_basic", Header4(4, 2).D(Sample4(0x50, "v001000000.wav", 0x200, 0, 99).Bytes).I(500, 200, 0, 300, 700, 400).Zeros(8).Bytes);
        File("fsb/4_basic_one", Header4(1, 0x22).D(Sample4(0x50, "one", 0x10, 0, 0).Bytes).Bytes);
        File("fsb/4_empty", Header4(0, 0).Bytes);
        File("fsb/4_encrypted", Encrypt(full.Bytes, "FDPrVuT4fAFvdHJYAgyMzRF4EcBAnKg"));
        // Every value is tried in these (Changed)
        samples[0].Extra = [(1, [6]), (2, new Data().I(12345).Bytes)];
        File("fsb/5_small", Fsb5(1, 15, true, samples[..2]));
        File("fsb/4_small", Header4(2, 0).D(Sample4(0x50, "a", 0x200, 1, 2).Bytes).D(Sample4(0x44, "b", 0x10, 0, 0).Bytes).Bytes);
        File("fsb/none", new Data().T("FSB3").Zeros(100).Bytes);
        File("fsb/short", new Data().T("FSB").Bytes);
        File("fsb/nothing", []);
    }

    #endregion

    #region FEV

    private static object Fev(FevFile f) => new
    {
        strings = f.Strings,
        sound_defs = f.SoundDefs.Select((s, i) => s.Index != i ? throw new Exception("index") : new
        {
            name = s.Name,
            property_index = s.PropertyIndex,
            waveforms = s.Waveforms.Select(w => new
            {
                weight = w.Weight,
                path = w.Path,
                bank = w.Bank,
                bank_name = w.BankName,
                index = w.Index,
                length_ms = w.LengthMs,
                file_stem = w.FileStem,
            }),
        }),
        events = f.Events.Select(e => e.FirstDefIndex != (e.DefIndices.Count > 0 ? e.DefIndices[0] : -1) ? throw new Exception("first") : new
        {
            name = e.Name,
            offset = e.Offset,
            layer_count = e.LayerCount,
            first_layer_instances = e.FirstLayerInstances,
            def_indices = e.DefIndices,
            layers_found = e.LayersFound,
            partial = e.Partial,
            complete = e.Complete,
        }),
        // Where a table ends in the middle of a number, C# has the text of .NET's exception
        error = f.Error?.StartsWith("Sound definitions") == true ? "Sound definitions: table not found" : f.Error,
        legacy = f.Legacy,
        bank_names = f.BankNames,
        events_for_bank = f.BankNames.Append("FRPG_C1070").Append("other").Select(b => f.EventsForBank(b).Select(e => e.Offset)),
    };

    private static byte[] StringTable(params string[] strings)
    {
        var d = new Data().I(strings.Length);
        int at = 0;
        foreach (var s in strings)
        {
            d.I(at);
            at += s.Length + 1;
        }
        foreach (var s in strings)
            d.T(s).B(0);
        return d.Bytes;
    }

    /// <summary>A layer with its first sound instance.</summary>
    private static byte[] Layer(int def, float volume = 1, int instances = 1, int flags = 2, int priority = -1, int envelopes = 0, uint start = 0) =>
        new Data().S(flags, priority, 0, instances, envelopes, def).U(start).F(volume).Bytes;

    /// <summary>A bank of a project. In RIFF, a number follows each hash.</summary>
    private byte[] BankEntry(string name, uint mode = 0x200, int hashes = 1, bool riff = true)
    {
        var d = new Data().U(mode).I(10);
        for (int i = 0; i < hashes; i++)
        {
            d.D(Junk(4)).I(-1);
            if (riff || i + 1 < hashes)
                d.I(0);
        }
        return d.Inline(name).Bytes;
    }

    private sealed record Def(int Name, (string Path, int Bank, int Index)[] Waveforms, string LegacyName = null);

    private byte[] Defs(params Def[] defs)
    {
        var d = new Data().I(defs.Length);
        for (int i = 0; i < defs.Length; i++)
        {
            d.I(defs[i].Name, i % 3, defs[i].Waveforms.Length);
            foreach (var (path, bank, index) in defs[i].Waveforms)
                d.I(0, i == 1 ? 2000 : 100).Inline(path).I(bank, index, _random.Next(20000));
        }
        return d.Bytes;
    }

    private byte[] LegacyDefs(string[] banks, params Def[] defs)
    {
        var d = new Data().I(defs.Length);
        for (int i = 0; i < defs.Length; i++)
        {
            d.Inline(defs[i].LegacyName).I(i % 3, defs[i].Waveforms.Length);
            foreach (var (path, bank, index) in defs[i].Waveforms)
                d.I(0, 100).Inline(path).Inline(banks[bank]).I(index, _random.Next(20000));
        }
        return d.Bytes;
    }

    private byte[] Event(int name, int layers, params byte[][] parts)
    {
        var d = new Data().I(8, name).D(Junk(16)).Zeros(0x90).I(layers);
        foreach (var part in parts)
            d.D(part);
        return d.Bytes;
    }

    private byte[] LegacyEvent(string name, int layers, params byte[][] parts)
    {
        var d = new Data().I(8).Inline(name).D(Junk(16)).Zeros(0x84).I(layers);
        foreach (var part in parts)
            d.D(part);
        return d.Bytes;
    }

    private static byte[] Envelope(int points)
    {
        var d = new Data().S(4, 0, points, 0);
        for (int i = 0; i < points; i++)
            d.F(i * 0.25f, 0.5f).I(1);
        return d.Bytes;
    }

    private static byte[] Riff(string type, params (string Id, byte[] Data)[] chunks)
    {
        var d = new Data().T(type);
        foreach (var (id, data) in chunks)
        {
            d.Chunk(id, data);
            if (data.Length % 2 != 0)
                d.B(0);
        }
        return new Data().Chunk("RIFF", d.Bytes).Bytes;
    }

    private static byte[] Concat(params byte[][] parts) => parts.SelectMany(p => p).ToArray();

    private void FevFiles()
    {
        string[] strings = ["master", "c107000000", "c107000001", "s1000000000", "c10700000", "C107000002", "/c1070/c107000000", "/c1070/other", "v107000003\n", "x99999999999", "caf\u00E9", "",
            "a123456789"];
        Def[] defs =
        [
            new(6, [("N:\\FRPG\\data\\Sound\\c1070\\c107000000.wav", 0, 0), ("c1070/c107000000b.wav", 1, 7)]),
            new(7, [("plain", 0, 3)]),
            new(6, []),
            new(7, [("a.b\\c.d.wav", 9, 1), ("..", -1, 2), ("dir.x/", 2, 4)]),
        ];
        var banks = Concat(BankEntry("frpg_c1070"), BankEntry("frpg-c1080", 0x80), BankEntry("sprj_c1020_eng", 0x100, 6));
        var start = new Data().I(1, 2, 3).D(banks).D(Junk(7)).D(Defs(defs));
        byte[][] events =
        [
            Event(1, 1, Layer(0)),
            Event(2, 3, Layer(1, 0.99f, envelopes: 2), Envelope(3), Envelope(2), Layer(0, instances: 2), Envelope(1), Layer(1), Layer(3), new byte[8]),
            Event(3, 2, Layer(3, 0), Envelope(5), Layer(2, 0.99f), new byte[24]),
            Event(4, 1, Layer(0)),
            Event(5, 1, Layer(0)),
            Event(8, 1, Layer(2, instances: 256, flags: 0x1F, priority: 256, envelopes: 64)),
            Event(12, 0, Layer(0)),
            Event(1, 65, Layer(0)),
            Event(1, 64, Layer(0, 1.01f)),
            Event(2, 1, Layer(0, -0.01f)),
            Event(2, 1, Layer(0, float.NaN)),
            Event(2, 1, Layer(0, flags: 0x20)),
            Event(2, 1, Layer(0, priority: -2)),
            Event(2, 1, Layer(0, priority: 257)),
            Event(2, 1, Layer(0, instances: 0)),
            Event(2, 1, Layer(0, instances: 257)),
            Event(2, 1, Layer(0, envelopes: 65)),
            Event(2, 1, Layer(4)),
            Event(2, 1, Layer(0, start: 1)),
            Event(2, 1, Layer(0, -0.0f)),
            Event(9, 2, Layer(1), Layer(1)),
            Event(2, 2, Layer(1), Layer(2)),
        ];
        var lgcy = Concat([start.Bytes, .. events]);
        var strr = StringTable(strings);
        File("fev/riff_full", Riff("FEV ", ("FMT ", [0, 0, 0x45, 0]), ("LIST", Concat(new Data().T("PROJ").Bytes, new Data().Chunk("LGCY", lgcy).Bytes)),
            ("odd ", Junk(3)), ("STRR", strr)));
        File("fev/riff_flat", Riff("FEV ", ("STRR", strr), ("LGCY", lgcy[..^30]), ("tail", [])));
        File("fev/riff_nested", Riff("FEV ", ("STRR", StringTable("wrong")), ("LIST", Concat(new Data().T("PROJ").Bytes,
            new Data().Chunk("LIST", Concat(new Data().T("abcd").Bytes, new Data().Chunk("STRR", strr).Bytes, new Data().T("bad ").I(9999).Bytes)).Bytes)),
            ("LIST", [1, 2]), ("LGCY", lgcy)));
        File("fev/riff_no_strings", Riff("FEV ", ("LGCY", lgcy)));
        File("fev/riff_no_events", Riff("FEV ", ("STRR", strr), ("LIST", new Data().T("PROJ").Bytes)));
        File("fev/riff_no_table", Riff("FEV ", ("STRR", strr), ("LGCY", Concat(banks, Event(1, 1, Layer(0))))));
        File("fev/riff_empty_strings", Riff("FEV ", ("STRR", StringTable()), ("LGCY", lgcy)));
        File("fev/riff_other", Riff("WAVE", ("STRR", strr), ("LGCY", lgcy)));
        // The first definition must have a waveform, and a table that breaks off isn't the one
        File("fev/riff_false_tables", Riff("FEV ", ("STRR", strr), ("LGCY", Concat(banks, Defs(defs)[..^9], Junk(3), Defs(defs[2], defs[0], defs[1]), new byte[40], Defs(defs[1], defs[0]), Event(1, 1, Layer(1))))));
        // Every value is tried in these two (Changed), and each length of LGCY
        File("fev/small", Riff("FEV ", ("STRR", StringTable("c107000000", "a", "/c1070/c107000000")), ("LGCY", Concat(BankEntry("ab"),
            Defs(new(0, [("a", 0, 0), ("", 0, 1)]), new(1, [("b.wav", 0, 0)])), Event(0, 2, Layer(0), Layer(1)), Event(0, 1, Layer(1))))));
        File("fev/lgcy_first", Riff("FEV ", ("LGCY", Concat(BankEntry("ab"), Defs(new Def(0, [("a", 0, 0)])))), ("STRR", StringTable("a", "b", "c", "d"))));
        foreach (int length in new[] { 1024, 1025 })
        {
            string path = new('~', length - 1);
            File($"fev/first_path_{length}", Riff("FEV ", ("STRR", strr), ("LGCY", Defs(new Def(0, [(path, 0, 0)])))));
            File($"fev/later_path_{length}", Riff("FEV ", ("STRR", strr), ("LGCY", Defs(new Def(0, [("a", 0, 0), (path, 0, 0)])))));
        }
        // How far the list of banks is searched for on its own
        foreach (int place in new[] { 0x3FFC, 0x3FFD })
            File($"fev/lgcy_at_{place:X}", Riff("FEV ", ("junk", new byte[place - 20]), ("LGCY", BankEntry("ab"))));
        File("fev/riff_waveform_type", Riff("FEV ", ("STRR", strr), ("LGCY", Concat(new Data().I(1, 7, 0, 2, 0, 100).Inline("a").I(0, 0, 0).I(1, 100).Inline("b").I(0, 0, 0).Bytes, new byte[4], Defs(defs[1])))));
        File("fev/riff_empty_path_first", Riff("FEV ", ("STRR", strr), ("LGCY", Concat(Defs(new Def(6, [("", 0, 0)])), new byte[4], Defs(defs[1])))));
        // The second layer isn't found, and that of the next event isn't it
        File("fev/riff_next_event", Riff("FEV ", ("STRR", strr), ("LGCY", Concat(banks, Defs(defs), Event(1, 2, Layer(0), new byte[8]), Event(2, 1, Layer(1)), new byte[24]))));

        string[] names = ["frpg_c1070", "frpg_main"];
        Def[] legacyDefs =
        [
            new(0, [("N:\\FRPG\\c107000000.wav", 0, 0), ("c1070/x.wav", 1, 7)], "/c1070/c107000000"),
            new(0, [("plain", 1, 3)], "/b"),
            new(0, [], "/c"),
        ];
        var legacyBanks = Concat(BankEntry("frpg_c1070", riff: false), BankEntry("frpg_main", 0x10, riff: false), BankEntry("frpg_x", 0x10000, 3, false));
        byte[][] legacyEvents =
        [
            LegacyEvent("c107000000", 1, Layer(0)),
            LegacyEvent("other_name", 2, Layer(1, 0.5f), Envelope(2), Layer(0)),
            LegacyEvent("no_layer", 0, Layer(1)),
            LegacyEvent("s123456789", 0, Layer(1)),
            LegacyEvent("folder/name", 1, Layer(1)),
            LegacyEvent("c1070000001", 3, Layer(2, instances: 3), new byte[6]),
            LegacyEvent("x", 1, Layer(3)),
            LegacyEvent("y", 1, Layer(2)),
            LegacyEvent("", 1, Layer(0)),
        ];
        Data Legacy() => new Data().T("FEV1").I(0x3D0000);
        File("fev/legacy_full", Legacy().I(5, 6).D(legacyBanks).D(Junk(5)).D(LegacyDefs(names, legacyDefs)).D(Concat(legacyEvents)).Bytes);
        File("fev/legacy_events_first", Legacy().D(Concat(legacyEvents)).D(legacyBanks).D(LegacyDefs(names, legacyDefs[2], legacyDefs[1])).Bytes);
        File("fev/legacy_no_table", Legacy().D(legacyBanks).D(Concat(legacyEvents)).Bytes);
        File("fev/legacy_far_banks", Legacy().Zeros(0x3E9).D(legacyBanks).D(LegacyDefs(names, legacyDefs)).Bytes);
        File("fev/legacy_last_place_for_banks", Legacy().Zeros(0x3E8).D(legacyBanks).D(LegacyDefs(names, legacyDefs)).Bytes);
        File("fev/legacy_false_tables", Legacy().D(LegacyDefs(names, legacyDefs)[..^2]).I(1, 1, 1).D(LegacyDefs(names, new Def(0, [], "no slash"))).D(LegacyDefs(names, legacyDefs[1])).Zeros(30).Bytes);
        var many = Enumerable.Range(0, 40).Select(i => BankEntry($"bank_{i}", riff: false, hashes: i % 33 + 1)).ToArray();
        File("fev/legacy_many_banks", Legacy().D(Concat(many)).Bytes);
        File("fev/legacy_bad_banks", Legacy().D(BankEntry("frpg", 0x300, riff: false)).D(BankEntry("frpg", 0x8, riff: false)).D(BankEntry("frpg", 0x20000, riff: false))
            .D(BankEntry("a", riff: false)).D(BankEntry("a b", riff: false)).D(BankEntry("good", riff: false)).D(BankEntry("b\u00E9", riff: false)).D(BankEntry("after", riff: false)).Bytes);
        File("fev/legacy_empty", Legacy().Bytes);
        File("fev/legacy_small", Legacy().D(BankEntry("ab", riff: false)).D(LegacyDefs(["ab"], new Def(0, [("a", 0, 0), ("b", 0, 1)], "/a"), new Def(0, [], "b")))
            .D(LegacyEvent("c107000000", 2, Layer(0), Layer(1))).D(LegacyEvent("e", 1, Layer(1))).Bytes);
        File("fev/legacy_bank_last", Legacy().D(BankEntry("abc", riff: false)).Bytes);
        // A table needs 32 bytes, and 4 after the first definition if that has no waveforms
        foreach (int more in new[] { 13, 14 })
            File($"fev/legacy_last_table_{more}", Legacy().D(LegacyDefs([], new Def(0, [], "/"))).Zeros(more).Bytes);
        foreach (int more in new[] { 3, 4 })
            File($"fev/legacy_last_definition_{more}", Legacy().D(LegacyDefs([], new Def(0, [], "/a_long_name"))).Zeros(more).Bytes);
        foreach (int length in new[] { 1024, 1025 })
            File($"fev/legacy_name_{length}", Legacy().D(LegacyDefs([], new Def(0, [], "/".PadRight(length - 1, 'a')))).Zeros(4).Bytes);
        // What is before the layers of an event isn't another one
        File("fev/legacy_event_in_an_event", Legacy().D(LegacyDefs(names, legacyDefs)).I(8).Inline("c107000000").Zeros(40).I(8).Inline("c107000009").Zeros(0x94 - 59).I(1).D(Layer(0)).Zeros(200).Bytes);
        File("fev/nothing", []);
        File("fev/other", new Data().T("RIFF").I(4).T("WAVE").Bytes);
    }

    #endregion

    #region Wwise banks

    private static readonly uint[] MediaIds = [100, 200, 300, 400, 500, 600];

    private static object Bank(byte[] data) => new
    {
        file = Try(() => Bank(WwiseBank.Read(data), data)),
        hirc = Try(() =>
        {
            var bank = WwiseBank.Read(data);
            return bank.HircBody < 0 ? "none" : Hirc(WwiseHirc.Read(data, bank.HircBody, bank.Version));
        }),
        written = Replacements.Select(r => Try(() =>
        {
            var w = WwiseBankWriter.Write(data, r);
            return new { size = w.Bytes.Length, hash = Hash(w.Bytes), media_replaced = w.MediaReplaced, prefixes_replaced = w.PrefixesReplaced, sources_patched = w.SourcesPatched, changed = w.Changed };
        })),
    };

    private static object Bank(WwiseBank b, byte[] data) => new
    {
        version = b.Version,
        bank_id = b.BankId,
        in_bank_media = b.InBankMedia.Select(m => new { id = m.Id, offset = m.Offset, size = m.Size, data = Try(() => Hash(data.AsSpan(m.Offset, m.Size).ToArray())) }),
        sounds = b.Sounds.Select(s => new
        {
            id = s.Id,
            plugin_id = s.PluginId,
            stream_type = s.StreamType,
            source_id = s.SourceId,
            in_memory_size = s.InMemorySize,
            is_streamed = s.IsStreamed,
            is_generated = s.IsGenerated,
            plugin_name = WwiseBank.PluginName(s.PluginId),
        }),
        event_ids = b.EventIds,
        bank_names = b.BankNames.OrderBy(n => n.Key).ToDictionary(n => n.Key.ToString(), n => n.Value),
        hirc_body = OrNone(b.HircBody),
    };

    private static object Hirc(WwiseHirc h) => new
    {
        version = h.Version,
        nodes = h.Nodes.ToDictionary(n => n.Key.ToString(), n => new
        {
            kind = n.Value.Type switch
            {
                2 => "Sound", 5 => "RanSeq", 6 => "Switch", 7 => "ActorMixer", 9 => "Layer", 10 => "MusicSegment", 11 => "MusicTrack", 12 => "MusicSwitch", 13 => "MusicRanSeq",
                _ => throw new Exception("type"),
            },
            parent_id = n.Value.ParentRead ? n.Value.ParentId : throw new Exception("parent"),
            source_ids = n.Value.SourceIds,
            children = n.Value.Children.Select(c => c.Id),
        }),
        actions = h.Actions.ToDictionary(a => a.Key.ToString(), a => new { action_type = a.Value.ActionType, target_id = a.Value.TargetId, is_play = a.Value.IsPlay, is_stop = a.Value.IsStop }),
        events = h.Events.Select(e => new { id = e.Id, action_ids = e.ActionIds, media = h.EventMedia(e) }),
        parse_errors = h.ParseErrors,
    };

    private static byte[] NewWem(int size) => Enumerable.Range(0, size).Select(i => (byte)(i * 7 + 1)).ToArray();

    /// <summary>The tests replace the same (tests/common/mod.rs).</summary>
    private static readonly Dictionary<uint, WwiseMediaReplacement>[] Replacements =
    [
        [],
        new() { [100] = new() { Wem = NewWem(37), PluginId = 0x00010001 } },
        new()
        {
            [200] = new() { Wem = NewWem(500), PluginId = 0x00040001, OldStreamedSize = 1000 },
            [300] = new() { Wem = NewWem(5), PluginId = 0x00140001 },
            [400] = new() { Wem = NewWem(90), PluginId = 0x00020001, OldStreamedSize = 10 },
            [999] = new() { Wem = NewWem(3), PluginId = 7 },
        },
        MediaIds.ToDictionary(id => id, id => new WwiseMediaReplacement { Wem = NewWem((int)id / 4), PluginId = id, OldStreamedSize = (int)id % 300 }),
    ];

    private static byte[] Object(int type, uint id, byte[] rest) => new Data().B(type).I(rest.Length + 4).U(id).D(rest).Bytes;

    private static byte[] Source(uint media, int stream = 0, uint plugin = 0x00040001, int size = 64, byte[] parameters = null)
    {
        var d = new Data().U(plugin).B(stream).U(media).I(size).B(0);
        if ((plugin & 0xF) == 2)
            d.I(parameters?.Length ?? 0).D(parameters ?? []);
        return d.Bytes;
    }

    private byte[] Base(uint version, uint parent, int effects = 0, int metadata = 0)
    {
        var d = new Data().B(0, effects);
        if (version <= 136)
        {
            if (effects > 0)
                d.B(0).D(Junk(effects * 7));
            d.B(0);
        }
        else
            d.D(Junk(effects * 7)).B(0, metadata).D(Junk(metadata * 6));
        return d.U(77, parent).Bytes;
    }

    private static byte[] Hirc(params byte[][] objects) => new Data().I(objects.Length).D(Concat(objects)).Bytes;

    private static byte[] Action(uint id, int type, uint target) => Object(3, id, new Data().S(type).U(target).B(0, 0, 0).Bytes);

    private static byte[] BankEvent(uint id, uint version, params uint[] actions)
    {
        var d = new Data();
        if (version <= 122)
            d.I(actions.Length);
        else if (actions.Length < 0x80)
            d.B(actions.Length);
        else
            d.B(actions.Length >> 7 | 0x80, actions.Length & 0x7F);
        return Object(4, id, d.U(actions).Bytes);
    }

    private byte[] Track(uint id, byte[] after, int clips, int[] automations, params byte[][] sources)
    {
        var d = new Data().B(0).I(sources.Length).D(Concat(sources)).I(clips).D(Junk(clips * 44));
        if (clips > 0)
            d.I(1);
        d.I(automations.Length);
        foreach (var points in automations)
            d.I(0, 1, points).D(Junk(points * 12));
        return Object(11, id, d.D(after).Bytes);
    }

    private byte[] Objects(uint version) => Hirc(
        Object(1, 1, Junk(9)),
        Object(2, 10, Concat(Source(100), Base(version, 20, 1), Junk(20))),
        Object(2, 11, Concat(Source(200, 1), Base(version, 20, 2, 3))),
        Object(2, 12, Concat(Source(300, 2, size: 2048), Base(version, 21))),
        Object(2, 13, Concat(Source(400), Base(version, 21))),
        Object(2, 14, Concat(Source(0, plugin: 0x00650002, parameters: Junk(6)), Base(version, 21))),
        Object(2, 15, Concat(Source(700, 1, size: 4000), Base(version, 0))),
        Object(2, 16, Concat(Source(100, 0, 0x00130001), Base(version, 9999))),
        Object(5, 20, Concat(Base(version, 22), Junk(40))),
        Object(6, 21, Base(version, 22, 4, 1)),
        Object(7, 22, Base(version, 23)),
        Object(9, 23, Base(version, 0)),
        Object(10, 30, Concat([1], Base(version, 32))),
        Object(12, 31, Concat([1], Base(version, 0))),
        Object(13, 32, Concat([1], Base(version, 31))),
        Track(33, Base(version, 30, 1, 1), 3, [0, 5], Source(500), Source(600, 1), Source(100), Source(0, plugin: 0x00660002, parameters: Junk(3))),
        Track(34, Base(version, 30), 0, []),
        Track(35, Base(version, 0), 1, [], Source(300, 0)),
        // Parents of each other, and of themselves
        Object(7, 40, Base(version, 41)),
        Object(7, 41, Base(version, 40)),
        Object(2, 42, Concat(Source(200), Base(version, 40))),
        Object(5, 43, Base(version, 43)),
        // Again, in the place of the first
        Object(2, 13, Concat(Source(500), Base(version, 22))),
        // Too short
        Object(5, 50, [0, 0]),
        Object(2, 51, Source(100)),
        Object(4, 52, [3, 1, 0, 0, 0]),
        Action(60, 0x0403, 20),
        Action(61, 0x0403, 23),
        Action(62, 0x0102, 20),
        Action(63, 0x0C02, 20),
        Action(64, 0x04FF, 31),
        Action(65, 0x0403, 12345),
        Action(66, 0x0403, 41),
        Action(67, 0x0403, 43),
        BankEvent(70, version, 60, 62),
        BankEvent(71, version, 61, 64, 60),
        BankEvent(72, version),
        BankEvent(73, version, 65, 66, 67, 5555),
        BankEvent(74, version, Enumerable.Repeat(63u, 200).Append(60u).ToArray()));

    private byte[] WwiseFile(uint version, byte[] hirc, int[] mediaSizes, int alignment = 16, byte[] tail = null)
    {
        var index = new Data();
        var data = new Data();
        for (int i = 0; i < mediaSizes.Length; i++)
        {
            data.Zeros((alignment - data.Length % alignment) % alignment);
            index.U(MediaIds[i % MediaIds.Length]).I(data.Length, mediaSizes[i]);
            data.D(Junk(mediaSizes[i]));
        }
        var d = new Data().Chunk("BKHD", new Data().U(version, 0xC0FFEE00 + version).D(Junk(16)).Bytes);
        if (mediaSizes.Length > 0)
            d.Chunk("DIDX", index.Bytes).Chunk("DATA", data.Bytes);
        if (hirc != null)
            d.Chunk("HIRC", hirc);
        return d.D(tail ?? []).Bytes;
    }

    private void BankFiles()
    {
        File("bank/135", WwiseFile(135, Objects(135), [64, 100, 33, 0, 16, 7], tail: new byte[20]));
        File("bank/150", WwiseFile(150, Objects(150), [64, 100, 33, 0, 16, 7]));
        File("bank/120", WwiseFile(120, Objects(120), [50]));
        File("bank/other_alignment", WwiseFile(135, Objects(135), [10, 20, 30], 4, [1, 2, 3]));
        File("bank/no_media", WwiseFile(135, Objects(135), []));
        File("bank/no_objects", WwiseFile(135, null, [10, 300, 7, 9]));
        File("bank/repeated_media", WwiseFile(135, Hirc(Object(2, 1, Concat(Source(100, 1, size: 9), Base(135, 0))), Object(2, 2, Concat(Source(100, 0), Base(135, 0)))), [9, 9, 9, 9, 9, 9, 5]));

        var names = new Data().I(1, 3).U(5).B(4).T("Init").U(6).B(0).U(5).B(7).T("caf\u00E9_\0b").Bytes;
        File("bank/chunks", new Data().Chunk("ENVS", Junk(6)).Chunk("STID", names).Chunk("BKHD", new Data().U(135, 1).Bytes).Chunk("INIT", []).Chunk("PLAT", Junk(3)).Bytes);
        File("bank/index_only", new Data().Chunk("BKHD", new Data().U(135, 1).Bytes).Chunk("DIDX", new Data().U(100).I(0, 5).Bytes).Bytes);
        File("bank/data_first", new Data().Chunk("DATA", Junk(40)).Chunk("DIDX", new Data().U(100).I(0, 5).U(200).I(8, 32).Bytes).Bytes);
        File("bank/media_outside", new Data().Chunk("DIDX", new Data().U(100).I(0, 5000).U(200).I(-4, 4).U(300).I(4, -4).Bytes).Chunk("DATA", Junk(40)).Bytes);
        File("bank/media_before", new Data().Chunk("DIDX", new Data().U(100).I(-4, 4).Bytes).Chunk("DATA", Junk(40)).Bytes);
        File("bank/deep", WwiseFile(135, Hirc([.. Enumerable.Range(1, 70).Select(i => Object(2, (uint)i, Concat(Source((uint)i + 1000), Base(135, (uint)i - 1)))),
            Action(500, 0x0403, 1), Action(501, 0x0403, 7), BankEvent(600, 135, 500), BankEvent(601, 135, 501)]), []));
        File("bank/two_hirc", new Data().Chunk("BKHD", new Data().U(135, 1).Bytes).Chunk("HIRC", Hirc(Object(2, 1, Concat(Source(100), Base(135, 0)))))
            .Chunk("HIRC", Hirc(Object(2, 2, Concat(Source(200), Base(135, 0))), BankEvent(3, 135))).Bytes);
        File("bank/chunk_too_long", new Data().Chunk("BKHD", new Data().U(135, 1).Bytes).T("DATA").I(5).B(1, 2).Bytes);
        File("bank/chunk_negative", new Data().Chunk("BKHD", new Data().U(135, 1).Bytes).T("DATA").I(-1).Zeros(9).Bytes);
        File("bank/zeros", new byte[40]);

        // The last versions with one form of a field and the first with the next
        foreach (uint version in new uint[] { 122, 123, 136, 137 })
            File($"bank/{version}", WwiseFile(version, Objects(version), [20]));
        // As long as the streamed file that is replaced, or a byte shorter
        File("bank/streamed_sizes", WwiseFile(135, null, [100, 200, 10, 10, 199, 3]));
        File("bank/empty_last", WwiseFile(135, null, [5, 0]));
        File("bank/many_media", WwiseFile(135, null, Enumerable.Repeat(3, 120).ToArray()));
        File("bank/two_of_each", new Data().Chunk("BKHD", new Data().U(135, 1).Bytes).Chunk("DATA", Junk(40)).Chunk("DIDX", new Data().U(100).I(0, 5).U(200).I(8, 20).Bytes)
            .Chunk("DATA", Junk(60)).Chunk("DIDX", new Data().U(300).I(4, 10).Bytes).Bytes);
        File("bank/long_name", new Data().Chunk("STID", new Data().I(1, 2).U(8).B(200).T(new string('n', 200)).U(9).B(1).T("x").Bytes).Bytes);

        File("bank/many_places", WwiseFile(135, Hirc(Track(1, Base(135, 0), 0, new int[30], Enumerable.Repeat(Source(100), 1002).ToArray())), []));
        // What follows the only wem of a track isn't another one of it
        File("bank/track_count", WwiseFile(135, Hirc(Object(11, 1, new Data().B(0).I(1).D(Source(100)).D(Source(200)).D(Source(300)).Bytes)), [9, 9, 9]));
        // Just long enough for what they say they have, or not
        byte[] place = new Data().U(0x00040001).B(0).U(100).I(64).Bytes, places = new Data().B(0).I(2).D(place).D(place).D(place).Bytes;
        File("bank/shortest_objects", WwiseFile(135, Hirc(Object(2, 1, place), Object(2, 2, place[..12]), Object(11, 3, places[..18]), Object(11, 4, places[..19]), Object(11, 5, places[..5]),
            Object(11, 6, places[..4])), []));
        File("bank/object_after_chunk", new Data().Chunk("BKHD", new Data().U(135, 1).Bytes).Chunk("HIRC", new Data().I(1).B(2).I(17).Bytes)
            .Chunk("JUNK", new Data().B(0).U(100).I(64).D(Junk(9)).Bytes).Bytes);
        File("bank/object_start_after_chunk", new Data().Chunk("BKHD", new Data().U(135, 1).Bytes).Chunk("HIRC", new Data().I(1).B(2, 17, 0, 0).Bytes)
            .Chunk("\0UNK", new Data().B(0, 0).U(100).I(64).D(Junk(9)).Bytes).Bytes);
        File("bank/negative_size", WwiseFile(135, Hirc(Object(2, 1, Concat(Source(100, 1, size: -5), Base(135, 0))), Object(2, 2, Concat(Source(100, 0, size: -5), Base(135, 0)))), []));
        // Counts and sizes that only fit in 32 bits because they wrap, and ones that lead back
        File("bank/wrapping_counts", WwiseFile(135, Hirc(
            Object(11, 1, new Data().B(0).I(0, 0x40000000, 1, 0).D(Base(135, 7)).Bytes),
            Object(11, 2, new Data().B(0).I(0, 0, 2, 0, 0, 0x40000000, 0, 0, 0).D(Base(135, 7)).Bytes),
            Object(2, 3, new Data().U(0x00650002).B(0).U(8).I(0).B(0).I(-9).B(1, 0, 0).Bytes),
            Object(2, 4, Concat(Source(9, plugin: 0x00120032, parameters: Junk(3)), Base(135, 7))),
            Object(4, 5, new Data().B(0x80, 0x80, 0x80, 0x80, 0x02).U(1, 2).Bytes),
            Object(4, 6, new Data().B(0x80, 0x80, 0x80, 0x80, 0x82).U(1, 2).Bytes)), []));
        // A node with the ID that means no parent
        File("bank/node_zero", WwiseFile(135, Hirc(Object(5, 0, Base(135, 0)), Object(2, 1, Concat(Source(100), Base(135, 0))), Action(2, 0x0403, 0), BankEvent(3, 135, 2)), [9]));
        // The ID of a replaced wem in the place where a sound would have it, but after its end
        File("bank/sound_before_id", WwiseFile(135, Hirc(Object(2, 1, new Data().U(0x00040001).B(0).Bytes), new Data().B(100).I(0).Bytes, Object(5, 2, Base(135, 0))), [9]));
        File("bank/nothing", []);
    }

    #endregion

    #region WEM

    private static object Wem(byte[] data)
    {
        var h = WemHeader.Read(data);
        return new
        {
            header = h == null ? null : new
            {
                format_tag = h.FormatTag,
                channels = h.Channels,
                sample_rate = h.SampleRate,
                avg_bytes_per_sec = h.AvgBytesPerSec,
                data_size = h.DataSize,
                sample_count = OrNone(h.SampleCount),
                approx_seconds = BitConverter.DoubleToInt64Bits(h.ApproxSeconds),
                seconds = BitConverter.DoubleToInt64Bits(h.Seconds),
                seconds_exact = h.SecondsExact,
                codec = h.Codec,
            },
            plugin_id = WemWriter.PluginIdFor(data),
        };
    }

    private static byte[] BigEndian(byte[] data, params int[] sizes)
    {
        int at = 0;
        foreach (var size in sizes)
        {
            Array.Reverse(data, at, size);
            at += size;
        }
        return data;
    }

    private static byte[] Format(int tag, int size, int rate = 48000, int bytes = 24000, int samples = 96000, bool bigEndian = false)
    {
        var d = new Data().S(tag, 2).I(rate, bytes).S(0, 0, size - 18, 0).I(0x3102, samples).Zeros(64).Bytes;
        return (bigEndian ? BigEndian(d, 2, 2, 4, 4, 2, 2, 2, 2, 4, 4) : d)[..size];
    }

    private static byte[] WemFile(bool bigEndian, params (string Id, int Size, byte[] Data)[] chunks)
    {
        var d = new Data().T(bigEndian ? "RIFX" : "RIFF").I(0).T("WAVE");
        foreach (var (id, size, data) in chunks)
            d.T(id).D(bigEndian ? BigEndian(new Data().I(size).Bytes, 4) : new Data().I(size).Bytes).D(data);
        return d.Bytes;
    }

    private void WemFiles()
    {
        int[] tags = [0xFFFF, 0x3040, 0x3041, 0x3039, 0x0002, 0x8311, 0x0001, 0xFFFE, 0x0166, 0x0000, 0x00AB];
        foreach (var tag in tags)
        {
            File($"wem/{tag:X4}_le", WemFile(false, ("fmt ", 0x42, Format(tag, 0x42)), ("data", 5000, Junk(10))));
            File($"wem/{tag:X4}_be", WemFile(true, ("fmt ", 0x24, Format(tag, 0x24, bigEndian: true)), ("data", 5000, Junk(10))));
        }
        File("wem/short_format", WemFile(false, ("fmt ", 0x18, Format(0xFFFF, 0x18)), ("data", 12000, [])));
        File("wem/format_cut", WemFile(false, ("fmt ", 0x1C, Format(0xFFFF, 0x1A))));
        File("wem/format_cut_more", WemFile(false, ("fmt ", 0x1C, Format(0xFFFF, 15))));
        File("wem/format_16", WemFile(false, ("fmt ", 0x10, Format(1, 16))));
        File("wem/no_samples", WemFile(false, ("fmt ", 0x1C, Format(0xFFFF, 0x1C, samples: 0)), ("data", 12000, [])));
        File("wem/one_sample", WemFile(false, ("fmt ", 0x1C, Format(0xFFFF, 0x1C, samples: 1)), ("data", 12000, [])));
        File("wem/many_samples", WemFile(false, ("fmt ", 0x1C, Format(0xFFFF, 0x1C, samples: -2)), ("data", 12000, [])));
        File("wem/no_rate", WemFile(false, ("fmt ", 0x1C, Format(0xFFFF, 0x1C, 0, 0)), ("data", 12000, [])));
        File("wem/negative_rate", WemFile(false, ("fmt ", 0x1C, Format(0xFFFF, 0x1C, -1, -1)), ("data", 12000, [])));
        File("wem/odd_chunks", WemFile(false, ("JUNK", 3, Junk(4)), ("fmt ", 0x1C, Format(0x3040, 0x1C)), ("akd ", 1, Junk(2)), ("data", 7, [])));
        File("wem/no_data", WemFile(false, ("fmt ", 0x1C, Format(0x3040, 0x1C)), ("akd ", 900, Junk(20))));
        File("wem/data_first", WemFile(false, ("data", 4, Junk(4)), ("fmt ", 0x1C, Format(0x3040, 0x1C))));
        File("wem/negative_data", WemFile(false, ("fmt ", 0x18, Format(1, 0x18)), ("data", -7, [])));
        File("wem/negative_chunk", WemFile(false, ("fmt ", 0x18, Format(1, 0x18)), ("akd ", -7, Junk(20))));
        File("wem/two_formats", WemFile(false, ("fmt ", 0x1C, Format(0xFFFF, 0x1C)), ("fmt ", 0x18, Format(1, 0x18)), ("data", 100, [])));
        File("wem/second_format_cut", WemFile(false, ("fmt ", 0x1C, Format(0xFFFF, 0x1C, samples: 5)), ("fmt ", 0x1C, Format(0xFFFF, 0x1A))));
        File("wem/plugin", new Data().T("PLUG").Zeros(40).Bytes);
        File("wem/header_only", new Data().T("RIFF").I(4).T("WAVE").Bytes);
        File("wem/eleven_bytes", new Data().T("RIFF").I(4).T("WAV").Bytes);
    }

    #endregion

    #region SoundBanksInfo

    private static object Info(SoundBanksInfo i) => new
    {
        event_banks = i.EventBanks.ToDictionary(e => e.Key.ToString(), e => e.Value),
        section_count = i.SectionCount,
        bank_count = i.BankCount,
        event_count = i.EventCount,
    };

    private byte[] InfoFile(int[][][] sections, long high = 0)
    {
        int banksAt = 0x18 + sections.Length * 0x20;
        int eventsAt = banksAt + sections.Sum(s => s.Length) * 16;
        Data head = new Data().T("SBI\0").I(1, 0x18, 0, sections.Length, 0), banks = new(), events = new();
        foreach (var section in sections)
        {
            head.D(Junk(16)).L(section.Length, high | (uint)(banksAt + banks.Length));
            foreach (var bank in section)
            {
                banks.I(bank[0], bank.Length - 1).L(high | (uint)(eventsAt + events.Length));
                foreach (var id in bank[1..])
                    events.I(id, id % 2);
            }
        }
        return head.D(banks.Bytes).D(events.Bytes).Bytes;
    }

    private void InfoFiles()
    {
        int[][][] sections = [[[1, 10, 11, 12], [2, 11, 13], [3]], [], [[1, 11, 14, 14], [-4, 10, -5]]];
        File("info/full", InfoFile(sections));
        File("info/half_offsets", InfoFile(sections, 0x12345678L << 32));
        File("info/empty", InfoFile([]));
        File("info/large", InfoFile(Enumerable.Range(0, 3).Select(s => Enumerable.Range(0, 20).Select(b => Enumerable.Range(0, 15).Select(e => b * 7 + e * e + s).ToArray()).ToArray()).ToArray()));
        // Five languages with the same banks
        var shared = new Data().T("SBI\0").I(1, 0x18, 0, 5, 0);
        for (int i = 0; i < 5; i++)
            shared.D(Junk(16)).L(2, 0x18 + 5 * 0x20);
        File("info/shared", shared.I(1, 30).L(0xD8).I(2, 30).L(0xD8).I(Enumerable.Range(0, 60).ToArray()).Bytes);
        var negative = InfoFile(sections);
        BitConverter.GetBytes(-1).CopyTo(negative, 0x10);
        File("info/negative_sections", negative);
        File("info/other", new Data().T("SBJ").Zeros(40).Bytes);
        File("info/short", new Data().T("SBI").Zeros(0x14).Bytes);
        File("info/shortest", new Data().T("SBI").Zeros(0x15).Bytes);
    }

    #endregion

    #region Damaged files

    /// <summary>A hash of the values, which the tests work out in the same way.</summary>
    private static uint Hash(JsonNode node)
    {
        var text = new StringBuilder();
        void Add(JsonNode n)
        {
            switch (n)
            {
                case null: text.Append('~'); break;
                case JsonObject o:
                    text.Append('{');
                    foreach (var (key, value) in o)
                    {
                        text.Append(key).Append(':');
                        Add(value);
                    }
                    text.Append('}');
                    break;
                case JsonArray a:
                    text.Append('[');
                    foreach (var value in a)
                        Add(value);
                    text.Append(']');
                    break;
                default:
                    var element = n.GetValue<JsonElement>();
                    text.Append(element.ValueKind == JsonValueKind.String ? element.GetString() : element.GetRawText()).Append(',');
                    break;
            }
        }
        Add(node);
        return Hash(Encoding.UTF8.GetBytes(text.ToString()));
    }

    /// <summary>
    /// Whether a bank has a chunk with an ID that isn't ASCII, which C# writes with question marks and the Rust as it was, or
    /// a bank or wem a place near 2 GB, which is negative in C#.
    /// </summary>
    private static bool IsKnownDifference(string name, byte[] data)
    {
        bool isWem = name.StartsWith("wem/");
        if (!isWem && !name.StartsWith("bank/"))
            return false;
        try
        {
            if (isWem)
                WemHeader.Read(data);
            else if (WwiseBank.Read(data).InBankMedia.Any(m => m.Offset < 0))
                return true;
        }
        catch (Exception)
        {
            // For a bank, an error in both
            return isWem;
        }
        if (isWem)
            return false;
        for (long at = 0; at + 8 <= data.Length;)
        {
            if (data.AsSpan((int)at, 4).ContainsAnyExceptInRange((byte)0, (byte)0x7F))
                return true;
            int size = BitConverter.ToInt32(data, (int)at + 4);
            if (size < 0)
                return false;
            at += 8L + size;
        }
        return false;
    }

    /// <summary>
    /// For each file, lines with a position, a new value of the byte there (or "cut"), and the hash of what C# then reads.
    /// </summary>
    private void Damaged()
    {
        var list = new StringBuilder();
        foreach (var (name, data) in _files)
        {
            if (data.Length == 0)
                continue;
            list.Append($">{name}\n");
            for (int i = 0; i < Math.Clamp(data.Length / 8, 12, 80); i++)
            {
                int position = _random.Next(i % 2 == 0 ? data.Length : Math.Min(data.Length, 0x80));
                byte[] damaged;
                string change;
                if (i % 6 == 0)
                {
                    damaged = data[..position];
                    change = "cut";
                }
                else
                {
                    byte value = (byte)(i % 3 == 0 ? _random.Next(256) : i % 3 == 1 ? data[position] ^ 1 << _random.Next(8) : new[] { 0, 1, 0x7F, 0x80, 0xFF }[_random.Next(5)]);
                    damaged = (byte[])data.Clone();
                    damaged[position] = value;
                    change = $"{value:X2}";
                }
                if (IsKnownDifference(name, damaged))
                    continue;
                list.Append($"{position:X} {change} {Hash(JsonSerializer.SerializeToNode(Read(name, damaged), Options)):X8}\n");
            }
        }
        _fixtures.Bytes("damaged.txt", Encoding.ASCII.GetBytes(list.ToString()));
    }

    #endregion

    #region Changed values

    /// <summary>What the counts and numbers in the files can be, values around the limits, and each bit alone.</summary>
    private static readonly int[] Values =
        [.. Enumerable.Range(-2, 23), .. new[] { 32, 64, 127, 256, 1024, 4096, 100_000, 200_000 }.SelectMany(v => new[] { v - 1, v, v + 1 }), .. Enumerable.Range(4, 28).Select(bit => 1 << bit)];

    /// <summary>
    ///     Small files with every value in every place, one hash for a place; then the file cut at every place, and the
    ///     lengths that LGCY can have (tests/parity.rs does the same).
    /// </summary>
    private void Changed()
    {
        var list = new StringBuilder();
        foreach (var (name, data) in _files.Where(f => f.Name is "fsb/5_small" or "fsb/4_small" or "fsb/4_basic" or "fev/small" or "fev/lgcy_first" or "fev/legacy_small"))
        {
            uint ReadAll(IEnumerable<byte[]> files) => files.Aggregate(2166136261, (h, file) => (h ^ Hash(JsonSerializer.SerializeToNode(Read(name, file), Options))) * 16777619);
            byte[] With(int position, int value)
            {
                var changed = (byte[])data.Clone();
                BitConverter.GetBytes(value).CopyTo(changed, position);
                return changed;
            }

            list.Append($">{name}\n");
            for (int position = 0; position <= data.Length - 4; position++)
                list.Append($"{ReadAll(Values.Select(value => With(position, value))):X8}\n");
            list.Append($"cut {ReadAll(Enumerable.Range(0, data.Length).Select(length => data[..length])):X8}\n");
            int lgcy = Encoding.Latin1.GetString(data).IndexOf("LGCY");
            if (lgcy >= 0)
                list.Append($"lengths {ReadAll(Enumerable.Range(0, data.Length - lgcy).Select(length => With(lgcy + 4, length))):X8}\n");
        }
        _fixtures.Bytes("changed.txt", Encoding.ASCII.GetBytes(list.ToString()));
    }

    #endregion

    #region Names

    private void Names()
    {
        string[] names =
        [
            "", "c107001001", "c107001001b", "Play_c107001001", "Stop_s000806100", "play_S000806100_QU_v2", "STOP_x123456", "s000806100.wav", "s000806100.WAV", ".wav", "c12345", "c123456", "c1234567890",
            "c12345678901", "c3471_attack_swing", "c1010_v_attack1", "c123456dummy", "c123456_", "c123456-1", "c123456b1", "c123456b_1", "c123456_b1", "cc123456", "123456", "Play_123456", "Pause_c123456",
            "Play_Play_c123456", "c123456\n", "c123456\n\n", "c123456.wav.wav", "c\u0661\u0662\u0663\u0664\u0665\u0666", "c12345\u0666", "\u00E9123456", "\u0130123456", "\u017F123456", "S\u017Fop_c123456", "c000000", "v9999999999", "c123456 ", " c123456",
            "\u00E9.wav", "wav", "a.wav", "cs_c2010", "CS_C2010", "fdp_c1070", "frpg2_c1000", "frpg_c1070", "sprj_c1020", "fdlc_c1", "fdlc_c1234", "cs_cs_c2010", "c2010", "c20100", "c201", "c2010\n", "vc100", "vc100a", "VC123", "vc12", "aeg027_002", "AEG027_002",
            "cs_aeg027_002", "aeg27_002", "aeg027_002_1", "cs_m10", "fdp_m30", "m10_00", "m10_00_01", "m10_00_01_02", "m10_00_01_02_03", "m1", "m100", "M61_44_54", "s10_00_0030", "frpg_s10_01_0030", "s10_00_003", "s10_00_00300", "m\u0661\u0662", "c\u0661\u0662\u0663\u0664",
            "cs_", "cs", "\u00E9\u00E9\u00E9", "sprj_c1020_eng", "vm10_enu", "vm10_ENU", "vm10_en", "_eng", "x_eng_eng", "a\nb_eng", "b_eng\n", "b_kok_", "main_thth", "a_ded", "a_eng", "a_enu", "a_esa", "a_ese", "a_frf", "a_iti", "a_jaj", "a_ptb", "a_kok", "a_zht", "a_zhs", "a_rur", "a_plp", "a_ara", "a_thth",
            "\u00E9_jaj", "a_e\u017Fa", "Init", "\u00C9A", "\u212A", "\u0130", "\U0001F600", "init.bnk", "aeg027_002\n", "cs_m10\n", "m10_00_01_02\n", "s10_00_0030\n", "vc100\n", "aeg\u0660\u0662\u0667_002", "s\u0661\u0660_00_0030", "s10_00_00\u0663\u0660",
            "m10_\u0660\u0660", "s10_00_0030_1", "s1_00_0030", "aeg0270_002", "aeg027_0020", "fdp_vc100", "fdp_c2010\n",
        ];
        _fixtures.Json("names.json", names.Select(name =>
        {
            var id = SoundNameRules.ParseSoundId(name);
            var alias = SoundNameRules.BankAliasKey(name, out var exact, out var prefix);
            return new
            {
                name,
                sound_id = id == null ? null : new { kind = id.Value.Type, number = long.Parse(id.Value.Id) },
                play = id == null ? null : SoundNameRules.EventName("Play", id.Value.Type, id.Value.Id),
                alias = alias switch
                {
                    BankAliasKind.None => null,
                    BankAliasKind.Map => new { Map = new { exact_id = exact, prefix } },
                    BankAliasKind.Asset => new { Asset = exact },
                    _ => (object)new { Character = exact },
                },
                language_base = FevFile.LanguageBase(name),
                hash = WwiseBank.Hash(name),
            };
        }));

        // Names that are found, some of them twice, and hashes that no name should have
        (string Bank, string[] Sounds, string[] Unnamed)[] cases =
        [
            ("cs_c2010", ["s000806100", "c201000001"], ["Play_s000806100", "Stop_s000806100", "Play_c201000001", "Play_c201099999", "Stop_c201000000", "Play_c201100000", "Play_c300000000"]),
            ("C2010", [], ["play_C201012345", "Stop_c201054321"]),
            ("vc100", ["v1234567890"], ["Play_v1234567890", "Play_v100000000", "Stop_v100999999", "Play_v101000000"]),
            ("vc1000", [], ["Play_v100000000"]),
            ("cs_smain", ["s1000000"], ["Play_s001000000", "Play_s1000000"]),
            ("cs_c2010", ["c201000001"], ["Play_c201000001"]),
            ("cs_c2010\n", [], ["Play_c201000001"]),
            ("cs_c\u0662\u0660\u0661\u0660", [], ["Play_c\u0662\u0660\u0661\u066000001"]),
            ("cs_c2010", ["c201000001"], []),
            ("fdp_c2010", [], ["Play_c201000001"]),
            ("cs_vc100", [], ["Play_v100000001"]),
            ("vc100\n", [], ["Play_v100000001"]),
            ("vc\u0661\u0660\u0660", [], ["Play_v\u0661\u0660\u0660000001"]),
        ];
        _fixtures.Json("event_names.json", cases.Select(c =>
        {
            var unnamed = c.Unnamed.Select(WwiseBank.Hash).Concat(Enumerable.Range(0, c.Unnamed.Length * 1000).Select(i => (uint)i * 4294967)).ToHashSet();
            var found = SoundNameRules.MatchEventNames(unnamed, c.Sounds.Select(s => SoundNameRules.ParseSoundId(s).Value), c.Bank, out var guessed);
            return new
            {
                bank = c.Bank, sounds = c.Sounds, unnamed = c.Unnamed, others = c.Unnamed.Length * 1000,
                names = found.ToDictionary(f => f.Key.ToString(), f => f.Value), guessed,
            };
        }));

        uint[] plugins = [0x00010001, 0x00020001, 0x00040001, 0x00130001, 0x00140001, 0x00640002, 0x00650002, 0x00660002, 0, 0xABCD0002];
        _fixtures.Json("plugins.json", plugins.Select(p => new { id = p, name = WwiseBank.PluginName(p) }));
    }

    #endregion
}
