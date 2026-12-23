using System.Globalization;
using System.Reflection;
using System.Text;
using System.Text.Json;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MetadataEditor;
using StudioCore.Editors.SoundEditor;
using StudioCore.Interface;
using Binder = SoulsFormats.Binder;

namespace Smithbox.Parity.SoundRandomFixtures;

/// <summary>Random projects with sounds, for the check of ed-sound. Made from ScriptSoundBackend.cs.</summary>
public sealed class SoundRandom : IFixtureGenerator
{
    public string Crate => "ed-sound";

    private Random _random;

    private sealed record Op(string Kind, string Bank = "", uint Media = 0);
    private sealed record Case(string Name, ProjectType Game, Dictionary<string, byte[]> Files, string[] Searches, (long Number, int? Type)[] Finds, int Rounds, List<string> Notes);

    private static readonly JsonSerializerOptions Json = new() { IncludeFields = true, WriteIndented = true, Encoder = System.Text.Encodings.Web.JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(SoundRandom).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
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
        var output = Environment.GetEnvironmentVariable("RANDOM_OUT");
        Directory.CreateDirectory(output);
        if (Environment.GetEnvironmentVariable("HAND") == "1")
        {
            _random = new Random(1);
            foreach (var one in Hand())
            {
                var temp = Directory.CreateTempSubdirectory("SoundRandom").FullName;
                try { File.WriteAllText(Path.Join(output, one.Name + ".json"), JsonSerializer.Serialize(Run(one, temp), Json)); }
                catch (Exception e) { Console.WriteLine($"SEED {one.Name}: {e}"); }
                finally { Directory.Delete(temp, true); }
            }
            return;
        }
        var seeds = Environment.GetEnvironmentVariable("SEEDS").Split('-').Select(int.Parse).ToArray();
        for (int seed = seeds[0]; seed < seeds[1]; seed++)
        {
            _random = new Random(seed);
            var temp = Directory.CreateTempSubdirectory("SoundRandom").FullName;
            try
            {
                var one = seed % 5 < 3 ? Wwise($"w{seed}") : Fmod($"f{seed}");
                File.WriteAllText(Path.Join(output, one.Name + ".json"), JsonSerializer.Serialize(Run(one, temp), Json));
            }
            catch (Exception e)
            {
                Console.WriteLine($"SEED {seed}: {e}");
            }
            finally
            {
                Directory.Delete(temp, true);
            }
        }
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

    private static readonly bool Raw = Environment.GetEnvironmentVariable("RAW") == "1";

    private static bool IsSound(string path) => path.EndsWith(".bnk", StringComparison.OrdinalIgnoreCase) || path.EndsWith(".wem", StringComparison.OrdinalIgnoreCase);

    /// <summary>
    /// The project's copies of files of the sd archives are listed a second time in C#, which is one of the known differences. Here they are taken
    /// out before, and the game's path is there in their place.
    /// </summary>
    private static SoundData Sounds(ProjectEntry entry)
    {
        if (!Raw)
        {
            var listed = entry.Locator.FileDictionary.Entries;
            var all = listed.Concat(entry.Locator.UnvalidatedFileDictionary.Entries).Where(e => e.Archive != null && e.Archive.StartsWith("sd") && IsSound(e.Path)).ToList();
            var sd = all.DistinctBy(e => e.Path.ToLowerInvariant()).ToDictionary(e => e.Path.ToLowerInvariant());
            var paths = listed.Select(e => e.Path.ToLowerInvariant()).ToHashSet();
            foreach (var copy in listed.Where(e => e.Path.StartsWith("/sd/", StringComparison.OrdinalIgnoreCase) && sd.ContainsKey(e.Path[3..].ToLowerInvariant())).ToList())
            {
                listed.Remove(copy);
                var own = copy.Path[3..].ToLowerInvariant();
                if (!paths.Contains(own) && !entry.VFS.FS.FileExists(sd[own].Path))
                    listed.Add(sd[own]);
            }
        }
        var data = new SoundData(entry);
        data.Setup().Wait();
        entry.Handler.SoundData = data;
        return data;
    }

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
        // Those that there is a file for, and one that isn't there
        var there = data.Containers.Where(c => Exists(data, c.Path)).Select(c => c.Path).ToList();
        var missing = data.Containers.FirstOrDefault(c => !there.Contains(c.Path));
        if (missing != null)
            there.Add(missing.Path);
        var paths = there.Take(12).ToArray();
        var opened = Opened(data, paths);
        data.Index.EnsureBuilt();
        while (data.Index.IsBuilding)
            Thread.Sleep(1);
        var found = one.Searches.Distinct().ToDictionary(text => text, text => data.Index.Search(text).Select(Match).ToArray());
        var finds = one.Finds.Select(f => new
        {
            f.Number, f.Type,
            Found = data.Index.IsBuilt && SoundReferenceHelper.TryGetId(f.Number, out var id)
                ? SoundReferenceHelper.Find(entry, id, f.Type == null ? null : SoundReferenceHelper.TypeLetter(entry, f.Type.Value)).Select(Match).ToArray() : []
        }).ToArray();
        var indexCount = data.Index.IsBuilt ? data.Index.EventCount : -1;
        var list = data.Containers.Where(c => there.Contains(c.Path)).Select(c => $"{c.Path}|{c.Name}|{c.Group}|{c.Language}|{c.Kind}|{c.FileAlias}").ToArray();
        var rounds = new List<object>();
        var isEditable = one.Game is ProjectType.ER or ProjectType.NR or ProjectType.AC6;
        var random = new Random(one.Name.GetHashCode(StringComparison.Ordinal) ^ 5);
        random = new Random(int.Parse(one.Name[1..]) + 77);
        for (int round = 0; isEditable && round < one.Rounds; round++)
        {
            var before = Read(temp);
            var actions = new ActionManager();
            var ops = new List<string>();
            var script = Scripts.TryGetValue(one.Name, out var rows) ? rows[round] : null;
            for (int i = 0, all = script?.Length ?? random.Next(1, 7); i < all; i++)
            {
                if (script != null && script[i].StartsWith("write"))
                {
                    var p = script[i].Split('|');
                    File.WriteAllBytes(Path.Join(temp, p[1]), Convert.FromBase64String(p[2]));
                    ops.Add(script[i]);
                    continue;
                }
                var kind = random.Next(10) switch { < 7 => "revert", 7 => "discard", 8 => "undo", _ => "redo" };
                if (script != null) kind = script[i].Split('|')[0];
                if (kind == "undo")
                {
                    actions.UndoAction();
                    ops.Add("undo");
                    continue;
                }
                if (kind == "redo")
                {
                    actions.RedoAction();
                    ops.Add("redo");
                    continue;
                }
                var path = paths[random.Next(paths.Length)];
                if (script != null) path = script[i].Split('|')[1];
                var bank = data.Containers.First(c => c.Path == path);
                Load(bank);
                if (bank.State != SoundLoadState.Loaded || bank.Entries.Count == 0)
                    continue;
                var index = random.Next(bank.Entries.Count);
                if (script != null) index = int.Parse(script[i].Split('|')[2]);
                var sound = bank.Entries[index];
                if (kind == "discard")
                {
                    ops.Add($"discard|{path}|{index}|ok");
                    if (data.Edits.Get(sound) != null)
                        actions.ExecuteAction(new ReplaceSoundAction(data.Edits, SoundEdits.KeyOf(sound), null));
                    continue;
                }
                string result;
                try
                {
                    var edit = SoundImport.Vanilla(data, sound, out var error);
                    if (edit != null)
                        actions.ExecuteAction(new ReplaceSoundAction(data.Edits, SoundEdits.KeyOf(sound), edit));
                    result = edit != null ? "ok" : "none";
                }
                catch
                {
                    result = "throws";
                }
                ops.Add($"revert|{path}|{index}|{result}");
            }
            var count = data.Edits.Count;
            if (count == 0)
            {
                rounds.Add(new { Ops = ops, Count = 0, Pending = Array.Empty<string>(), Affected = Array.Empty<string>(), Unsaved = new Dictionary<string, object>(), Ok = true, Saved = new Dictionary<string, string>(), After = new Dictionary<string, object>(), Unreadable = Array.Empty<string>() });
                continue;
            }
            data.MediaMap.EnsureBuilt().Wait();
            var pending = data.Edits.PendingFiles().ToArray();
            var affected = data.Containers.Where(data.Edits.Affects).Select(c => c.Path).ToArray();
            var languages = data.Edits.All.Keys.Select(k => k.Language).ToHashSet();
            var unreadable = data.MediaMap.UnreadableBanks.Where(c => languages.Contains(c.Language)).Select(c => c.Path).Order(StringComparer.Ordinal).ToArray();
            var unsaved = Opened(data, paths);
            var ok = data.Edits.SaveAll().Result;
            data.Edits.ApplySaved();
            var saved = Read(temp).Where(f => !f.Key.Contains("/.smithbox/") && !f.Key.EndsWith(".prev") && before.GetValueOrDefault(f.Key) != f.Value).ToDictionary();
            var after = Opened(data, paths);
            rounds.Add(new { Ops = ops, Count = count, Pending = pending, Affected = affected, Unsaved = unsaved, Ok = ok, Saved = saved, After = after, Unreadable = unreadable });
            if (!ok)
                break;
        }
        object reopened = null;
        if (rounds.Count > 0)
            reopened = Opened(Sounds(Open(one.Game, temp)), paths);
        return new
        {
            Game = ProjectUtils.GetGameDirectory(one.Game), one.Notes,
            Files = inputs, BankCount = data.Containers.Count, data.StreamedWemCount, List = list,
            Opened = opened, IndexCount = indexCount, Index = found, Finds = finds, Rounds = rounds, Reopened = reopened
        };
    }

    private static bool Exists(SoundData data, string path)
    {
        try { return data.ReadFile(path) != null; }
        catch { return false; }
    }

    private static Dictionary<string, string> Read(string temp) => Directory.GetFiles(temp, "*", SearchOption.AllDirectories)
        .Select(f => (Name: Path.GetRelativePath(temp, f).Replace('\\', '/'), Data: File.ReadAllBytes(f)))
        .OrderBy(f => f.Name, StringComparer.Ordinal).ToDictionary(f => f.Name, f => Convert.ToBase64String(f.Data));

    private static string Match(SoundMatch m) => $"{m.Label}|{m.SoundType}|{m.SoundId}|{SoundIndex.Command(m, false)}";

    private static Dictionary<string, object> Opened(SoundData data, string[] paths) => paths.ToDictionary(path => path, path => Opened(data, path));

    private static void Load(SoundContainer bank)
    {
        bank.BeginLoad();
        while (bank.State is SoundLoadState.Loading)
            Thread.Sleep(1);
    }

    private static object Opened(SoundData data, string path)
    {
        var bank = data.Containers.FirstOrDefault(c => c.Path == path) ?? throw new Exception($"{path} isn't listed");
        Load(bank);
        if (bank.State is SoundLoadState.Failed)
            return new { Failed = true, Status = bank.Error };

        string Status() => $"{bank.VanillaStatus} {string.Join(" ", bank.Entries.Select(bank.EntryStatus))}";
        var status = Status();
        for (int same = 0; same < 6; same++)
        {
            Thread.Sleep(3);
            var now = Status();
            if (now != status)
                (status, same) = (now, 0);
        }

        var isWwise = bank.Kind == SoundContainerKind.WwiseBank;
        string Read(SoundEntry e)
        {
            try { return Digest(e.Source.ReadBytes()); }
            catch (Exception x) { return "error " + x.GetType().Name; }
        }
        var plan = Plan(bank, SoundExportFormat.Wav);
        return new
        {
            bank.FormatInfo, bank.EventCount, bank.GeneratedCount, bank.FevInfo, bank.FileAlias, Status = status, bank.InProject,
            Sounds = bank.Entries.Select(e => string.Join("|", e.Index, e.MediaId, e.DisplayName, e.SourceFile, e.SoundType, e.SoundId, e.Alias, e.InnerFile, e.IsNotAudio ? "" : e.Codec, e.SampleRate,
                e.Channels, BitConverter.DoubleToInt64Bits(e.Seconds), e.SecondsApprox, e.LoopStart, e.LoopEnd, e.IsStreamed, e.StreamPath, e.SoundObjectCount, e.IsNotAudio, e.CanPlay,
                e.CanPlay ? e.Source.Name : "", e.CanPlay ? e.Source.Extension : "", e.CanPlay ? e.Source.Subsong : 0, e.CanPlay ? Read(e) : "",
                string.Join(",", e.PlayedBy.Select(p => p.Index).Order()))).ToArray(),
            Events = bank.Events.Select(e => string.Join("|", e.Index, e.Id, e.DisplayName, e.NameSource, e.SoundType, e.SoundId, e.Alias, e.PlayActions, e.StopActions, e.OtherActions, e.ExternalTargets,
                e.FromFev, e.LayerCount, e.LayersUnread, string.Join(",", e.SoundDefs), string.Join(",", e.Entries.Select(s => s.Index)))).ToArray(),
            PlayOrder = bank.Entries.Select(e => string.Join(",", e.PlayedBy.Select(p => p.Index))).ToArray(),
            Exported = plan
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

    #region Random projects

    private int N(int max) => _random.Next(max);
    private bool P(double chance) => _random.NextDouble() < chance;
    private T Pick<T>(IReadOnlyList<T> of) => of[N(of.Count)];
    private T Of<T>(params T[] of) => of[N(of.Length)];

    private sealed record Known(string Path, bool Sd);
    private static readonly Dictionary<ProjectType, (Known[] Banks, Known[] Wems)> Dictionaries = new();

    private static (Known[] Banks, Known[] Wems) Dict(ProjectType game)
    {
        if (Dictionaries.TryGetValue(game, out var known))
            return known;
        var temp = Directory.CreateTempSubdirectory("SoundDict").FullName;
        var entry = Open(game, temp);
        var all = entry.Locator.FileDictionary.Entries.Concat(entry.Locator.UnvalidatedFileDictionary.Entries).DistinctBy(e => e.Path.ToLowerInvariant())
            .Select(e => new Known(e.Path, e.Archive != null && e.Archive.StartsWith("sd"))).ToArray();
        Directory.Delete(temp, true);
        bool Ends(Known k, string end) => k.Path.EndsWith(end, StringComparison.OrdinalIgnoreCase);
        var banks = all.Where(k => Ends(k, ".bnk") || Ends(k, ".fsb") || k.Path.StartsWith("/sound/") && Ends(k, ".bnd")).ToArray();
        var wems = all.Where(k => Ends(k, ".wem") || Ends(k, ".fev") || Ends(k, ".fevbnd.dcx")).ToArray();
        return Dictionaries[game] = (banks, wems);
    }

    private static string InGame(string path) => "game" + path;
    private static string InProject(Known k) => "project" + (k.Sd ? "/sd" : "") + k.Path;

    private byte[] Damage(byte[] data, List<string> notes, string name)
    {
        var copy = (byte[])data.Clone();
        switch (N(5))
        {
            case 0:
                notes.Add($"cut {name}");
                return copy[..N(copy.Length)];
            case 1:
                notes.Add($"empty {name}");
                return [];
            case 2:
                notes.Add($"junk {name}");
                return Junk(N(200));
            default:
                var at = N(Math.Min(copy.Length, 400) - 4);
                notes.Add($"value at {at} of {name}");
                BitConverter.GetBytes(Of(0, -1, 1, 0x7FFFFFFF, 255, 4096, 70000)).CopyTo(copy, at);
                return copy;
        }
    }

    // Wwise

    private static uint[] _namedMedia;
    private static string[] _namedEvents;

    private static void LoadNames()
    {
        if (_namedMedia != null) return;
        var dir = Path.Join(Environment.CurrentDirectory, "Assets", "SOUND", "Wwise");
        _namedEvents = File.ReadAllLines(Path.Join(dir, "Events.txt")).Where(l => l.Length > 0 && l[0] != '#').ToArray();
        _namedMedia = File.ReadAllLines(Path.Join(dir, "Media.txt")).Where(l => l.Length > 0 && l[0] != '#').Select(l => uint.Parse(l.Split('\t')[0])).ToArray();
    }

    private sealed record Track(uint Id, uint Parent, (uint Media, int Stream, uint Plugin, int Size)[] Sources);

    private byte[] AnyWem()
    {
        int tag = Of(0xFFFF, 0xFFFF, 0x3040, 0x3041, 0x0001, 0xFFFE, 0x0002, 0x8311, 0x1234);
        return Wem(tag, Of(48000, 44100, 24000, 0), Of(1, 2, 6), Of(0, 480, 96000, 1234567), Of(10, 100, 300, 600, 1500));
    }

    private static uint PluginOf(byte[] wem) => WemWriter.PluginIdFor(wem) is var p && p != 0 ? p : 0x00040001;

    /// <summary>A bank with music tracks too.</summary>
    private byte[] WithTracks(byte[] bank, uint version, Track[] tracks)
    {
        if (tracks.Length == 0) return bank;
        // The HIRC chunk is the last one, before the tail
        int at = 0;
        while (Encoding.ASCII.GetString(bank, at, 4) != "HIRC") at += 8 + BitConverter.ToInt32(bank, at + 4);
        int size = BitConverter.ToInt32(bank, at + 4), count = BitConverter.ToInt32(bank, at + 8);
        var more = new List<byte[]>();
        foreach (var t in tracks)
        {
            var d = new Data().B(0).I(t.Sources.Length);
            foreach (var s in t.Sources)
                d.U(s.Plugin).B(s.Stream).U(s.Media).I(s.Size).B(0);
            d.I(0).I(0).D(Node(version, t.Parent));
            more.Add(Hirc(11, t.Id, d.Bytes));
        }
        var added = Concat([.. more]);
        var body = bank[(at + 12)..(at + 8 + size)];
        return Concat(bank[..at], new Data().T("HIRC").I(size + added.Length, count + tracks.Length).D(body).D(added).Bytes, bank[(at + 8 + size)..]);
    }

    private Case Wwise(string name)
    {
        LoadNames();
        var game = Of(ProjectType.ER, ProjectType.ER, ProjectType.NR, ProjectType.AC6, ProjectType.DB_NT);
        var (banks, wems) = Dict(game);
        uint version = game == ProjectType.DB_NT ? 150u : Of(135u, 135u, 150u, 120u);
        var notes = new List<string>();
        var files = new Dictionary<string, byte[]>();
        bool isDamaged = P(0.3);
        void Put(string path, byte[] data) => files[path] = isDamaged && data.Length > 8 && P(0.2) ? Damage(data, notes, path) : data;

        // The sounds that banks share. Those that are streamed have a file for some languages
        var byId = wems.Where(w => uint.TryParse(Path.GetFileNameWithoutExtension(w.Path), out _)).GroupBy(w => uint.Parse(Path.GetFileNameWithoutExtension(w.Path))).ToArray();
        var several = byId.Where(g => g.Count() > 1).ToArray();
        var pool = new List<uint>();
        var paths = new Dictionary<uint, List<Known>>();
        for (int i = Of(2, 3, 5, 8); i > 0; i--)
        {
            if (P(0.5) && byId.Length > 0)
            {
                var g = several.Length > 0 && P(0.6) ? Pick(several) : Pick(byId);
                pool.Add(g.Key);
                paths[g.Key] = g.ToList();
            }
            else
                pool.Add(P(0.6) ? Pick(_namedMedia) : (uint)_random.Next(1, 100000));
        }
        pool = pool.Distinct().ToList();
        // Files that only the project has
        if (P(0.3))
        {
            var id = Pick(pool);
            var own = new Known(Of($"/sd/enus/wem/{id % 100}/{id}.wem", $"/ja/wem/{id}.WEM", $"/wem/{id}.wem", $"/mod/{id}.wem"), false);
            (paths.TryGetValue(id, out var l) ? l : paths[id] = new()).Add(own);
        }
        var wemOf = pool.ToDictionary(id => id, id => AnyWem());
        foreach (var (id, l) in paths)
            foreach (var k in l)
            {
                var bytes = P(0.7) ? wemOf[id] : AnyWem();
                if (P(0.7)) Put(InGame(k.Path), bytes);
                if (P(0.45)) Put(InProject(k), P(0.15) ? bytes : AnyWem());
            }

        // The banks
        var picked = new List<Known>();
        int count = Of(1, 2, 3, 4, 6);
        while (picked.Count < count)
        {
            var roll = N(12);
            Known k;
            if (roll < 4 && picked.Count > 0)
            {
                var file = Path.GetFileName(Pick(picked).Path);
                var same = banks.Where(b => Path.GetFileName(b.Path).Equals(file, StringComparison.OrdinalIgnoreCase)).ToArray();
                k = same.Length > 1 ? Pick(same) : new Known(Of("/enus/", "/ja/", "/mod/", "/sd/mod/") + file, false);
            }
            else if (roll < 10)
            {
                var named = banks.Where(b => b.Path.Contains(Of("/cs_c", "/vc", "/aeg", "/cs_m", "/cs_", "enus", "ja", "eus", "/s1"), StringComparison.OrdinalIgnoreCase)).ToArray();
                k = Pick(named.Length > 0 ? named : banks);
            }
            else
                k = new Known(Of("/sd/cs_new.bnk", "/enus/Vc999.BNK", "/mod/eus/cs_c1000.bnk", "/sd/enus/cs_c9999.bnk", "/EUS/x.y.bnk", "/mod/.bnk", "/mod/1_a.bnk", "/mod/m10.bnk", "/mod/CS_M10_00.bnk", "/mod/s10_00_0030.bnk"), false);
            if (picked.All(p => !p.Path.Equals(k.Path, StringComparison.OrdinalIgnoreCase)))
                picked.Add(k);
            else if (P(0.2))
                count--;
        }
        var infoLines = new List<(string, string[])>();
        var numbers = new List<string>();
        foreach (var k in picked)
        {
            var stem = Path.GetFileNameWithoutExtension(k.Path);
            var digits = System.Text.RegularExpressions.Regex.Match(stem, @"\d{3,4}");
            var lead = digits.Success ? digits.Value : "8061";
            var letter = stem.Contains("vc", StringComparison.OrdinalIgnoreCase) ? "v" : Of("c", "s", "a", "m");
            string Number() => (lead + _random.Next(0, 100000).ToString("D5")).PadLeft(9, '0');
            var ids = pool.Where(_ => P(0.65)).ToList();
            byte[] GameWem(uint id) => k.Path.Contains("enus") && P(0.5) ? Changed(wemOf[id]) : wemOf[id];

            // Objects: which play what, and how
            var containers = new List<(uint, uint)>();
            for (uint c = 0; c < N(4); c++)
                containers.Add((2000 + c, c == 0 || P(0.3) ? 0 : 2000 + (uint)N((int)c + 1)));
            if (P(0.1) && containers.Count > 1) containers[0] = (2000, 2001);
            uint Parent() => containers.Count > 0 && P(0.7) ? Pick(containers).Item1 : Of(0u, 0u, 7777u);
            var objects = new List<Object>();
            var streams = new Dictionary<uint, int>();
            uint next = 1000;
            foreach (var id in ids)
                for (int i = Of(0, 1, 1, 1, 2); i > 0; i--)
                {
                    int stream = P(0.85) && streams.TryGetValue(id, out var before) ? before : paths.ContainsKey(id) ? Of(0, 1, 1, 2, 2) : Of(0, 0, 0, 0, 1, 2);
                    streams[id] = stream;
                    objects.Add(new(next++, id, stream, Parent(), P(0.9) ? PluginOf(wemOf[id]) : Of(0x00130001u, 0x12345u), Of(64, 1000, 4096)));
                }
            if (P(0.4)) objects.Add(new(next++, P(0.5) ? 0 : Pick(pool), 0, Parent(), Of(0x00640002u, 0x00650002u, 0x00660002u)));
            var tracks = new List<Track>();
            if (P(0.3))
                tracks.Add(new(next++, Parent(), pool.Where(_ => P(0.4)).Select(id => (id, Of(0, 1, 2), PluginOf(wemOf[id]), Of(64, 128))).ToArray()));

            // Media: whole ones, starts, data of plug-ins, nothing
            (uint, byte[])[] Media(bool isGame) => ids.Where(id => streams.GetValueOrDefault(id) != 2 && P(0.9) || P(0.1)).Concat(P(0.3) ? [(uint)N(500)] : []).Distinct().Select(id =>
            {
                if (P(0.05)) return (id, Array.Empty<byte>());
                if (P(0.05)) return (id, new Data().T("PLUG").Zeros(40).Bytes);
                var wem = wemOf.TryGetValue(id, out var w) ? isGame ? GameWem(id) : P(0.4) ? w : AnyWem() : AnyWem();
                return (id, streams.GetValueOrDefault(id) == 1 || P(0.1) ? wem[..Math.Min(wem.Length, Of(90, 120, 200, 500, wem.Length))] : wem);
            }).ToArray();

            var targets = objects.Select(o => o.Id).Concat(containers.Select(c => c.Item1)).Concat(tracks.Select(t => t.Id)).Append(424242u).ToArray();
            var names = new List<string>();
            foreach (var o in objects.Where(_ => P(0.3)))
                if (SoundNameRules.ParseSoundId(NameOf(o.Media)) is { } sid)
                    names.Add(SoundNameRules.EventName(Of("Play", "Stop"), sid.Type, sid.Id));
            for (int i = N(5); i > 0; i--)
                names.Add(N(6) switch { 0 => Pick(_namedEvents), 1 => _random.Next(1, int.MaxValue).ToString(), 2 => "Set_volume", 3 => $"Stop_{letter}{Number()}", _ => $"Play_{letter}{Number()}" });
            var events = names.Distinct().Select(n => (n, Enumerable.Range(0, Of(0, 1, 1, 1, 2, 3)).Select(_ => Pick(targets)).ToArray())).ToArray();
            foreach (var n in names)
                if (SoundNameRules.ParseSoundId(n) is { } sid) numbers.Add(sid.Id);
            infoLines.Add((stem, names.Where(n => !n.StartsWith("Stop_") || P(0.5)).Where(_ => P(0.9)).Concat(P(0.2) ? ["Play_s000000777"] : []).ToArray()));

            byte[] Make(bool isGame) => WithTracks(Bank(version, Media(isGame), [.. objects], [.. containers], events, P(0.5) ? new byte[N(40)] : null), version, [.. tracks]);
            bool isIn = P(0.9);
            byte[] own = Make(true);
            if (isIn) Put(InGame(k.Path), own);
            if (!isIn || P(0.55)) Put(P(0.95) ? InProject(k) : "project" + k.Path, P(0.1) ? own : Make(false));
        }
        if (P(0.3)) infoLines.Add(("cs_unknown", ["Play_s000806100", "Play_s000000777"]));
        if (infoLines.Count > 1 && P(0.4)) infoLines[0] = (infoLines[0].Item1, [.. infoLines[0].Item2, .. infoLines[1].Item2]);
        if (P(0.9))
            Put(P(0.9) ? Info : "project/sound/soundbanksinfo.mobnkinfo", BanksInfo([.. infoLines]));
        Aliases(files, game, numbers, picked.Select(k => Path.GetFileNameWithoutExtension(k.Path)).ToArray());
        return new(name, game, files, Searches(numbers), Finds(numbers), Of(1, 2, 3), notes);
    }

    private byte[] Changed(byte[] wem)
    {
        var copy = (byte[])wem.Clone();
        copy[^1] ^= 0x55;
        return copy;
    }

    private static Dictionary<uint, string> _mediaNames;
    private static string NameOf(uint id)
    {
        _mediaNames ??= File.ReadAllLines(Path.Join(Environment.CurrentDirectory, "Assets", "SOUND", "Wwise", "Media.txt")).Where(l => l.Contains('\t'))
            .Select(l => l.Split('\t')).DistinctBy(l => l[0]).ToDictionary(l => uint.Parse(l[0]), l => l[1]);
        return _mediaNames.TryGetValue(id, out var n) ? Path.GetFileNameWithoutExtension(n.Replace('\\', '/')) : "";
    }

    private string[] Searches(List<string> numbers)
    {
        var all = new List<string> { "a", "1", "Play_", "stop_", "ROAR", "ü", " ", "+5", "-5", "s000000777", "C1", "\t7 ", "0x10", "١٢٣٤٥٦" };
        foreach (var n in numbers.Distinct().Take(8))
            all.AddRange([n, n.PadLeft(9, '0')[..5], $"c{n.PadLeft(9, '0')}", $"Play_S{n.PadLeft(9, '0')}", $" {n}", $"V{n.PadLeft(9, '0')}b", $"{n}.wav"]);
        return all.Where(_ => P(0.6)).Distinct().ToArray();
    }

    private (long, int?)[] Finds(List<string> numbers) =>
        numbers.Append("777").Append("0").Append("-1").Distinct().Take(10).SelectMany(n => new (long, int?)[] { (long.Parse(n), null), (long.Parse(n), N(12)), (long.Parse(n), Of(-1, 99, 3)) }).ToArray();

    private void Aliases(Dictionary<string, byte[]> files, ProjectType game, List<string> numbers, string[] banks)
    {
        string Text(string s) => JsonSerializer.Serialize(s);
        string List(IEnumerable<(string Id, string Name)> of) => "[" + string.Join(",", of.Select(a => $"{{\"ID\":{Text(a.Id)},\"Name\":{Text(a.Name)},\"Tags\":[]}}")) + "]";
        string Any() => Of("Loud Roar", "roar of a door", "Äpfel ü", "straße", "", "a", "Play_ this", "  ", "x\"y", "Ω", null);
        if (P(0.8))
            files["project/.smithbox/Assets/Aliases/Sounds.json"] = Encoding.UTF8.GetBytes(List(numbers.Where(_ => P(0.7)).SelectMany(n => Of([n], [n], new[] { n, " " + n }, ["0" + n], [n + " ", "x" + n], ["+" + n])).Select(n => (n, Any()))));
        var keys = banks.Select(b => (Kind: SoundNameRules.BankAliasKey(b, out var id, out var prefix), Id: id, Prefix: prefix)).ToArray();
        foreach (var (kind, file) in new[] { (BankAliasKind.Character, "Characters"), (BankAliasKind.Asset, "Assets"), (BankAliasKind.Map, "MapNames") })
        {
            var of = keys.Where(k => k.Kind == kind && P(0.7)).ToArray();
            if (of.Length > 0)
                files[$"project/.smithbox/Assets/Aliases/{file}.json"] = Encoding.UTF8.GetBytes(List(of.SelectMany(k => kind == BankAliasKind.Map && P(0.6)
                    ? new[] { (k.Prefix + "05_00_00", Any()), (k.Prefix.ToUpperInvariant() + "01", Any()), (P(0.5) ? k.Id : k.Id.ToUpperInvariant(), Any()) } : [(P(0.5) ? k.Id : k.Id.ToUpperInvariant(), Any())])));
        }
    }

    // FMOD

    private (string Name, byte[] Data) AnyFsb(string number, List<string> names)
    {
        int count = Of(0, 1, 2, 3, 6);
        string Name() => N(8) switch
        {
            0 => "same", 1 => "", 2 when names.Count > 0 => Pick(names), 3 => $"X{number}{N(1000):D3}", 4 => $"c{number}{N(100000):D5}b", _ => $"c{number}{N(100000):D5}"
        } + Of("", "", ".wav", ".WAV");
        if (P(0.4))
        {
            var samples = Enumerable.Range(0, count).Select(_ => (Name(), Of(0, 40, 100), Of(0, 99))).ToArray();
            names.AddRange(samples.Select(s => s.Item1));
            return ("4", Fsb4(samples));
        }
        var five = Enumerable.Range(0, count).Select(_ => (Name(), Of(8, 9, 3), Of(1, 2), Of(0, 7, 48000))).ToArray();
        names.AddRange(five.Select(s => s.Item1));
        return ("5", Fsb5(five));
    }

    private static string Stem(string sample) => Path.GetFileNameWithoutExtension(sample.Replace('\\', '/'));

    private byte[] AnyFev(string[] banks, List<string> samples, List<string> numbers, string number, bool isOld)
    {
        string Case(string s) => P(0.2) ? s.ToUpperInvariant() : s;
        var defs = Enumerable.Range(0, Of(1, 1, 2, 3, 5)).Select(d => new Def($"/{number}/def{d}", Enumerable.Range(0, Of(1, 1, 2, 3)).Select(_ =>
            (Of("", "", "N:\\x\\", "a/b/") + Case(samples.Count > 0 && P(0.85) ? Stem(Pick(samples)) : "far") + ".wav", N(banks.Length + (isOld ? 0 : 1)), N(5))).ToArray())).ToArray();
        var events = Enumerable.Range(0, Of(0, 1, 2, 3, 6)).Select(e =>
        {
            var kind = Of("c", "c", "s", "v", "a", "k");
            var name = N(8) switch { 0 => $"{kind}0{number}{N(100000):D5}", 1 => $"{(Environment.GetEnvironmentVariable("UPPER") == "1" ? "C" : "c")}{number}{N(100000):D5}", 2 => "some_name", 3 when numbers.Count > 0 => kind + Pick(numbers).PadLeft(9, '0'), _ => $"{kind}{number}{N(100000):D5}" };
            var match = System.Text.RegularExpressions.Regex.Match(name, @"\d{9,10}");
            if (match.Success) numbers.Add(long.Parse(match.Value).ToString());
            return (name, Enumerable.Range(0, Of(0, 1, 1, 2, 3)).Select(_ => N(defs.Length)).ToArray());
        }).ToArray();
        return isOld ? Fev1(banks.Select(Case).ToArray(), defs, events) : Fev(banks.Select(Case).ToArray(), defs, events);
    }

    private Case Fmod(string name)
    {
        var game = Of(ProjectType.DS1, ProjectType.DS1R, ProjectType.DS1R, ProjectType.DS2, ProjectType.DS2S, ProjectType.DS3, ProjectType.BB, ProjectType.BB, ProjectType.SDT);
        var (banks, others) = Dict(game);
        var notes = new List<string>();
        var files = new Dictionary<string, byte[]>();
        bool isDamaged = P(0.3);
        void Put(string path, byte[] data) => files[path] = isDamaged && data.Length > 8 && P(0.2) ? Damage(data, notes, path) : data;
        // Those of the game, or one of the project's own
        void Place(string path, Func<byte[]> make)
        {
            var roll = N(10);
            var data = make();
            if (roll < 8) Put("game" + path, data);
            if (roll > 5) Put("project" + path, P(0.2) ? data : make());
        }
        bool isDs2 = game is ProjectType.DS2 or ProjectType.DS2S, isOldFev = game is ProjectType.DS1 or ProjectType.DS1R;
        var numbers = new List<string>();
        var samples = new Dictionary<string, List<string>>(StringComparer.OrdinalIgnoreCase);
        var picked = new List<string>();
        int count = Of(1, 2, 3, 4, 6);
        string[] languages = ["_ded", "_eng", "_ENG", "_enu", "_jaj", "_frf", "_xyz", "_thth"];
        while (picked.Count < count)
        {
            var roll = N(12);
            var path = Pick(banks).Path;
            var stem = Path.GetFileNameWithoutExtension(path);
            if (roll < 3 && picked.Count > 0)
                path = $"/sound/{Path.GetFileNameWithoutExtension(Pick(picked))}{Pick(languages)}.fsb";
            else if (roll == 3)
                path = $"/sound/{stem}{Pick(languages)}.fsb";
            else if (roll == 4)
                path = Of($"/sound/mod/{stem}.fsb", $"/sound/{stem}.FSB", $"/other/{stem}.fsb", $"/sound/{stem}x.bnd", $"/other/{stem}.bnd", $"/sound/{stem}.bnd.dcx", "/sound/fdlc_M10_01.fsb", "/sound/a.b.fsb", "/sound/.fsb");
            if (!picked.Contains(path, StringComparer.OrdinalIgnoreCase)) picked.Add(path);
        }
        string StemOf(string path) => Path.GetFileName(path) is var f && f.IndexOf('.') is var dot && dot > 0 ? f[..dot] : f;
        var stems = picked.Select(StemOf).Distinct().ToArray();
        string NumberOf(string stem) => (System.Text.RegularExpressions.Regex.Match(stem, @"\d{4}") is { Success: true } m ? m.Value : "0" + N(1000).ToString("D3"));
        foreach (var path in picked)
        {
            var stem = StemOf(path);
            var number = NumberOf(stem);
            var names = samples.TryGetValue(stem, out var l) ? l : samples[stem] = [];
            string[] Banks() => P(0.8) ? [stem, .. stems.Where(_ => P(0.3))] : [.. stems.Where(_ => P(0.5)), "another"];
            if (path.EndsWith(".fsb", StringComparison.OrdinalIgnoreCase))
            {
                byte[] Bank()
                {
                    var data = AnyFsb(number, names).Data;
                    return P(0.25) ? Encrypt(data, Of("FDPrVuT4fAFvdHJYAgyMzRF4EcBAnKg", "G0KTrWjS9syqF7vVD6RaVXlFD91gMgkC")) : data;
                }
                Place(path, Bank);
                if (P(0.65))
                    Place(path[..^4] + ".fev", () => AnyFev(Banks(), names, numbers, number, P(isOldFev ? 0.95 : 0.1)));
                else if (FevFile.LanguageBase(stem) is { } based && P(0.7))
                    Place($"{path[..(path.LastIndexOf('/') + 1)]}{based}.fev", () => AnyFev([based, .. stems.Where(_ => P(0.3))], names, numbers, number, false));
            }
            else
            {
                byte[] Make()
                {
                    var inner = new List<(string, byte[])>();
                    for (int i = Of(0, 1, 1, 1, 2, 3); i > 0; i--)
                    {
                        var data = AnyFsb(number, names).Data;
                        inner.Add((Of("", "", "sound\\", "a/b/") + stem + Of("", "", "b", "2") + Of(".fsb", ".fsb", ".FSB"), P(0.1) ? Encrypt(data, "FDPrVuT4fAFvdHJYAgyMzRF4EcBAnKg") : data));
                    }
                    for (int i = game == ProjectType.DS2 ? Of(0, 1, 1, 1, 2) : Of(0, 0, 0, 1); i > 0; i--)
                        inner.Insert(N(inner.Count + 1), (Of("", "x\\") + stem + Of(".fev", ".FEV"), AnyFev(Banks(), names, numbers, number, P(0.5))));
                    if (P(0.2)) inner.Add(("readme.txt", Junk(10)));
                    return P(0.5) ? Binder3([.. inner]) : Binder4(P(0.4) ? DCX.Type.DCX_DFLT_10000_24_9 : DCX.Type.None, [.. inner]);
                }
                Place(path, Make);
            }
        }
        // Projects for several banks
        var all = samples.Values.SelectMany(s => s).ToList();
        if (isDs2)
        {
            if (P(0.8))
            {
                var path = others.Where(o => o.Path.Contains(".fevbnd")).Select(o => o.Path).FirstOrDefault() ?? "/sound/mine.fevbnd.dcx";
                Place(path, () => Binder4(P(0.7) ? DCX.Type.DCX_DFLT_10000_24_9 : DCX.Type.None, [.. Enumerable.Range(0, Of(1, 2, 3)).Select(i =>
                    ($"{Of("", "fev\\")}shared{i}.fev", AnyFev([.. stems.Where(_ => P(0.6)), "zz"], all, numbers, NumberOf(Pick(stems)), P(0.1))))]));
            }
        }
        else
        {
            var fevs = others.Where(o => o.Path.EndsWith(".fev")).Select(o => o.Path).ToArray();
            for (int i = Of(0, 1, 2, 3); i > 0; i--)
            {
                var path = P(0.7) && fevs.Length > 0 ? Pick(fevs) : Of("/sound/mine.fev", "/sound/Second.FEV", "/other/z.fev");
                if (isOldFev && P(0.5)) path = Of("/sound/frpg.fev", "/sound/fdlc.fev");
                Place(path, () => AnyFev([.. stems.Where(_ => P(0.6)), "zz"], all, numbers, NumberOf(Pick(stems)), P(isOldFev ? 0.95 : 0.1)));
            }
        }
        numbers = numbers.OrderBy(_ => N(1000)).ToList();
        Aliases(files, game, numbers.Take(12).ToList(), stems);
        return new(name, game, files, Searches(numbers), Finds(numbers), 0, notes);
    }

    #endregion

    private const string Info = "game/sound/soundbanksinfo.mobnkinfo";

    #region Hand-made projects, for what was found by reading

    private static readonly Dictionary<string, string[][]> Scripts = new();

    private static byte[] Patch(byte[] data, string chunk, int at, int value)
    {
        var copy = (byte[])data.Clone();
        int pos = 0;
        while (Encoding.ASCII.GetString(copy, pos, 4) != chunk) pos += 8 + BitConverter.ToInt32(copy, pos + 4);
        BitConverter.GetBytes(value).CopyTo(copy, pos + 8 + at);
        return copy;
    }

    private IEnumerable<Case> Hand()
    {
        byte[] W(int size, int samples = 96000) => Wem(0xFFFF, 48000, 2, samples, size);
        Case Make(string name, ProjectType game, Dictionary<string, byte[]> files, int rounds = 0, string[] searches = null, (long, int?)[] finds = null, params string[] notes)
            => new(name, game, files, searches ?? [], finds ?? [], rounds, notes.ToList());
        var info = BanksInfo(("cs_main", ["Play_s000806100"]));

        // One media number twice in the index of a bank
        {
            var bank = Bank(135, [(11, W(100)), (11, W(300)), (12, W(50))], [new(1000, 11, 0, 0), new(1001, 12, 0, 0)], [], [("Play_s000806100", [1000u])]);
            yield return Make("w9001", ProjectType.ER, new() { ["game/cs_main.bnk"] = bank, [Info] = info }, 0, null, null, "media 11 twice in DIDX");
        }
        // A sound that is partly behind the end of the file, and one that is wholly
        {
            var bank = Bank(135, [(11, W(100)), (12, W(50))], [new(1000, 11, 0, 0), new(1001, 12, 0, 0)], [], [("Play_s000806100", [1000u])]);
            yield return Make("w9002", ProjectType.ER, new() { ["game/cs_main.bnk"] = Patch(bank, "DIDX", 20, 100000), [Info] = info }, 0, null, null, "size of media 12 too large");
            yield return Make("w9003", ProjectType.ER, new() { ["game/cs_main.bnk"] = Patch(bank, "DIDX", 16, 100000), [Info] = info }, 0, null, null, "offset of media 12 too large");
        }
        // Two sounds, one for a language, with the same streamed file
        {
            var game = W(400);
            var own = W(900);
            byte[] B(byte[] start, int size) => Bank(135, [(500, start[..120])], [new(1000, 500, 2, 0, 0x00040001, size)], [], [("Play_s000806100", [1000u])]);
            Scripts["w9004"] = [["revert|/cs_main.bnk|0", "revert|/enus/cs_c3208.bnk|0"]];
            yield return Make("w9004", ProjectType.ER, new()
            {
                ["game/cs_main.bnk"] = B(game, game.Length), ["game/enus/cs_c3208.bnk"] = B(game, game.Length), ["game/wem/50/500.wem"] = game,
                ["project/sd/cs_main.bnk"] = B(own, own.Length), ["project/sd/enus/cs_c3208.bnk"] = B(own, own.Length), ["project/wem/50/500.wem"] = own, [Info] = info
            }, 1, null, null, "one streamed file for two languages");
        }
        // The bank is changed by another program after it was opened: the sound isn't in it any more
        {
            var with = Bank(135, [(11, W(100)), (12, W(50))], [new(1000, 11, 0, 0), new(1001, 12, 0, 0)], [], [("Play_s000806100", [1000u])]);
            var without = Bank(135, [(12, W(50))], [new(1001, 12, 0, 0)], [], [("Play_s000806100", [1001u])]);
            var ownWith = Bank(135, [(11, W(500)), (12, W(50))], [new(1000, 11, 0, 0), new(1001, 12, 0, 0)], [], [("Play_s000806100", [1000u])]);
            Scripts["w9005"] = [[$"write|project/sd/cs_main.bnk|{Convert.ToBase64String(without)}", "revert|/cs_main.bnk|0"]];
            yield return Make("w9005", ProjectType.ER, new() { ["game/cs_main.bnk"] = with, ["project/sd/cs_main.bnk"] = ownWith, [Info] = info }, 1, null, null, "the project's bank loses the sound while it is open");
        }
        // The same event in three shared projects
        {
            byte[] Shared(string bank, string ev) => Fev([bank], [new($"/def", ("a.wav", 0, 0))], (ev, [0]));
            yield return Make("f9006", ProjectType.BB, new()
            {
                ["game/sound/sprj_c1000.fsb"] = Fsb5(("a", 9, 1, 100)), ["game/sound/sprj_c1010.fsb"] = Fsb5(("a", 9, 1, 100)),
                ["project/sound/sprj_a.fev"] = Shared("sprj_c1000", "c100000001"), ["project/sound/sprj_b.fev"] = Shared("sprj_c1010", "c100000002"), ["project/sound/sprj_c.fev"] = Shared("sprj_c1000", "c100000002"),
            }, 0, ["100000002", "c1"], [(100000002, null)], "c100000002 in two shared projects");
        }
        // An event with the number 0
        {
            yield return Make("f9007", ProjectType.BB, new() { ["game/sound/sprj_c1000.fsb"] = Fsb5(("c000000000", 9, 1, 100)), ["game/sound/sprj_c1000.fev"] = Fev(["sprj_c1000"], [new("/def", ("c000000000.wav", 0, 0))], ("c000000000", [0])) },
                0, ["0", "c000000000"], [(0, null), (0, 1), (-1, null)], "an event with the number 0");
        }
        // A capital letter
        {
            yield return Make("f9008", ProjectType.BB, new() { ["game/sound/sprj_c1000.fsb"] = Fsb5(("C100000001", 9, 1, 100)), ["game/sound/sprj_c1000.fev"] = Fev(["sprj_c1000"], [new("/def", ("C100000001.wav", 0, 0))], ("C100000001", [0]), ("c100000002", [0])) },
                0, ["100000001", "c1"], [(100000001, null)], "C100000001 as the name of an event");
        }
        // Dark Souls II: two banks of one name in a binder
        {
            yield return Make("f9009", ProjectType.DS2S, new() { ["game/sound/frpg2_c1000.bnd"] = Binder4(DCX.Type.None, ("a\\frpg2_c1000.fsb", Fsb5(("one", 9, 1, 100))), ("b\\frpg2_c1000.fsb", Fsb5(("two", 9, 2, 200), ("three", 9, 2, 200)))) },
                0, [], [], "two .fsb of one name");
        }
        // A sound that two banks have whole, though it is streamed as well. The project's version is shorter than the game's
        {
            var (game, own) = (W(900), W(400));
            byte[] B(byte[] wem) => Bank(135, [(500, wem)], [new(1000, 500, 1, 0, 0x00040001, wem.Length)], [], [("Play_s000806100", [1000u])]);
            Scripts["w9011"] = [["revert|/cs_main.bnk|0"]];
            yield return Make("w9011", ProjectType.ER, new()
            {
                ["game/cs_main.bnk"] = B(game), ["game/cs_smain.bnk"] = B(game), ["game/wem/50/500.wem"] = game,
                ["project/sd/cs_main.bnk"] = B(own), ["project/sd/cs_smain.bnk"] = B(own), ["project/wem/50/500.wem"] = own, [Info] = info
            }, 1, null, null, "whole in two banks and streamed");
        }
        // Event names with two banks for all languages in several folders and a wem whose folder has the name of a language
        {
            var streamed = Bank(135, [], [new(1000, 500, 1, 0)], [], [("Play_s000806100", [1000u])]);
            yield return Make("w9010", ProjectType.ER, new()
            {
                ["game/enus/cs_c3208.bnk"] = streamed, ["game/cs_main.bnk"] = streamed, ["project/ja/vc100.bnk"] = streamed, ["project/JA/wem/50/500.wem"] = W(100), ["project/frfr/500.wem"] = W(200), ["project/mod/500.wem"] = W(300), [Info] = info
            }, 0, null, null, "streamed file by language");
        }
    }

    #endregion
}
