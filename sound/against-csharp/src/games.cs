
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
}
