using System.Globalization;
using System.Reflection;
using System.Text;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MetadataEditor;
using StudioCore.Editors.SoundEditor;
using StudioCore.Interface;
using Binder = SoulsFormats.Binder;

namespace Smithbox.Parity.SoundBackendFixtures;

/// <summary>
/// Small projects with sounds, one for each way a game keeps them: which banks C# lists, what it reads from some of them,
/// which events it finds, and for the Wwise games what it writes when sounds of the game are put back.
/// </summary>
public sealed class ScriptSoundBackend : IFixtureGenerator
{
    public string Crate => "ed-sound";

    private Random _random;

    /// <param name="Files">By their path below the folders game and project.</param>
    /// <param name="Opened">The banks that are read.</param>
    /// <param name="Reverted">The banks and the media that get the game's sound.</param>
    private sealed record Case(string Name, ProjectType Game, Dictionary<string, byte[]> Files, string[] Opened, string[] Searches, (string Bank, uint Media)[] Reverted);

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ScriptSoundBackend).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current = new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        LOC.Setup();
        LOC.Load();
        _random = new Random(2024);
        foreach (var one in new[] { EldenRing(), ArmoredCore(), Nightreign(), Duskbloods(), DarkSouls(), DarkSouls2(), Scholar(), DarkSouls3(), Bloodborne(), Sekiro() })
        {
            var temp = Directory.CreateTempSubdirectory("SoundBackend").FullName;
            try
            {
                fixtures.Json($"backend/{one.Name}.json", Run(one, temp));
            }
            finally
            {
                Directory.Delete(temp, true);
            }
        }
        fixtures.Json("backend/lists.json", Enum.GetValues<ProjectType>().Where(g => g is not ProjectType.Undefined).ToDictionary(g => ProjectUtils.GetGameDirectory(g), Lists));
    }

    #region What C# does

    private static ProjectEntry Open(ProjectType game, string temp)
    {
        foreach (var folder in new[] { "project", "game" })
            Directory.CreateDirectory(Path.Join(temp, folder));
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game") }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        var locator = new ProjectFileLocator(entry);
        locator.Initialize(null, true).Wait();
        entry.Locator = locator;
        var data = new ProjectData(entry);
        data.SetupAliases().Wait();
        entry.Handler = new ProjectEditorHandler(entry) { ProjectData = data };
        return entry;
    }

    private static SoundData Sounds(ProjectEntry entry)
    {
        var data = new SoundData(entry);
        data.Setup().Wait();
        entry.Handler.SoundData = data;
        return data;
    }

    /// <summary>C# lists a bank of an sd archive again where the project has its copy (/sd). They count as one here.</summary>
    private static string Plain(string path) => path.StartsWith("/sd/") ? path[3..] : path;

    private static SoundContainer[] Banks(SoundData data) => data.Containers.DistinctBy(c => Plain(c.Path)).ToArray();

    private static object Lists(ProjectType game)
    {
        var temp = Directory.CreateTempSubdirectory("SoundLists").FullName;
        try
        {
            var data = Sounds(Open(game, temp));
            var lines = Banks(data).Select(c => $"{c.Path}|{c.Name}|{c.Group}|{c.Language}|{c.Kind}|{c.FileAlias}").ToArray();
            return new { Count = lines.Length, data.StreamedWemCount, First = lines.FirstOrDefault(), Last = lines.LastOrDefault(), Hash = Hash(lines) };
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private static string Hash(IEnumerable<string> lines) =>
        lines.SelectMany(l => Encoding.UTF8.GetBytes(l + "\n")).Aggregate(0xcbf29ce484222325UL, (hash, b) => (hash ^ b) * 0x100000001b3UL).ToString("x16");

    private static object Run(Case one, string temp)
    {
        foreach (var (path, bytes) in one.Files)
        {
            var file = Path.Join(temp, path);
            Directory.CreateDirectory(Path.GetDirectoryName(file));
            File.WriteAllBytes(file, bytes);
        }
        var inputs = Read(temp);
        var entry = Open(one.Game, temp);
        var data = Sounds(entry);
        var banks = Banks(data);

        var opened = one.Opened.ToDictionary(path => path, path => Opened(data, path));
        data.Index.EnsureBuilt();
        while (data.Index.IsBuilding)
            Thread.Sleep(1);
        var found = one.Searches.ToDictionary(text => text, text => data.Index.Search(text).Select(Match).Distinct().ToArray());

        object edits = null;
        if (one.Reverted.Length > 0)
        {
            foreach (var (path, media) in one.Reverted)
            {
                var bank = data.Containers.First(c => c.Path == path);
                var sound = bank.Entries.First(e => e.MediaId == media);
                var edit = SoundImport.Vanilla(data, sound, out var error) ?? throw new Exception(error);
                new ReplaceSoundAction(data.Edits, SoundEdits.KeyOf(sound), edit).Execute();
            }
            data.MediaMap.EnsureBuilt().Wait();
            var unsaved = Opened(data, one.Opened);
            var pending = data.Edits.PendingFiles().Select(Plain).Distinct().Order(StringComparer.Ordinal).ToArray();
            var unreadable = data.MediaMap.UnreadableBanks.Select(c => c.Path).ToArray();
            var affected = banks.Where(data.Edits.Affects).Select(c => Plain(c.Path)).ToArray();
            if (!data.Edits.SaveAll().Result)
                throw new Exception($"{one.Name} wasn't saved");
            var saved = Read(temp).Where(f => !f.Key.Contains("/.smithbox/") && !f.Key.EndsWith(".prev") && inputs.GetValueOrDefault(f.Key) != f.Value).ToDictionary();
            // As if it was opened again, because the colours are worked out in the background
            data = Sounds(Open(one.Game, temp));
            edits = new
            {
                Reverted = one.Reverted.Select(r => $"{r.Bank}|{r.Media}"),
                Unsaved = unsaved, Pending = pending, Affected = affected, Saved = saved, After = Opened(data, one.Opened),
                Unreadable = unreadable
            };
        }
        return new
        {
            Game = ProjectUtils.GetGameDirectory(one.Game),
            Files = inputs,
            BankCount = banks.Length,
            data.StreamedWemCount,
            Opened = opened,
            Index = data.Index.IsBuilt || edits != null ? found : null,
            Edits = edits
        };
    }

    private static Dictionary<string, string> Read(string temp) => Directory.GetFiles(temp, "*", SearchOption.AllDirectories)
        .Select(f => (Name: Path.GetRelativePath(temp, f).Replace('\\', '/'), Data: File.ReadAllBytes(f)))
        .OrderBy(f => f.Name, StringComparer.Ordinal).ToDictionary(f => f.Name, f => Convert.ToBase64String(f.Data));

    private static string Match(SoundMatch m) => $"{m.Label}|{m.SoundType}|{m.SoundId}|{SoundIndex.Command(m, true).Replace("/|sd|", "/|")}";

    private static Dictionary<string, object> Opened(SoundData data, string[] paths) => paths.ToDictionary(path => path, path => Opened(data, path));

    private static object Opened(SoundData data, string path)
    {
        var bank = data.Containers.FirstOrDefault(c => c.Path == path) ?? throw new Exception($"{path} isn't listed");
        bank.BeginLoad();
        while (bank.State is SoundLoadState.Loading)
            Thread.Sleep(1);
        if (bank.State is SoundLoadState.Failed)
            return new { Failed = true };

        // The colours come later. When nothing new came for a while, that is all of them
        string Status() => $"{bank.VanillaStatus} {string.Join(" ", bank.Entries.Select(bank.EntryStatus))}";
        var status = Status();
        for (int same = 0; same < 40; same++)
        {
            Thread.Sleep(5);
            var now = Status();
            if (now != status)
                (status, same) = (now, 0);
        }

        var isWwise = bank.Kind == SoundContainerKind.WwiseBank;
        var formats = isWwise ? new[] { SoundExportFormat.Wav, SoundExportFormat.Wem } : [SoundExportFormat.Wav];
        var plans = formats.Select(format => Plan(bank, format)).ToArray();
        return new
        {
            bank.FormatInfo, bank.EventCount, bank.GeneratedCount, bank.FevInfo, bank.FileAlias, Status = status, bank.InProject,
            Sounds = bank.Entries.Select(e => string.Join("|", e.Index, e.MediaId, e.DisplayName, e.SourceFile, e.SoundType, e.SoundId, e.Alias, e.InnerFile, e.IsNotAudio ? "" : e.Codec, e.SampleRate,
                e.Channels, BitConverter.DoubleToInt64Bits(e.Seconds), e.SecondsApprox, e.LoopStart, e.LoopEnd, e.IsStreamed, e.StreamPath, e.SoundObjectCount, e.IsNotAudio, e.CanPlay,
                e.CanPlay ? e.Source.Name : "", e.CanPlay ? e.Source.Extension : "", e.CanPlay ? e.Source.Subsong : 0, e.CanPlay ? Digest(e.Source.ReadBytes()) : "",
                string.Join(",", e.PlayedBy.Select(p => p.Index).Order()))).ToArray(),
            Events = bank.Events.Select(e => string.Join("|", e.Index, e.Id, e.DisplayName, e.NameSource, e.SoundType, e.SoundId, e.Alias, e.PlayActions, e.StopActions, e.OtherActions, e.ExternalTargets,
                e.FromFev, e.LayerCount, e.LayersUnread, string.Join(",", e.SoundDefs), string.Join(",", e.Entries.Select(s => s.Index)))).ToArray(),
            Exported = plans
        };
    }

    private static string Digest(byte[] data) => $"{data.Length}:{data.Aggregate(2166136261u, (h, b) => (h ^ b) * 16777619)}";

    private static string[] Plan(SoundContainer bank, SoundExportFormat format)
    {
        var job = (SoundExportJob)typeof(SoundExportJob).GetConstructors(BindingFlags.NonPublic | BindingFlags.Instance).Single().Invoke(["x", "x", format]);
        var plan = typeof(SoundExportJob).GetMethod("Plan", BindingFlags.NonPublic | BindingFlags.Instance);
        return ((List<(SoundEntry Entry, string Path)>)plan.Invoke(job, [bank.Entries])).Select(p => $"{p.Entry.Index}|{Path.GetFileName(p.Path)}").ToArray();
    }

    #endregion

    #region Files

    /// <summary>Writes little-endian data.</summary>
    private sealed class Data : BinaryWriter
    {
        public Data() : base(new MemoryStream(), Encoding.Latin1) { }

        public int Length => (int)BaseStream.Length;
        public byte[] Bytes => ((MemoryStream)BaseStream).ToArray();

        public Data I(params int[] values) => Each(values, Write);
        public Data U(params uint[] values) => Each(values, Write);
        public Data L(params long[] values) => Each(values, Write);
        public Data S(params int[] values) => Each(values, v => Write((ushort)v));
        public Data B(params int[] values) => Each(values, v => Write((byte)v));
        public Data F(params float[] values) => Each(values, Write);
        public Data T(string text) => D(Encoding.Latin1.GetBytes(text));
        public Data Zeros(int count) => D(new byte[count]);
        /// <summary>u32 length with the terminator, characters, terminator</summary>
        public Data Inline(string text) => I(text.Length + 1).T(text).B(0);
        public Data Chunk(string id, byte[] body) => T(id).I(body.Length).D(body);

        public Data D(byte[] data)
        {
            Write(data);
            return this;
        }

        private Data Each<T>(T[] values, Action<T> write)
        {
            foreach (var value in values)
                write(value);
            return this;
        }
    }

    private byte[] Junk(int count)
    {
        var data = new byte[count];
        _random.NextBytes(data);
        return data;
    }

    private static byte[] Concat(params byte[][] parts) => parts.SelectMany(p => p).ToArray();

    private byte[] Wem(int tag, int rate, int channels, int samples, int size)
    {
        var format = new Data().S(tag, channels).I(rate, rate * channels / 4).S(0, 0, 10, 0).I(0x3102, samples).Zeros(0x42 - 28).Bytes;
        return new Data().T("RIFF").I(size + 86).T("WAVE").Chunk("fmt ", format).Chunk("data", Junk(size)).Bytes;
    }

    /// <summary>A sound object. `stream`: 0 in the bank, 1 streamed, 2 with its start in the bank.</summary>
    private sealed record Object(uint Id, uint Media, int Stream, uint Parent, uint Plugin = 0x00040001, int Size = 64);

    private static byte[] Hirc(int type, uint id, byte[] rest) => new Data().B(type).I(rest.Length + 4).U(id).D(rest).Bytes;

    private static byte[] Node(uint version, uint parent) => (version <= 136 ? new Data().B(0, 0, 0) : new Data().B(0, 0, 0, 0)).U(77, parent).Bytes;

    /// <summary>A bank with sounds in containers, and events whose actions name an object. Those of Stop events stop it.</summary>
    private byte[] Bank(uint version, (uint Id, byte[] Data)[] media, Object[] sounds, (uint Id, uint Parent)[] containers, (string Name, uint[] Targets)[] events, byte[] tail = null)
    {
        var index = new Data();
        var data = new Data();
        foreach (var (id, bytes) in media)
        {
            data.Zeros((16 - data.Length % 16) % 16);
            index.U(id).I(data.Length, bytes.Length);
            data.D(bytes);
        }
        var objects = new List<byte[]>();
        foreach (var s in sounds)
        {
            var source = new Data().U(s.Plugin).B(s.Stream).U(s.Media).I(s.Size).B(0);
            if ((s.Plugin & 0xF) == 2)
                source.I(3).D([1, 2, 3]);
            objects.Add(Hirc(2, s.Id, Concat(source.Bytes, Node(version, s.Parent))));
        }
        foreach (var (id, parent) in containers)
            objects.Add(Hirc(5, id, Concat(Node(version, parent), Junk(8))));
        uint action = 90000;
        foreach (var (name, targets) in events)
        {
            var type = name.StartsWith("Stop_") ? 0x0102 : name.StartsWith("Set_") ? 0x0C02 : 0x0403;
            foreach (var target in targets)
                objects.Add(Hirc(3, action++, new Data().S(type).U(target).B(0, 0, 0).Bytes));
            var ids = Enumerable.Range(0, targets.Length).Select(i => (uint)(action - targets.Length + i)).ToArray();
            var id = uint.TryParse(name, out var number) ? number : WwiseBank.Hash(name);
            objects.Add(Hirc(4, id, (version <= 122 ? new Data().I(ids.Length) : new Data().B(ids.Length)).U(ids).Bytes));
        }
        var d = new Data().Chunk("BKHD", new Data().U(version, 1).D(Junk(16)).Bytes);
        if (media.Length > 0)
            d.Chunk("DIDX", index.Bytes).Chunk("DATA", data.Bytes);
        return d.Chunk("HIRC", new Data().I(objects.Count).D(Concat([.. objects])).Bytes).D(tail ?? []).Bytes;
    }

    private byte[] BanksInfo(params (string Bank, string[] Events)[] banks)
    {
        int at = 0x18 + 0x20 + banks.Length * 16;
        Data head = new Data().T("SBI\0").I(1, 0x18, 0, 1, 0).D(Junk(16)).L(banks.Length, 0x38), events = new();
        foreach (var (bank, names) in banks)
        {
            head.U(WwiseBank.Hash(bank)).I(names.Length).L(at + events.Length);
            foreach (var name in names)
                events.U(uint.TryParse(name, out var id) ? id : WwiseBank.Hash(name), 0);
        }
        return head.D(events.Bytes).Bytes;
    }

    private byte[] Fsb5(params (string Name, int Rate, int Channels, int Count)[] samples)
    {
        var headers = new Data();
        for (int i = 0; i < samples.Length; i++)
            headers.L((long)samples[i].Rate << 1 | (long)samples[i].Channels << 5 | (long)i * 2 << 7 | (long)samples[i].Count << 34);
        var table = new Data();
        int at = samples.Length * 4;
        foreach (var s in samples)
        {
            table.I(at);
            at += s.Name.Length + 1;
        }
        foreach (var s in samples)
            table.T(s.Name).B(0);
        return new Data().T("FSB5").I(1, samples.Length, headers.Length, table.Length, samples.Length * 0x40, 15).Zeros(32).D(headers.Bytes).D(table.Bytes).D(Junk(samples.Length * 0x40)).Bytes;
    }

    private byte[] Fsb4(params (string Name, int Size, int LoopEnd)[] samples)
    {
        var d = new Data().T("FSB4").I(samples.Length, samples.Length * 0x50, samples.Sum(s => s.Size), 0x40000, 0x20).Zeros(24);
        foreach (var (name, size, loopEnd) in samples)
            d.S(0x50).T(name.PadRight(30, '\0')).I(size * 10, size, 0, loopEnd).U(0x200).I(44100).S(255, 128, 128, 1).Zeros(0x10);
        return d.D(Junk(samples.Sum(s => s.Size))).Bytes;
    }

    private static byte[] Encrypt(byte[] data, string key) =>
        data.Select((b, i) => (byte)(Convert.ToByte(new string(Convert.ToString((byte)(b ^ key[i % key.Length]), 2).PadLeft(8, '0').Reverse().ToArray()), 2))).ToArray();

    private sealed record Def(string Name, params (string Path, int Bank, int Index)[] Waveforms);

    private byte[] BankEntry(string name, bool riff)
    {
        var d = new Data().U(0x200).I(10).D(Junk(4)).I(-1);
        return (riff ? d.I(0) : d).Inline(name).Bytes;
    }

    private static byte[] Layers(int[] defs) => Concat(defs.Select(def => new Data().S(2, -1, 0, 1, 0, def).U(0).F(1).Bytes).ToArray());

    /// <summary>The event projects of the newer games.</summary>
    private byte[] Fev(string[] banks, Def[] defs, params (string Name, int[] Defs)[] events)
    {
        var strings = defs.Select(d => d.Name).Concat(events.Select(e => e.Name)).Distinct().ToList();
        Data table = new Data().I(strings.Count), body = new Data().I(1, 2, 3);
        int at = 0;
        foreach (var s in strings)
        {
            table.I(at);
            at += s.Length + 1;
        }
        foreach (var s in strings)
            table.T(s).B(0);
        foreach (var bank in banks)
            body.D(BankEntry(bank, true));
        body.D(Junk(7)).I(defs.Length);
        foreach (var def in defs)
        {
            body.I(strings.IndexOf(def.Name), 1, def.Waveforms.Length);
            foreach (var (path, bank, index) in def.Waveforms)
                body.I(0, 100).Inline(path).I(bank, index, 900);
        }
        foreach (var (name, layers) in events)
            body.I(8, strings.IndexOf(name)).D(Junk(16)).Zeros(0x90).I(layers.Length).D(Layers(layers));
        var list = new Data().T("PROJ").Chunk("LGCY", body.Zeros(8).Bytes).Bytes;
        return new Data().Chunk("RIFF", new Data().T("FEV ").Chunk("LIST", Concat(list, new byte[list.Length % 2])).Chunk("STRR", table.Bytes).Bytes).Bytes;
    }

    /// <summary>Those of Dark Souls and Dark Souls II, with the names in their places.</summary>
    private byte[] Fev1(string[] banks, Def[] defs, params (string Name, int[] Defs)[] events)
    {
        var d = new Data().T("FEV1").I(0x3D0000, 5, 6);
        foreach (var bank in banks)
            d.D(BankEntry(bank, false));
        d.D(Junk(5)).I(defs.Length);
        foreach (var def in defs)
        {
            d.Inline(def.Name).I(1, def.Waveforms.Length);
            foreach (var (path, bank, index) in def.Waveforms)
                d.I(0, 100).Inline(path).Inline(banks[bank]).I(index, 900);
        }
        foreach (var (name, layers) in events)
            d.I(8).Inline(name).D(Junk(16)).Zeros(0x84).I(layers.Length).D(Layers(layers));
        return d.Zeros(8).Bytes;
    }

    private static byte[] Binder3(params (string Name, byte[] Data)[] files)
    {
        var binder = new BND3 { Version = "07D7R6" };
        for (int i = 0; i < files.Length; i++)
            binder.Files.Add(new BinderFile(Binder.FileFlags.Flag1, i, files[i].Name, files[i].Data));
        return binder.Write();
    }

    private static byte[] Binder4(DCX.Type compression, params (string Name, byte[] Data)[] files)
    {
        var binder = new BND4 { Version = "13010000" };
        for (int i = 0; i < files.Length; i++)
            binder.Files.Add(new BinderFile(Binder.FileFlags.Flag1, i, files[i].Name, files[i].Data));
        return binder.Write(compression);
    }

    #endregion

    #region Games

    private const string Info = "game/sound/soundbanksinfo.mobnkinfo";

    private Case EldenRing()
    {
        // Two sounds with names in the list, one with a start in the bank, streamed ones, data of a plug-in, one that is empty
        byte[] first = Wem(0xFFFF, 48000, 2, 96000, 300), second = Wem(0x3040, 24000, 1, 12000, 200), start = Wem(0xFFFF, 44100, 1, 44100, 90), streamed = Wem(0xFFFF, 44100, 1, 44100, 900);
        var plugin = new Data().T("PLUG").Zeros(40).Bytes;
        Object[] objects = [new(10, 15243803, 0, 20), new(11, 32721769, 0, 20), new(12, 1003515668, 2, 21), new(13, 1000033827, 1, 21), new(14, 555, 1, 0), new(15, 666, 0, 0), new(16, 0, 0, 21, 0x00650002),
            new(17, 15243803, 0, 21, 0x00130001), new(18, 441373545, 1, 21)];
        (uint, uint)[] containers = [(20, 22), (21, 22), (22, 0)];
        (string, uint[])[] events = [("Stop_c325008100", [20]), ("Play_c325008100", [20]), ("Play_c325008101", [10]), ("Play_c325099000", [12, 99999]), ("Set_volume", [22]), ("4242", [22, 14]), ("Play_nothing_known", []),
            ("Stop_c325004000", [11])];
        var bank = Bank(135, [(15243803, first), (32721769, second), (1003515668, start), (666, plugin), (777, []), (888, second)], objects, containers, events, new byte[20]);

        byte[] loud = Wem(0x0001, 48000, 2, 4800, 80), changed = Wem(0x0001, 32000, 1, 3200, 160), longer = Wem(0x0001, 32000, 1, 3200, 1400);
        (uint, byte[])[] main = [(15243803, first), (900, loud), (901, second)];
        Object[] mainObjects = [new(1, 15243803, 0, 3), new(2, 900, 0, 3), new(3, 1003515668, 1, 0, Size: streamed.Length), new(4, 901, 0, 0)];
        (string, uint[])[] mainEvents = [("Play_s000806100", [1]), ("Play_s000806101", [2, 3]), ("Play_c325008100", [2])];
        var files = new Dictionary<string, byte[]>
        {
            ["game/cs_c3250.bnk"] = bank,
            // One that the game's file list isn't sure of
            ["game/cs_main.bnk"] = Bank(135, main, mainObjects, [], mainEvents),
            // The project has another version of the first sound and of the streamed one, and one of its own
            ["project/sd/cs_main.bnk"] = Bank(135, [(15243803, changed), (900, loud), (901, second), (902, loud)], [new(1, 15243803, 0, 3, 0x00010001), .. mainObjects[1..]], [], mainEvents),
            ["project/sd/cs_c3250.bnk"] = Bank(135, [(15243803, changed), (32721769, second), (1003515668, changed), (666, plugin), (777, []), (888, second)],
                [new(10, 15243803, 0, 20, 0x00010001), .. objects[1..2], new(12, 1003515668, 2, 21, 0x00010001, 1400), .. objects[3..]], containers, events, new byte[20]),
            ["game/wem/10/1003515668.wem"] = streamed,
            ["project/sd/wem/10/1003515668.wem"] = longer,
            ["game/wem/44/441373545.wem"] = second,
            ["game/enus/wem/10/1000033827.wem"] = first,
            // The same sounds in a language, with nothing changed
            ["game/enus/cs_main.bnk"] = Bank(135, [(15243803, second)], [new(1, 15243803, 0, 0), new(2, 1000033827, 1, 0), new(3, 1003515668, 1, 0)], [], [("Play_v348032020", [2]), ("Play_s000806100", [1, 3])]),
            ["game/cs_smain.bnk"] = Bank(135, [], [new(1, 15243803, 1, 0)], [], []),
            // Can't be read
            ["game/enus/vc801.bnk"] = new Data().Chunk("BKHD", new Data().U(135, 1).Bytes).T("DATA").I(-1).Zeros(9).Bytes,
            [Info] = BanksInfo(("cs_c3250", ["Play_c325008100", "Stop_c325008100", "Play_c325008101", "Play_c325099000", "4242"]), ("cs_main", ["Play_s000806100", "Play_c325008100", "Play_v348032020"]),
                ("cs_unknown", ["Play_s000806100", "Play_s000000001"])),
            ["project/.smithbox/Assets/Aliases/Sounds.json"] = Encoding.UTF8.GetBytes("""
                [{"ID":"325008100","Name":"Loud Roar","Tags":["sound"]},{"ID":"806100","Name":"roar of a door","Tags":[]},{"ID":"325099000","Name":"Third"}]
                """),
            ["project/.smithbox/Assets/Aliases/Characters.json"] = Encoding.UTF8.GetBytes("""[{"ID":"c3250","Name":"My Boss","Tags":[]}]"""),
        };
        return new("er", ProjectType.ER, files, ["/cs_c3250.bnk", "/cs_main.bnk", "/enus/cs_main.bnk", "/cs_smain.bnk", "/enus/vc801.bnk", "/cs_c2010.bnk"],
            ["806100", "325008100", "c325008100", "s325008100", "Play_s000806100", "ROAR", "door", "00810", "Play_c32500", "nothing", " ", "-5", "1", "stop_C3250"],
            [("/cs_main.bnk", 15243803), ("/cs_c3250.bnk", 1003515668), ("/enus/cs_main.bnk", 1000033827), ("/cs_c3250.bnk", 888)]);
    }

    private Case ArmoredCore()
    {
        byte[] a = Wem(0x3040, 48000, 2, 96000, 300), b = Wem(0x3040, 48000, 1, 9000, 100);
        (string, uint[])[] events = [("Play_c325001000", [1]), ("Play_c325001001", [2]), ("Stop_c325001001", [2])];
        Object[] objects = [new(1, 100, 0, 0, 0x00140001), new(2, 1000051991, 1, 0, 0x00140001, a.Length), new(3, 1000038792, 1, 0)];
        var files = new Dictionary<string, byte[]>
        {
            ["game/cs_c3250.bnk"] = Bank(150, [(100, a)], objects, [], events),
            ["project/sd/cs_c3250.bnk"] = Bank(150, [(100, b)], objects, [], events),
            // It is only in the project
            ["project/sd/cs_c4210.bnk"] = Bank(150, [(100, b)], objects, [], events),
            ["game/1000051991.wem"] = a,
            ["game/enus/1000047848.wem"] = b,
            ["game/ja/1000038792.wem"] = b,
            [Info] = BanksInfo(("cs_c3250", ["Play_c325001000", "Play_c325001001"])),
        };
        return new("ac6", ProjectType.AC6, files, ["/cs_c3250.bnk"], ["325001000", "c325001001", "2500"], [("/cs_c3250.bnk", 100)]);
    }

    private Case Nightreign()
    {
        var a = Wem(0xFFFF, 48000, 2, 96000, 300);
        var files = new Dictionary<string, byte[]>
        {
            ["game/cs_c3250.bnk"] = Bank(150, [(15243803, a)], [new(1, 15243803, 0, 0)], [], [("Play_c325008100", [1])]),
            ["game/enus/cs_c3200.bnk"] = Bank(150, [], [new(1, 1000285449, 1, 0)], [], [("Play_v000000100", [1])]),
            ["game/enus/wem/10/1000285449.wem"] = a,
        };
        // Without the list of events nothing is found
        return new("nr", ProjectType.NR, files, ["/cs_c3250.bnk", "/enus/cs_c3200.bnk"], ["325008100"], []);
    }

    private Case Duskbloods()
    {
        var a = Wem(0x3041, 48000, 2, 96000, 300);
        var files = new Dictionary<string, byte[]>
        {
            ["game/sound/eus/c6030.bnk"] = Bank(150, [(100, a)], [new(1, 100, 0, 0), new(2, 1001640993, 1, 0)], [], [("Play_c603000000", [1, 2])]),
            ["game/sound/media/10/1001640993.wem"] = a,
            ["project/sound/eus/c6030.bnk"] = Bank(150, [(100, a), (200, a)], [new(1, 100, 0, 0)], [], [("Play_c603000000", [1])]),
            [Info] = BanksInfo(("c6030", ["Play_c603000000"])),
        };
        return new("db_nt", ProjectType.DB_NT, files, ["/sound/eus/c6030.bnk"], ["603000000"], []);
    }

    private Case DarkSouls()
    {
        Def[] shared = [new("/c2240/c224000000", ("N:\\FRPG\\c224000000.wav", 0, 0), ("c224000001.wav", 0, 0)), new("/m10/m100000000", ("m100000000.wav", 1, 0)), new("/c2240/none", ("c224000009.wav", 0, 9))];
        var files = new Dictionary<string, byte[]>
        {
            ["game/sound/frpg_c2240.fsb"] = Fsb4(("c224000000.wav", 100, 99), ("c224000001.wav", 60, 0), ("c224000001.wav", 40, 0), ("other", 0, 0)),
            ["game/sound/frpg_c2240.fev"] = Fev1(["frpg_c2240"], [new("/own", ("c224000001.wav", 0, 1))], ("c224000001", [0]), ("a_name", [0, 0])),
            ["game/sound/frpg_m10.fsb"] = Fsb4(("m100000000.wav", 100, 0)),
            ["game/sound/frpg.fev"] = Fev1(["frpg_c2240", "frpg_m10"], shared, ("c224000000", [0]), ("m100000000", [1]), ("c224000009", [2, 1]), ("zzz", [0])),
            ["game/sound/fdlc.fev"] = Fev1(["frpg_m10"], [new("/m10/x", ("m100000000.wav", 0, 0))], ("m100000001", [0])),
        };
        return new("ds1r", ProjectType.DS1R, files, ["/sound/frpg_c2240.fsb", "/sound/frpg_m10.fsb"], ["224000000", "m100000001", "2240", "zzz", "224000009"], []);
    }

    private Case DarkSouls2()
    {
        var files = new Dictionary<string, byte[]>
        {
            ["game/sound/frpg2_c1010.bnd"] = Binder3(("c1010\\frpg2_c1010.fsb", Fsb4(("c101000000.wav", 50, 0), ("same", 50, 0))), ("frpg2_c1010b.FSB", Fsb4(("same.wav", 30, 0))),
                ("frpg2_c1010.fev", Fev1(["frpg2_c1010"], [new("/c1010/a", ("c101000000.wav", 0, 0), ("same.wav", 0, 5))], ("c101000000", [0])))),
            ["game/sound/frpg2_main.bnd"] = Binder3(("frpg2_main.fsb", Fsb5(("s000000100.wav", 8, 1, 48000)))),
            ["game/sound/frpg2_sm1033.fsb"] = Fsb4(("s103300000.wav", 50, 0)),
        };
        return new("ds2", ProjectType.DS2, files, ["/sound/frpg2_c1010.bnd", "/sound/frpg2_main.bnd", "/sound/frpg2_sm1033.fsb"], ["101000000", "c101"], []);
    }

    private Case Scholar()
    {
        var project = Fev(["frpg2_c1010", "frpg2_main"], [new("/c1010/a", ("c101000000.wav", 0, 0)), new("/main/b", ("s000000100.wav", 1, 0))], ("c101000000", [0]), ("s000000100", [1, 0]));
        var files = new Dictionary<string, byte[]>
        {
            ["game/sound/frpg2_c1010.bnd"] = Binder4(DCX.Type.None, ("frpg2_c1010.fsb", Fsb5(("c101000000.wav", 8, 1, 48000)))),
            ["game/sound/frpg2_main.bnd"] = Binder4(DCX.Type.DCX_DFLT_10000_24_9, ("frpg2_main.fsb", Fsb5(("s000000100", 9, 2, 1000)))),
            ["game/sound/frpg2.fevbnd.dcx"] = Binder4(DCX.Type.DCX_DFLT_10000_24_9, ("frpg2.fev", project), ("second.fev", Fev(["frpg2_main"], [new("/x", ("s000000100", 0, 0))], ("s000000777", [0])))),
        };
        return new("ds2s", ProjectType.DS2S, files, ["/sound/frpg2_c1010.bnd", "/sound/frpg2_main.bnd"], ["101000000", "100", "s000000777"], []);
    }

    private Case DarkSouls3()
    {
        var fsb = Fsb5(("c107000000", 8, 1, 48000), ("c107000001b", 8, 2, 100), ("", 8, 1, 7), ("v100", 9, 1, 0));
        var files = new Dictionary<string, byte[]>
        {
            ["game/sound/fdp_c1070.fsb"] = Encrypt(fsb, "FDPrVuT4fAFvdHJYAgyMzRF4EcBAnKg"),
            ["game/sound/fdp_c1070.fev"] = Fev(["fdp_c1070", "fdp_other"], [new("/c1070/c107000000", ("c107000000.wav", 0, 0)), new("/c1070/b", ("c107000001b.wav", 0, 7), ("far.wav", 1, 0), ("v100.wav", 0, 3))],
                ("c107000000", [0]), ("c107000001", [0, 1]), ("c1070000002", [1]), ("name", [])),
            // Only the project has a copy of this one, and the list isn't sure of it
            ["project/sound/fdp_m36.fsb"] = Fsb5(("m360000000", 8, 1, 10)),
            ["project/sound/fdp_c1070.fsb"] = Fsb5(("c107000000", 8, 1, 48000), ("c107000001b", 8, 2, 100)),
        };
        return new("ds3", ProjectType.DS3, files, ["/sound/fdp_c1070.fsb", "/sound/fdp_m36.fsb"], ["107000000", "c107000001", "c1070000002", "name"], []);
    }

    private Case Bloodborne()
    {
        var files = new Dictionary<string, byte[]>
        {
            ["game/sound/sprj_c1020.fsb"] = Fsb5(("c102000000", 8, 1, 48000)),
            ["game/sound/sprj_c1020.fev"] = Fev(["sprj_c1020"], [new("/a", ("c102000000.wav", 0, 0))], ("c102000000", [0])),
            ["game/sound/sprj_c1020_eng.fsb"] = Fsb5(("c102000000", 8, 1, 480)),
            // There is no bank for all languages
            ["game/sound/sprj_main.fev"] = Fev(["sprj_main"], [new("/a", ("v000000100.wav", 0, 0))], ("v000000100", [0]), ("other", [0])),
            ["game/sound/sprj_main_ded.fsb"] = Fsb5(("v000000100", 8, 1, 480)),
            ["game/sound/sprj_main_eng.fsb"] = Fsb5(("v000000100", 8, 1, 960)),
        };
        return new("bb", ProjectType.BB, files, ["/sound/sprj_c1020.fsb", "/sound/sprj_c1020_eng.fsb", "/sound/sprj_main_ded.fsb", "/sound/sprj_main_eng.fsb"], ["100", "102000000"], []);
    }

    private Case Sekiro()
    {
        var files = new Dictionary<string, byte[]>
        {
            ["game/sound/vm10_enu.fsb"] = Encrypt(Fsb5(("v100000000", 8, 1, 48000)), "G0KTrWjS9syqF7vVD6RaVXlFD91gMgkC"),
            ["game/sound/vm10.fev"] = Fev(["vm10"], [new("/a", ("v100000000.wav", 0, 0))], ("v100000000", [0])),
            ["game/sound/main.fsb"] = Fsb5(("s000000100", 8, 1, 48000)),
            ["game/sound/main.fev"] = Fev(["main", "smain"], [new("/a", ("s000000100.wav", 0, 0)), new("/b", ("s000000100.wav", 1, 0))], ("s000000100", [0]), ("s000000200", [1])),
            ["game/sound/smain.fsb"] = Fsb5(("s000000100", 8, 1, 10)),
        };
        return new("sdt", ProjectType.SDT, files, ["/sound/vm10_enu.fsb", "/sound/main.fsb", "/sound/smain.fsb"], ["100000000", "100", "200"], []);
    }

    #endregion
}
