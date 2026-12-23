using SoulsFormats;
using StudioCore.Editors.EsdEditor;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;

namespace Smithbox.Parity.EsdDlseEddFixtures;

/// <summary>
/// Demon's Souls ESDs as the ESD Editor sees them, before and after changes, and how ESDs are put into a binder and named.
/// Bytes are in hex. Entries of binders have a / before the file name, since C# takes no other separator on Linux.
/// </summary>
public sealed class EsdDlseEdd : IFixtureGenerator
{
    public string Crate => "sb-fx";

    private Fixtures Fixtures;
    private Random Random;

    public void Generate(Fixtures fixtures)
    {
        Fixtures = fixtures;
        Convert();
        Binders();
        Names();
        NewFiles();
    }

    #region Conversion

    private void Convert()
    {
        Random = new Random(20);
        foreach (var (name, make) in new (string, Func<ESDDLSE>)[] { ("machines", () => NewFile(3)), ("nested", Nested), ("shared", SharedByMachines), ("mixed", Mixed) })
            Fixtures.Bytes($"esd/{name}.bin", make().Write());

        var folders = new[] { "ffxdlse_esd", "esd" };
        var files = folders.SelectMany(f => Directory.GetFiles(Path.Join(Fixtures.Directory, f), "*.bin").Order(StringComparer.Ordinal).Select(p => $"{f}/{Path.GetFileName(p)}")).ToList();
        var cases = new List<object>();
        foreach (var file in files)
        {
            var data = File.ReadAllBytes(Path.Join(Fixtures.Directory, file));
            var dlse = ESDDLSE.Read(data);
            var estimate = EsdDlseConvert.EstimateHeaderA(dlse);
            ESD esd;
            EsdDlseSource source;
            try
            {
                esd = EsdDlseConvert.ToEsd(dlse, out source);
            }
            catch (NotSupportedException e)
            {
                cases.Add(new { file, estimate, refused = e.Message });
                continue;
            }
            cases.Add(new
            {
                file,
                estimate,
                esd = new Dump(source, esd).Value,
                written = Hex(EsdDlseConvert.FromEsd(esd, source).Write()),
                as_new = Hex(EsdDlseConvert.FromEsd(esd, null).Write())
            });
        }
        Lines("esd/convert.json", cases);

        cases = [];
        foreach (var file in new[] { "ffxdlse_esd/random2.bin", "ffxdlse_esd/random_host_events0.bin", "esd/machines.bin", "esd/nested.bin", "esd/shared.bin" })
        {
            for (int i = 0; i < 12; i++)
                Edited(file, esd =>
                {
                    for (int edits = 1 + i; edits > 0; edits--)
                        Edit(esd, i % 4 == 3);
                });
        }
        // The other places of the command stay as they are
        Edited("esd/shared.bin", esd => esd.StateGroups[1][0].EntryCommands[0].CommandID++);
        Edited("esd/nested.bin", esd => esd.StateGroups[1][int.MinValue - 1L] = new());
        Edited("esd/shared.bin", esd =>
        {
            var state = esd.StateGroups[1][0];
            state.Conditions[0].TargetState = 7;
            state.Conditions[1].Subconditions.AddRange([new(8, [1]), new(9, [1])]);
            esd.StateGroups[1][2] = new() { Conditions = [state.Conditions[0]] };
            esd.StateGroups[2][0].Conditions.Add(state.Conditions[0]);
        });
        Lines("esd/edited.json", cases);

        void Edited(string file, Action<ESD> edit)
        {
            var dlse = ESDDLSE.Read(File.ReadAllBytes(Path.Join(Fixtures.Directory, file)));
            var esd = EsdDlseConvert.ToEsd(dlse, out var source);
            edit(esd);
            var problems = EsdDlseConvert.Problems(esd);
            string written = null, refused = null;
            try
            {
                written = Hex(EsdDlseConvert.FromEsd(esd, source).Write());
            }
            catch (InvalidOperationException e)
            {
                refused = e.Message;
            }
            cases.Add(new
            {
                file,
                esd = new Dump(source, esd).Value,
                problems = problems.Select(p => new { kind = p.Kind.ToString(), machine = p.Machine, state = p.State, detail = p.Detail, text = p.ToString() }),
                can_hold_subconditions = Conditions(esd).Select(EsdDlseConvert.CanHoldSubconditions),
                written,
                refused
            });
        }
    }

    /// <summary>As the original files are: conditions with subconditions of their own, and commands that are shared</summary>
    private ESDDLSE NewFile(int machines)
    {
        var esd = new ESD(false, 1);
        for (int m = 0; m < machines; m++)
        {
            var group = new Dictionary<long, ESD.State>();
            esd.StateGroups[m * 7 + 1] = group;
            for (int s = 0; s < 4; s++)
                group[s * 10] = new ESD.State();
            foreach (var state in group.Values)
            {
                state.EntryCommands.AddRange(Many(3, Command));
                state.ExitCommands.AddRange(Many(2, Command));
                state.Conditions.AddRange(Many(4, () => NewCondition(group, 2)));
            }
        }
        var file = EsdDlseConvert.FromEsd(esd, null);
        file.HeaderA = 0x1234;
        file.TailValue = [1, 2, 3, 4, 5, 6, 7, 8];
        foreach (var map in file.Maps)
        {
            map.Transitions.Reverse();
            foreach (var state in map.States.Where(s => s.EntryEvents.Count > 0))
                state.ExitEvents.Add(map.States[0].EntryEvents.FirstOrDefault() ?? state.EntryEvents[0]);
        }
        return file;
    }

    private static ESDDLSE Nested()
    {
        var end = new ESDDLSE.MapState { Id = 9 };
        var last = new ESDDLSE.Transition { Evaluator = [3], Target = end };
        ESDDLSE.Transition Around(params ESDDLSE.Transition[] subconditions) => new()
        {
            Evaluator = [(byte)subconditions.Length],
            Target = subconditions[0],
            PassEvents = [.. subconditions.Skip(1).Select(s => new ESDDLSE.HostEvent { Target = s }), new ESDDLSE.HostEvent()]
        };
        var inner = Around(last, Around(last), last);
        var circle = Around(inner, last);
        circle.PassEvents.Insert(1, new ESDDLSE.HostEvent { Target = circle });
        var start = new ESDDLSE.MapState { Id = 0, Transitions = [circle, inner, circle] };
        // The header value starts from 0 again when it grows
        return new() { HeaderA = uint.MaxValue - 3, Maps = [new() { Id = 1, Initial = start, States = [start, end], Transitions = [last, circle, new() { Evaluator = [7] }] }] };
    }

    /// <summary>A list of subconditions that a command is in</summary>
    private static ESDDLSE Mixed()
    {
        var state = new ESDDLSE.MapState { Id = 0 };
        var last = new ESDDLSE.Transition { Evaluator = [1], Target = state };
        state.Transitions = [new() { Evaluator = [2], Target = last, PassEvents = [new ESDDLSE.ExternalEvent(), new ESDDLSE.HostEvent()] }];
        return new() { Maps = [new() { Id = 1, Initial = state, States = [state] }] };
    }

    /// <summary>Two machines with the same transitions, which they list in another order</summary>
    private static ESDDLSE SharedByMachines()
    {
        var command = new ESDDLSE.ExternalEvent { CommandId = 4, Args = [[1], [], [2, 3]] };
        var a = new ESDDLSE.Transition { Evaluator = [1], PassEvents = [command] };
        var b = new ESDDLSE.Transition { Evaluator = [2], PassEvents = [command, command] };
        ESDDLSE.Map Machine(int id, params ESDDLSE.Transition[] transitions)
        {
            var state = new ESDDLSE.MapState { Id = 0, Transitions = [a, b], EntryEvents = [command] };
            return new() { Id = id, Initial = state, States = [state], Transitions = [.. transitions] };
        }
        return new() { HeaderA = 500, Maps = [Machine(1, b, a), Machine(2, b, a), Machine(3, a)] };
    }

    private ESD.CommandCall Command() => new(1, Random.Next(200), [.. Many(6, Expression)]);

    private byte[] Expression()
    {
        var bytes = new byte[Random.Next(1, 6)];
        Random.NextBytes(bytes);
        return bytes;
    }

    private ESD.Condition NewCondition(Dictionary<long, ESD.State> group, int depth)
    {
        var condition = new ESD.Condition { Evaluator = Expression() };
        if (depth > 0 && Chance(0.3))
        {
            condition.Subconditions.Add(NewCondition(group, depth - 1));
            condition.Subconditions.AddRange(Many(3, () => NewCondition(group, depth - 1)));
            return condition;
        }
        condition.PassCommands.AddRange(Many(2, Command));
        if (Chance(0.8))
            condition.TargetState = Any(group.Keys);
        return condition;
    }

    private void Edit(ESD esd, bool withProblems)
    {
        if (esd.StateGroups.Count == 0)
        {
            esd.StateGroups[1] = new() { [0] = new() };
            return;
        }
        var id = Any(esd.StateGroups.Keys);
        var group = esd.StateGroups[id];
        if (group.Count == 0)
        {
            group[Random.Next(5)] = new();
            return;
        }
        var state = Any(group.Values);
        var conditions = Conditions(esd);
        var lists = esd.StateGroups.Values.SelectMany(g => g.Values).SelectMany(s => new[] { s.EntryCommands, s.ExitCommands }).Concat(conditions.Select(c => c.PassCommands)).ToList();
        var commands = lists.Where(l => l.Count > 0).ToList();

        switch (Random.Next(withProblems ? 24 : 17))
        {
            case 0:
                // What leads to it is left as it is, which is a problem
                if (withProblems) group.Remove(Any(group.Keys));
                break;
            case 1: group[Random.Next(1000)] = new() { EntryCommands = Many(2, Command) }; break;
            case 2: state.Conditions.Insert(Random.Next(state.Conditions.Count + 1), NewCondition(group, 2)); break;
            case 3: if (state.Conditions.Count > 0) state.Conditions.RemoveAt(Random.Next(state.Conditions.Count)); break;
            case 4: if (state.Conditions.Count > 0) Any(group.Values).Conditions.Add(Any(state.Conditions)); break;
            case 5: state.Conditions.Reverse(); break;
            case 6: if (conditions.Count > 0) Any(conditions).Evaluator = Expression(); break;
            case 7: Any(lists).Add(Command()); break;
            case 8: if (commands.Count > 0) Any(commands).RemoveAt(0); break;
            case 9: if (commands.Count > 0) Any(commands).Reverse(); break;
            case 10:
                // To another place, where it still is the same command
                if (commands.Count > 0)
                {
                    var from = Any(commands);
                    var moved = from[0];
                    from.RemoveAt(0);
                    state.EntryCommands.Add(moved);
                }
                break;
            case 11:
                if (commands.Count > 0)
                {
                    var command = Any(Any(commands));
                    if (command.Arguments.Count > 0) command.Arguments[0] = Expression();
                    else command.CommandID++;
                }
                break;
            case 12: esd.StateGroups[Random.Next(100)] = new() { [0] = new() { ExitCommands = Many(2, Command) } }; break;
            case 13: if (esd.StateGroups.Count > 1) esd.StateGroups.Remove(id); break;
            case 14: if (conditions.Count > 0 && Any(conditions) is { Subconditions.Count: > 0 } parent) parent.Subconditions.RemoveAt(0); break;
            case 15: if (conditions.Count > 0 && Any(conditions) is { Subconditions.Count: > 0 } other) other.Subconditions.Insert(0, NewCondition(group, 1)); break;
            case 16:
                // The machine goes to the end of the file. Taken out and added again, it would be back at its place
                esd.StateGroups = esd.StateGroups.OrderBy(g => g.Key == id).ToDictionary();
                break;
            case 17: state.WhileCommands.Add(Command()); break;
            case 18: Any(lists).Add(new ESD.CommandCall(Any(new[] { 5, 6, 7 }), 3)); break;
            case 19: Any(lists).Add(new ESD.CommandCall(1, 3, [.. Enumerable.Repeat(new byte[] { 0x41 }, 9)])); break;
            case 20: group[(long)int.MaxValue + Random.Next(2)] = new(); break;
            case 21: esd.StateGroups[(long)int.MinValue - Random.Next(2)] = new(); break;
            case 22: if (conditions.Count > 0) Any(conditions).Subconditions.Add(NewCondition(group, 1)); break;
            case 23: if (conditions.Count > 0) Any(conditions).TargetState = 12345; break;
        }
    }

    /// <summary>Each once, as they are reached</summary>
    private static List<ESD.Condition> Conditions(ESD esd)
    {
        var found = new OrderedDictionary<ESD.Condition, int>(ReferenceEqualityComparer.Instance);
        void Add(ESD.Condition condition)
        {
            if (found.TryAdd(condition, 0))
                condition.Subconditions.ForEach(Add);
        }
        foreach (var state in esd.StateGroups.Values.SelectMany(g => g.Values))
            state.Conditions.ForEach(Add);
        return [.. found.Keys];
    }

    /// <summary>The conditions of the source come first, as the program numbers them, then others as they are reached</summary>
    private sealed class Dump
    {
        public readonly object Value;
        private readonly Dictionary<ESD.Condition, ESDDLSE.Transition> ConditionOrigin;
        private readonly Dictionary<ESD.CommandCall, ESDDLSE.ExternalEvent> CommandOrigin;
        private readonly Numbers Numbers;

        public Dump(EsdDlseSource source, ESD esd)
        {
            ConditionOrigin = Field<Dictionary<ESD.Condition, ESDDLSE.Transition>>(source, "ConditionOrigin");
            CommandOrigin = Field<Dictionary<ESD.CommandCall, ESDDLSE.ExternalEvent>>(source, "CommandOrigin");
            Numbers = new Numbers(source.Original);
            var conditions = ConditionOrigin.Keys.Concat(Conditions(esd)).Distinct<ESD.Condition>(ReferenceEqualityComparer.Instance).ToList();
            int[] Ids(List<ESD.Condition> list) => [.. list.Select(c => conditions.FindIndex(o => ReferenceEquals(c, o)))];
            Value = new
            {
                groups = esd.StateGroups.Select(g => new
                {
                    id = g.Key,
                    states = g.Value.Select(s => new
                    {
                        id = s.Key,
                        conditions = Ids(s.Value.Conditions),
                        entry = Commands(s.Value.EntryCommands),
                        exit = Commands(s.Value.ExitCommands),
                        @while = Commands(s.Value.WhileCommands)
                    })
                }),
                conditions = conditions.Select(c => new
                {
                    origin = ConditionOrigin.TryGetValue(c, out var t) ? Numbers.Transitions[t] : (int?)null,
                    target = c.TargetState,
                    pass = Commands(c.PassCommands),
                    subconditions = Ids(c.Subconditions),
                    evaluator = Hex(c.Evaluator)
                })
            };
        }

        private IEnumerable<object> Commands(List<ESD.CommandCall> commands) => commands.Select(c => new
        {
            origin = CommandOrigin.TryGetValue(c, out var e) ? Numbers.Events[e] : (int?)null,
            bank = c.CommandBank,
            id = c.CommandID,
            args = c.Arguments.Select(a => Hex(a))
        });

        private static T Field<T>(EsdDlseSource source, string name) =>
            (T)typeof(EsdDlseSource).GetField(name, BindingFlags.Instance | BindingFlags.NonPublic).GetValue(source);
    }

    /// <summary>The places of the objects in the lists of the program, which are in the order of the file</summary>
    private sealed class Numbers
    {
        public readonly Dictionary<object, int> Transitions = new(ReferenceEqualityComparer.Instance);
        public readonly Dictionary<object, int> Events = new(ReferenceEqualityComparer.Instance);
        private readonly HashSet<object> States = new(ReferenceEqualityComparer.Instance);
        private readonly List<ESDDLSE.ITarget> Targets = [];

        public Numbers(ESDDLSE file)
        {
            foreach (var map in file.Maps)
            {
                Add(map.Initial);
                map.States.ForEach(Add);
                map.Transitions.ForEach(Add);
            }
            for (int i = 0; i < Targets.Count; i++)
                Add(Targets[i]);
        }

        private void Add(ESDDLSE.ITarget target)
        {
            if (target is ESDDLSE.MapState state && States.Add(state))
            {
                state.Transitions.ForEach(Add);
                state.EntryEvents.ForEach(Add);
                state.ExitEvents.ForEach(Add);
            }
            else if (target is ESDDLSE.Transition transition && Transitions.TryAdd(transition, Transitions.Count))
            {
                Targets.Add(transition.Target);
                transition.PassEvents.ForEach(Add);
            }
        }

        private void Add(ESDDLSE.Event e)
        {
            if (Events.TryAdd(e, Events.Count) && e is ESDDLSE.HostEvent host)
                Targets.Add(host.Target);
        }
    }

    #endregion

    #region Binders

    private void Binders()
    {
        Random = new Random(21);
        var cases = new List<object>();
        const string folder = @"N:\GR\data\INTERROOT_win64\script\talk\m10_00_00_00\/";
        string[] names = ["t100.esd", "t200.esd", "T300.ESD", "t301.esd", "t50.esd", "a.esd", "É.esd", "z\uFF01.esd", "z\U00010400.esd", "m10_00_00_00.esd"];
        for (int i = 0; i < 80; i++)
        {
            var esds = i == 0 ? [] : names.Where(_ => Chance(0.5)).ToList();
            esds.Sort(string.CompareOrdinal);
            if (Chance(0.2))
                esds.Reverse();
            var id = Any(new[] { 1, 100, 5000, -3 });
            var files = esds.Select(n => new BinderFile((SoulsFormats.Binder.FileFlags)Random.Next(2, 5), id++, folder + n, Encoding.ASCII.GetBytes("old " + n.Length)) { CompressionType = DCX.Type.Zlib }).ToList();
            if (Chance(0.2) && files.Count > 1)
                files[^1].ID += 5;
            for (int others = Random.Next(3); others > 0; others--)
                files.Insert(Random.Next(files.Count + 1), new BinderFile(SoulsFormats.Binder.FileFlags.Flag1, Random.Next(6000), others == 1 ? null : folder + $"other{others}.bin", new byte[] { 1 }));

            var wanted = esds.Where(_ => Chance(0.8)).Select(n => (Name: Chance(0.2) ? n.ToLowerInvariant() : n, Bytes: Chance() ? null : Encoding.ASCII.GetBytes("new " + n.Length))).ToList();
            foreach (var name in names.Concat(["t150.esd", "zz.esd"]).Except(esds))
                if (Chance(0.2))
                    wanted.Add((name, Chance(0.03) ? null : Encoding.ASCII.GetBytes("added")));
            if (Chance(0.05) && wanted.Count > 0)
                wanted.Add((wanted[0].Name.ToUpperInvariant(), null));
            Applied(files, wanted, Chance(0.3) ? (Any(new[] { "m10_00_00_00", "M10_00_00_00", "talk", "nothing" }), "m60_45_36_00") : null);
        }

        BinderFile Old(string name, int id) => new(SoulsFormats.Binder.FileFlags.Flag2, id, folder + name, "old"u8.ToArray());
        (string, byte[]) New(string name) => (name, "new"u8.ToArray());
        // IDs start at the lowest number after the highest
        Applied([Old("b.esd", int.MaxValue), Old("a.esd", 5)], [("a.esd", null), ("b.esd", null), New("c.esd")]);
        Applied([Old("b.esd", int.MaxValue - 1), Old("a.esd", 5)], [("a.esd", null), ("b.esd", null), New("c.esd"), New("d.esd")]);
        Applied([Old("a.esd", int.MaxValue), Old("b.esd", int.MinValue)], [("a.esd", null), New("c.esd")]);
        // None of the old files is left
        Applied([Old("b.esd", 7), Old("a.esd", 3)], [New("d.esd"), New("c.esd")]);
        Lines("esd/binders.json", cases);

        void Applied(List<BinderFile> files, List<(string Name, byte[] Bytes)> wanted, (string, string)? retarget = null)
        {
            var binder = new BND4 { Files = files };
            object Dump(List<BinderFile> list) => list.Select(f => new { flags = (int)f.Flags, id = f.ID, name = f.Name, text = Encoding.ASCII.GetString(f.Bytes.Span) }).ToList();
            var before = Dump(files);
            var canonical = EsdBinderEntries.IsCanonical(files.Where(EsdBinderEntries.IsEsd).ToList());
            var error = EsdBinderEntries.Apply(binder, wanted, retarget);
            cases.Add(new
            {
                before,
                canonical,
                wanted = wanted.Select(w => new { name = w.Name, text = w.Bytes == null ? null : Encoding.ASCII.GetString(w.Bytes) }),
                from = retarget?.Item1,
                to = retarget?.Item2,
                error,
                after = error == null ? Dump(binder.Files) : null
            });
        }
    }

    private void Names()
    {
        string[] names = ["t100", "T100", "t", "t0099", "t099999", "t9223372036854775807", "t9223372036854775806", "t9223372036854775808", "t-5", "t+5", "t 5", "t5 ", "t5\0", "t٣", "tx", "t\u00A05", "t9223372036854775800", "x",
            "m10_00_00_00", "M10_00_00_00", "m10_00_00_0", "m10_00_00_000", "m10_00_00_00\n", "m٣٣_00_00_00", "enemy", "enemy_copy", "ENEMY_COPY2", "a-b", "a b", " ", "", "É1", "ß", "\u0301", "Ⅷ", "½", "\U00010400", "ﾊ", "ǅ", "ʰ", "_"];
        string[] taken = ["t101", "T0100", "t100000", "Enemy", "enemy_COPY", "enemy_copy2", "é1", "m10_00_00_00", "t-4", "x_copy"];
        Lines("esd/names.json", names.Select(name => (object)new
        {
            name,
            talk = EsdBinderEntries.NameRefusal(name, taken, true),
            other = EsdBinderEntries.NameRefusal(name, taken, false),
            free = EsdBinderEntries.NameRefusal(name, [], false),
            talk_binder = EsdBinderEntries.ContainerNameRefusal(name, EsdScriptKind.Talk, true, taken),
            talk_file = EsdBinderEntries.ContainerNameRefusal(name, EsdScriptKind.Talk, false, taken),
            menu_binder = EsdBinderEntries.ContainerNameRefusal(name, EsdScriptKind.Menu, true, taken),
            suggested = EsdBinderEntries.SuggestName(name, taken),
            suggested_free = EsdBinderEntries.SuggestName(name, []),
            folder = Folder(name),
            retargeted = EsdBinderEntries.RetargetPrefix(Folder(name), name, "new")
        }).Prepend(new { taken }));
        static string Folder(string name) => $@"N:\{name}\x\{name.ToUpperInvariant()}\";
    }

    #endregion

    /// <summary>The sources are fixtures of sb-scripts</summary>
    private void NewFiles()
    {
        var folder = Path.Join(Fixtures.Directory, "..", "..", "..", "sb-scripts", "tests", "fixtures", "esd");
        var cases = new List<object> { new { name = "t1", blank = Hex(EsdBinderEntries.Blank(null, "t1").Write()) } };
        foreach (var file in Directory.GetFiles(folder, "*.bin").Order(StringComparer.Ordinal))
        {
            var data = File.ReadAllBytes(file);
            var esd = ESD.Read(data);
            string Copy(string source)
            {
                try
                {
                    return Hash(EsdBinderEntries.Copy(esd, source, "t2").Write());
                }
                catch (Exception e) when (e is not NullReferenceException)
                {
                    return null;
                }
            }
            cases.Add(new
            {
                file = Path.GetFileName(file),
                name = "t1",
                blank = Hex(EsdBinderEntries.Blank(esd, "t1").Write()),
                internal_name = esd.Name,
                copy = Copy((esd.Name ?? "").ToUpperInvariant()),
                copy_of_other = Copy("other"),
                renamed = EsdBinderEntries.RenamedInternalName(esd, (esd.Name ?? "").ToUpperInvariant(), "t2")
            });
        }
        Lines("esd/new_files.json", cases);
    }

    /// <summary>FNV-1a</summary>
    private static string Hash(byte[] data) => data.Aggregate(0xCBF29CE484222325, (hash, b) => unchecked((hash ^ b) * 0x100000001B3)).ToString("X16");

    private static string Hex(byte[] data) => System.Convert.ToHexString(data);

    private bool Chance(double chance = 0.5) => Random.NextDouble() < chance;

    private T Any<T>(IEnumerable<T> from) => from.ElementAt(Random.Next(from.Count()));

    private List<T> Many<T>(int max, Func<T> make) => [.. Enumerable.Range(0, Random.Next(max + 1)).Select(_ => make())];

    /// <summary>A list with a case on each line</summary>
    private void Lines(string name, IEnumerable<object> cases)
    {
        var options = new JsonSerializerOptions { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };
        Fixtures.Bytes(name, Encoding.UTF8.GetBytes($"[\n{string.Join(",\n", cases.Select(c => JsonSerializer.Serialize(c, options)))}\n]\n"));
    }
}
