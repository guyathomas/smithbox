using SoulsFormats;
using StudioCore.Editors.EsdEditor;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;

namespace Smithbox.Parity.EsdCoreStructureFixtures;

/// <summary>
/// Machines of ESDs as rows and as code, what the structural edits make of them or why they refuse, and comparisons and
/// copies between files. The files are random ones, and some made by hand for special cases.
/// </summary>
public sealed class EsdCoreStructure : IFixtureGenerator
{
    public string Crate => "ed-esd";

    private const long Top = EsdLayout.SubMachineTop;

    private Fixtures Fixtures;
    private Random Random;

    public void Generate(Fixtures fixtures)
    {
        Fixtures = fixtures;
        Random = new Random(40);
        Lines("views", Special().Concat(Enumerable.Range(0, 40).Select(i => NewEsd(1 + i % 2, 2 + i % 8))).Select(View));
        Random = new Random(41);
        Lines("edits", Special().Concat(SpecialEdits()).Concat(Enumerable.Range(0, 24).Select(i => NewEsd(1 + i % 3, 1 + i % 4))).Select(Edits));
        Random = new Random(42);
        Lines("comparisons", Enumerable.Range(0, Changes).Select(i => Comparison(NewEsd(2, 3), [i], false))
            .Concat(Enumerable.Range(0, 36).Select(i => Comparison(NewEsd(2, 1 + i % 4), Many(3, () => Random.Next(Changes)), i % 6 != 5))));
        Random = new Random(43);
        Lines("merged", Enumerable.Range(0, 6).Select(_ => Merged()));
        Fixtures.Json("esd_core/structure/ids.json", Ids());
    }

    #region Files

    private static ESD File(params (long, Dictionary<long, ESD.State>)[] machines)
    {
        var esd = new ESD(true, 3);
        foreach (var (id, machine) in machines)
            esd.StateGroups.Add(id, machine);
        return esd;
    }

    private static Dictionary<long, ESD.State> Machine(params (long, ESD.State)[] states) => states.ToDictionary(s => s.Item1, s => s.Item2);

    private static ESD.State State(params ESD.Condition[] conditions) => new() { Conditions = [.. conditions] };

    private static ESD.Condition If(long? target, params ESD.Condition[] subconditions) =>
        new() { TargetState = target, Evaluator = [0x40, 0xB8, 0x42, 0x95, 0xA1], Subconditions = [.. subconditions] };

    private static ESD.Condition Always(long? target, params ESD.CommandCall[] pass) => new() { TargetState = target, Evaluator = [0x41, 0xA1], PassCommands = [.. pass] };

    /// <summary>What random files don't have, or not surely</summary>
    private IEnumerable<ESD> Special()
    {
        yield return File();
        yield return File((1, []));
        yield return File((1, Machine((5, State()))));
        // Loops: one with two entries, one in another, and of a state with itself
        yield return File((1, Machine((0, State(If(1), Always(2))), (1, State(Always(2))), (2, State(Always(1))))));
        yield return File((1, Machine((0, State(Always(1))), (1, State(If(4), Always(2))), (2, State(If(2), If(1), Always(3))), (3, State(Always(2))), (4, State(Always(4))))));
        // Diamonds in each other, with what comes after them
        yield return File((1, Machine((0, State(If(1), If(2), Always(3))), (1, State(Always(4))), (2, State(Always(4))), (3, State(If(5), Always(6))), (5, State(Always(6))), (6, State(Always(4))), (4, State()))));
        // Parts that aren't reached: with a state nothing leads to, a circle, and jumps into the rest
        yield return File((1, Machine((0, State(Always(1))), (1, State()), (2, State(Always(3))), (3, State(Always(2), If(1))), (7, State(Always(1))), (8, State(Always(9))), (9, State(If(8), If(3))), (-1, State(If(0))))));
        // A condition in several states and conditions, also of another machine
        var shared = If(null, If(1), Always(2, new ESD.CommandCall(1, 5, [0x41, 0xA1])));
        shared.PassCommands.Add(new(6, int.MaxValue, [0x43, 0xB8, 0xA1]));
        yield return File((1, Machine((0, State(shared, If(0, shared), shared)), (1, State(shared)), (2, State()))), (Top, Machine((0, State(shared)), (1, State()), (2, State()))));
        // Conditions in themselves
        var circle = If(1);
        var inner = If(null, circle, If(0));
        circle.Subconditions.AddRange([inner, circle, Always(0)]);
        circle.PassCommands.Add(new(7, -1, [0x40, 0xA1]));
        yield return File((1, Machine((0, State(circle, inner)), (1, State()))));
        // Each word that a transition can start with
        var done = new ESD.Condition { TargetState = null, Evaluator = [0xB9, 0xBA, 0x96, 0xA1], Subconditions = [If(1), Always(2)] };
        yield return File((1, Machine((0, State(done)), (1, State(If(2), done, Always(3))), (2, State(Always(3), If(1), Always(0))), (3, State(Always(0, new ESD.CommandCall(1, 1)))), (4, State(Always(null))), (5, State(Always(99))), (6, State(Always(0))))));
        // Arguments: 63 is the last that counts, also behind marks
        ESD Reads(byte[] arg) => File((1, Machine((0, new() { WhileCommands = [new(1, 2, [0x41, 0xA1], arg)], ExitCommands = [new(5, 2)] }))));
        yield return Reads([0x7F, 0xB8, 0xA1]);
        yield return Reads([0x82, 64, 0, 0, 0, 0xB8, 0xA1]);
        yield return Reads([0x3F, 0xB8, 0xA1]);
        yield return Reads([0x4F, 0x45, 0xA6, 0xB8, 0x42, 0x86, 0xA1]);
        yield return Reads([0x45, 0xB8, 0xA1, 0xA1]);
        yield return Reads([0x41, 0xB8, 0x45, 0xB8, 0x42, 0xB8, 0x8C, 0x95, 0xA1]);
    }

    /// <summary>A machine starts at its lowest state, which isn't always the first. IDs have gaps</summary>
    private ESD NewEsd(int machines, int states)
    {
        var esd = new ESD(true, 3);
        long[] ids = [1, 1000, Top - 2, Top - 1, Top, Top - 10, -4];
        foreach (var id in Shuffled(ids).Take(machines))
        {
            var group = new Dictionary<long, ESD.State>();
            esd.StateGroups[id] = group;
            foreach (var state in Shuffled(Enumerable.Range(0, states).Select(s => (long)s * (states > 6 ? 3 : 1))))
                group[state] = new ESD.State();
        }
        foreach (var group in esd.StateGroups.Values)
        {
            var made = new List<ESD.Condition>();
            foreach (var state in group.Values)
            {
                state.EntryCommands.AddRange(Many(2, () => Command(esd)));
                if (Chance(0.2))
                {
                    state.Conditions.Add(Always(Any(group.Keys)));
                    continue;
                }
                if (Chance(0.15)) state.WhileCommands.AddRange(Many(2, () => Command(esd)));
                if (Chance(0.15)) state.ExitCommands.AddRange(Many(2, () => Command(esd)));
                state.Conditions.AddRange(Many(3, () => NewCondition(esd, group, made, 2)));
                if (Chance())
                    state.Conditions.Add(Chance() ? Always(Any(group.Keys)) : Always(Any(group.Keys), Command(esd)));
            }
        }
        return esd;
    }

    private ESD.Condition NewCondition(ESD esd, Dictionary<long, ESD.State> group, List<ESD.Condition> made, int depth)
    {
        if (made.Count > 0 && Chance(0.12))
            return Any(made);
        var condition = new ESD.Condition { Evaluator = Chance(0.15) ? [0xB9, 0xBA, 0x96, 0xA1] : Expression() };
        if (Chance(0.2))
            condition.PassCommands.AddRange(Many(2, () => Command(esd)));
        if (depth > 0 && Chance(0.25))
            condition.Subconditions.AddRange(Many(3, () => NewCondition(esd, group, made, depth - 1)));
        if (condition.Subconditions.Count == 0 || Chance(0.1))
            condition.TargetState = Chance(0.03) ? 77 : Any(group.Keys);
        made.Add(condition);
        return condition;
    }

    private ESD.CommandCall Command(ESD esd) => Random.Next(8) switch
    {
        0 or 1 => new(6, (int)(Chance(0.1) ? 5 : Any(esd.StateGroups.Keys)), [.. Many(2, Expression)]),
        2 => new(7, -1, Expression()),
        3 => new(5, Random.Next(3), [.. Many(1, Expression)]),
        4 => new(1, Any(new[] { 19, 149 }), [.. Many(3, Expression)]),
        _ => new(1, Random.Next(200), [.. Many(2, Expression)])
    };

    private byte[] Expression() => Random.Next(12) switch
    {
        0 or 1 or 2 => [0x41, 0xA1],
        3 => [0x40, 0xA1],
        4 => [(byte)(0x40 + Random.Next(4)), 0xB8, 0xA1],
        5 => [(byte)(0x40 + Random.Next(4)), 0xB8, 0x42, 0x95, 0xA1],
        6 => [0x4F, 0x84, 0xA6, 0xA1],
        7 => [0xFF, 0xA1],
        8 => [],
        _ => [(byte)Random.Next(0x30, 0x50), 0xA1]
    };

    #endregion

    #region Dumps

    /// <summary>A file with its conditions in a list, where numbers name them. Each comes once, as they are reached</summary>
    private sealed class Dump
    {
        public readonly object Value;
        public readonly List<ESD.Condition> Conditions = [];
        private readonly Dictionary<object, string> Names = new(ReferenceEqualityComparer.Instance);
        private readonly Dictionary<ESD.Condition, int> Numbers = new(ReferenceEqualityComparer.Instance);

        public Dump(ESD esd)
        {
            foreach (var state in esd.StateGroups.Values.SelectMany(g => g.Values))
                state.Conditions.ForEach(Add);
            for (int i = 0; i < Conditions.Count; i++)
                Conditions[i].Subconditions.ForEach(Add);
            foreach (var (id, state) in esd.StateGroups.Values.SelectMany(g => g))
                Names[state.Conditions] = $"s{id}";
            Value = new
            {
                machines = esd.StateGroups.Select(g => new object[]
                {
                    g.Key,
                    g.Value.Select(s => new object[]
                    {
                        s.Key, Commands(s.Value.EntryCommands), Commands(s.Value.WhileCommands), Commands(s.Value.ExitCommands), s.Value.Conditions.Select(Number)
                    })
                }),
                conditions = Conditions.Select(c => new object[] { c.TargetState, Hex(c.Evaluator), Commands(c.PassCommands), c.Subconditions.Select(Number) })
            };
        }

        public int Number(ESD.Condition condition) => Numbers[condition];

        /// <summary>Whose it is: s and the ID of a state, or c and the number of a condition</summary>
        public string Name(List<ESD.Condition> list) => Names[list];

        private void Add(ESD.Condition condition)
        {
            if (!Numbers.TryAdd(condition, Numbers.Count))
                return;
            Conditions.Add(condition);
            Names[condition.Subconditions] = $"c{Numbers[condition]}";
        }

        private static IEnumerable<string> Commands(List<ESD.CommandCall> commands) =>
            commands.Select(c => $"{c.CommandBank}:{c.CommandID}{string.Concat(c.Arguments.Select(a => " " + Hex(a)))}");
    }

    private static string Hex(byte[] data) => System.Convert.ToHexString(data);

    private static string Row(EsdRow row, List<EsdRow> rows, Dump dump) => $"{row.Depth} {row.StateId} " + row.Kind switch
    {
        EsdRowKind.Function => $"function {row.Args}",
        EsdRowKind.State => $"state{Look(row.Step)}",
        EsdRowKind.Section => $"section {List(row.List)}",
        EsdRowKind.Command => $"{(row.List == EsdCommandList.Pass ? $"c{dump.Number(row.Condition)}" : $"s{row.StateId}")}.{List(row.List)}[{row.Index}]",
        EsdRowKind.Condition => $"c{dump.Number(row.Condition)} {dump.Name(row.ParentList)}[{row.Index}] x{row.SharedCount} {row.EndRow}{Look(row.Branch)}",
        _ => $"end c{dump.Number(row.Condition)} {rows.FindIndex(r => r.Kind == EsdRowKind.Condition && ReferenceEquals(rows[r.EndRow < 0 ? 0 : r.EndRow], row))}"
    };

    private static string List(EsdCommandList list) => list == EsdCommandList.While ? "During" : list.ToString();

    private static string Look(EsdCodeStep step) => step == null ? "" : $" ={(step.Inline ? "inline" : "")}{(step.LoopHead ? "loop" : "")}{(step.Waits ? "waits" : "")}{(step.Stops ? "stops" : "")}";

    private static string Look(EsdCodeBranch branch) => branch == null ? "" : $" {branch.Flow} {branch.Label}";

    #endregion

    private object View(ESD esd)
    {
        var dump = new Dump(esd);
        return new
        {
            esd = dump.Value,
            calls = EsdLayout.CallCounts(esd).OrderBy(c => c.Key).Select(c => new[] { c.Key, c.Value }),
            machines = esd.StateGroups.Select(g =>
            {
                var code = EsdStructure.Decompile(g.Value);
                if (EsdStructure.Validate(code) is { Count: > 0 } errors)
                    throw new InvalidDataException(string.Join('\n', errors));
                if (EsdStructure.Canonical(EsdStructure.Compile(code, g.Value.Keys)) != EsdStructure.Canonical(g.Value) && !dump.Conditions.Any(c => c.Subconditions.Contains(c)))
                    throw new InvalidDataException("The code isn't the machine");
                var rows = EsdLayout.Build(g.Value);
                var codeRows = EsdStructure.Rows(code, g.Value);
                var stats = code.Stats;
                IEnumerable<string> Branches(IEnumerable<EsdCodeBranch> branches, string indent) => branches.SelectMany(b =>
                    Branches(b.Sub, indent + ".").Prepend($"{indent}c{dump.Number(b.Condition)}{Look(b)} {b.Target}{(b.Fallthrough ? " fall" : "")}"));
                return new
                {
                    callers = EsdLayout.Callers(esd, g.Key).Select(c => new[] { c.Machine, c.Calls }),
                    unreached = EsdLayout.Unreached(g.Value).Order(),
                    rows = rows.Select(r => Row(r, rows, dump)),
                    code = codeRows.Select(r => Row(r, codeRows, dump)),
                    args = EsdStructure.ArgCount(g.Value),
                    top = code.Top.Select(s => s.StateId),
                    steps = code.Steps.Values.Select(s => new object[] { s.StateId, s.After.Select(a => a.StateId), Branches(s.Branches, "") }),
                    flows = new[] { stats.InlineEdges, stats.NextEdges, stats.ForwardEdges, stats.RepeatEdges, stats.GotoEdges, stats.MissingEdges }
                };
            })
        };
    }

    #region Edits

    private IEnumerable<ESD> SpecialEdits()
    {
        // No sub-machine is left, and one that is too far off to be called
        yield return File((Top - 0xFFFF, Machine((0, State()))), (Top + 1, Machine((3, State(Always(3))), (4, State(Always(3))))));
        // It isn't only a step, because something is in its transition
        var holds = Always(2);
        holds.Subconditions.Add(If(0));
        yield return File((1, Machine((0, State(Always(1))), (1, State(holds)), (2, State()))));
        yield return File((-7, Machine((-5, State(Always(-2))), (-2, State(Always(-3))), (-3, State()))));
        // What leads to a step leads to its target then, wherever it is
        var step = If(1);
        yield return File((1, Machine((0, State(step, If(null, step, If(1)), Always(1))), (1, State(Always(2))), (2, State(Always(1))))));
        yield return File((1, Machine((0, new() { EntryCommands = [new(6, 2), new(6, 1)] }))), (2, Machine((0, new() { EntryCommands = [new(6, 2)] }))), (3, Machine((0, State()))));
    }

    private object Edits(ESD esd)
    {
        var before = new Dump(esd);
        var text = Text(before.Value);
        var machines = Machines();
        var edits = new List<object>();

        // Each on its own, since that is much shorter than the whole file after every edit
        Dictionary<long, string> Machines() => esd.StateGroups.ToDictionary(g => g.Key, g => Text(new Dump(File((g.Key, g.Value))).Value));

        void Edit(string name, EsdEditPlan plan, params object[] args)
        {
            object after = null;
            if (plan.Op != null)
            {
                plan.Op.Do();
                after = Machines().Select(m => new object[] { m.Key, machines.GetValueOrDefault(m.Key) == m.Value ? "same" : JsonDocument.Parse(m.Value) }).ToList();
                plan.Op.Undo();
                if (Text(new Dump(esd).Value) != text)
                    throw new InvalidDataException("The undo isn't exact");
            }
            edits.Add(plan.Op == null ? new object[] { name, args, plan.Refusal } : [name, args, plan.NewId, after]);
        }

        foreach (var (id, machine) in esd.StateGroups.ToList())
        {
            foreach (var state in Shuffled(machine.Keys).Take(2).Append(55).ToList())
            {
                Edit("insert_after", EsdStructureEdit.InsertAfter(machine, state), id, state);
                Edit("add_branch", EsdStructureEdit.AddBranch(machine, state), id, state);
                Edit("remove_step", EsdStructureEdit.RemoveStep(machine, state), id, state);
                var callee = Chance(0.2) ? 56 : Any(esd.StateGroups.Keys);
                Edit("insert_call", EsdStructureEdit.InsertCall(esd, machine, state, callee), id, state, callee);
            }
            Edit("duplicate_machine", EsdStructureEdit.DuplicateMachine(esd, id), id);
            Edit("delete_machine", EsdStructureEdit.DeleteMachine(esd, id), id);
        }
        Edit("duplicate_machine", EsdStructureEdit.DuplicateMachine(esd, 56), 56);
        Edit("delete_machine", EsdStructureEdit.DeleteMachine(esd, 56), 56);
        Edit("new_machine", EsdStructureEdit.NewMachine(esd));
        Edit("new_entry_machine", EsdStructureEdit.NewEntryMachine(esd));

        // A list by the machine and state, or by the number of the condition
        var lists = new List<(object[] Name, List<ESD.CommandCall> Commands)>();
        foreach (var (id, machine) in esd.StateGroups)
            foreach (var (state, s) in machine)
                lists.AddRange([(["Entry", id, state], s.EntryCommands), (["During", id, state], s.WhileCommands), (["Exit", id, state], s.ExitCommands)]);
        lists.AddRange(before.Conditions.Select((c, i) => (new object[] { "Pass", i }, c.PassCommands)));
        var full = lists.Where(l => l.Commands.Count > 0).ToList();
        for (int i = 0; i < 6 && full.Count > 0; i++)
        {
            var from = Any(full);
            var to = i % 2 == 0 ? from : Any(lists);
            var (index, place) = (Random.Next(from.Commands.Count + (i == 5 ? 2 : 0)), Random.Next(to.Commands.Count + 2));
            Edit("move_command", EsdStructureEdit.MoveCommand(from.Commands, index, to.Commands, place), from.Name, index, to.Name, place);
        }
        return new { esd = JsonDocument.Parse(text), edits };
    }

    /// <summary>What new states and machines are numbered</summary>
    private static object Ids()
    {
        long[] ids = [0, 1, -1, -5, 999, 0x7FFF0000, Top - 0xFFFF, Top - 0xFFFE, Top - 1, Top, Top + 1, 1L << 40, long.MinValue, long.MaxValue];
        long[][] files = [[], [-5], [-5, -9], [7, 3], [Top], [Top, Top - 3], [Top - 0xFFFF], [Top - 0xFFFE, 8], [Top + 1, 4]];
        return new
        {
            labels = ids.Select(id => new object[] { id, EsdLayout.MachineLabel(id) }),
            next = files.Select(file =>
            {
                var esd = File([.. file.Select(id => (id, new Dictionary<long, ESD.State>()))]);
                return new object[] { file, EsdEdits.NextStateId(file.ToDictionary(id => id, _ => new ESD.State())), EsdStructureEdit.NextSubMachineId(esd), EsdStructureEdit.NextEntryMachineId(esd) };
            })
        };
    }

    #endregion

    #region Comparisons

    private const string Catalogue = """
        {"Kinds":[{"Kind":"Talk","Commands":[
        {"Bank":1,"Id":19,"Name":"AddTalkListData","Args":[{"Name":"slot"},{"Name":"text"}]},
        {"Bank":1,"Id":149,"Name":"AddTalkListDataAlt","Args":[{"Name":"text"},{"Name":"slot"}]},
        {"Bank":1,"Id":5,"Name":"addTalkListData","Args":[{"Name":"slot"}]},
        {"Bank":5,"Id":1,"Name":"AddTalkListData","Args":[{"Name":"slot"}]}]}]}
        """;

    /// <summary>Theirs is a copy of mine with these changes. It has other IDs, which the map takes back, or states in another order</summary>
    private object Comparison(ESD mine, IReadOnlyList<int> changes, bool renumber)
    {
        var theirs = EsdCompare.CloneEsd(mine);
        var map = new EsdIdMap();
        if (renumber)
            Renumber(theirs, map);
        else if (theirs.StateGroups.First() is var (id, states))
            theirs.StateGroups[id] = states.Reverse().ToDictionary();
        foreach (var change in changes)
            Change(theirs, change);

        var same = new List<object>();
        foreach (var (id, machine) in theirs.StateGroups)
        {
            if (!mine.StateGroups.TryGetValue(map.Machine(id), out var other))
                continue;
            string Bits(Func<ESD.State, ESD.State, bool> compare) =>
                string.Concat(other.Values.Select(a => string.Concat(machine.Values.Select(b => compare(a, b) ? '1' : '0')) + ' '));
            same.Add(new
            {
                machine = id,
                as_is = EsdCompare.SameMachine(other, machine),
                in_order = EsdStructure.Canonical(other) == EsdStructure.Canonical(machine),
                renumbered = EsdCompare.SameMachine(other, machine, map, id),
                renumbered_in_order = EsdStructure.Canonical(other) == EsdStructure.Canonical(new EsdTheirsCopier(map).Machine(machine, id)),
                states = Bits((a, b) => EsdCompare.SameState(a, b)),
                renumbered_states = Bits((a, b) => EsdCompare.SameState(a, b, map, id))
            });
        }

        var file = Path.GetTempFileName();
        System.IO.File.WriteAllText(file, Catalogue);
        var catalogue = EsdCatalog.Load(file).For(EsdScriptKind.Talk);
        System.IO.File.Delete(file);
        var facts = theirs.StateGroups.Values.SelectMany(g => g.Values)
            .Select(s => new[] { EsdCompare.Targets(s), EsdCompare.Calls(s), EsdCompare.TalkListSlots(s, catalogue) });

        var result = new
        {
            mine = Header(mine),
            theirs = Header(theirs),
            machines = map.Machines.Select(m => new[] { m.Key, m.Value }),
            states = map.States.Select(m => new object[] { m.Key, m.Value.Select(s => new[] { s.Key, s.Value }) }),
            same_header = EsdCompare.SameProperties(mine, theirs),
            same_file = EsdCompare.SameEsd(mine, theirs),
            same,
            catalogue = Catalogue,
            facts,
            copied = new List<object>()
        };
        // What was serialized until here is as it was before the copies
        var json = JsonSerializer.SerializeToNode(result, Options);

        // Two machines, and states of the first after it, which share conditions with it
        var copier = new EsdTheirsCopier(map);
        long to = 500;
        foreach (var (id, machine) in theirs.StateGroups)
        {
            var copy = copier.Machine(machine, id);
            mine.StateGroups[to++] = copy;
            var states = machine.Take(2).ToList();
            foreach (var (state, s) in states)
                copy[state + 300] = copier.State(s, id);
        }
        json["copied"] = JsonSerializer.SerializeToNode(new Dump(mine).Value, Options);
        return json;
    }

    private static object Header(ESD esd) => new
    {
        header = new object[] { esd.LongFormat, esd.DarkSoulsCount, esd.Name, esd.Unk70, esd.Unk74, esd.Unk78, esd.Unk7C, esd.EndAlignment },
        esd = new Dump(esd).Value
    };

    /// <summary>The map gives the old numbers back</summary>
    private void Renumber(ESD esd, EsdIdMap map)
    {
        foreach (var id in esd.StateGroups.Keys.Where(_ => Chance(0.4)).ToList())
            map.Machines[id + 100] = id;
        var back = map.Machines.ToDictionary(m => m.Value, m => m.Key);
        esd.StateGroups = esd.StateGroups.ToDictionary(g => back.GetValueOrDefault(g.Key, g.Key), g => g.Value);
        var renamed = new HashSet<ESD.Condition>(ReferenceEqualityComparer.Instance);
        foreach (var (id, group) in esd.StateGroups.ToList())
        {
            foreach (var call in EsdLayout.AllCommands(group).Where(c => EsdLayout.KindOf(c) == EsdCommandKind.CallMachine))
                call.CommandID = (int)back.GetValueOrDefault(call.CommandID, call.CommandID);
            var states = group.Keys.Where(_ => Chance(0.4)).ToDictionary(s => s, s => s + 40);
            foreach (var (state, other) in states)
                map.StatesFor(id)[other] = state;
            esd.StateGroups[id] = group.ToDictionary(s => states.GetValueOrDefault(s.Key, s.Key), s => s.Value);
            foreach (var condition in EsdStructureEdit.Conditions(group).Where(renamed.Add))
                if (condition.TargetState is long target)
                    condition.TargetState = states.GetValueOrDefault(target, target);
        }
    }

    private const int Changes = 15;

    private void Change(ESD esd, int kind)
    {
        var groups = esd.StateGroups.Values.Where(g => g.Count > 0).ToList();
        if (groups.Count == 0)
            return;
        var group = Any(groups);
        var state = Any(group.Values);
        var conditions = EsdStructureEdit.Conditions(group);
        var commands = EsdLayout.AllCommands(group).ToList();
        switch (kind)
        {
            // Not shared any more, which is no difference
            case 0 when state.Conditions.Count > 0: state.Conditions[0] = EsdEdits.CloneCondition(state.Conditions[0]); break;
            case 1 when conditions.Count > 0: Any(conditions).TargetState = Any(group.Keys); break;
            case 2 when conditions.Count > 0: Any(conditions).Evaluator = Expression(); break;
            case 3 when conditions.Count > 0: Any(conditions).Subconditions.Add(Always(0)); break;
            case 4 when commands.Count > 0: Any(commands).CommandID = 1; break;
            case 5 when commands.Count > 0: Any(commands).Arguments.Add([0x41, 0xA1]); break;
            case 6: state.WhileCommands.Add(new(1, 2)); break;
            case 7: group[Random.Next(8)] = new ESD.State(); break;
            case 8: group.Remove(Any(group.Keys)); break;
            case 9 when commands.Count > 0: Any(commands).CommandBank += 1; break;
            case 10: esd.Name = "name"; break;
            case 11: esd.Unk78 = 5; break;
            case 12: esd.EndAlignment = 16; break;
            case 13: esd.StateGroups[1234] = []; break;
            case 14: esd.StateGroups.Remove(esd.StateGroups.Keys.Last()); break;
        }
    }

    /// <summary>Conditions that were merged from pairs, in the order they were made, and which one is used for each</summary>
    private object Merged()
    {
        var esd = File((1, Machine((0, State([.. Enumerable.Range(0, 12).Select(i => If(i % 3, [.. Enumerable.Repeat(0, i % 2).Select(_ => If(1))]))])))));
        var conditions = esd.StateGroups[1][0].Conditions;
        var dump = new Dump(esd);
        var copier = new EsdTheirsCopier(null);
        var merged = conditions.Select(built => (Mine: Random.Next(2), Theirs: Random.Next(2), Built: built)).ToList();
        return new
        {
            esd = dump.Value,
            merged = merged.Select(m => new[]
            {
                m.Mine, m.Theirs, dump.Number(m.Built), dump.Number(copier.ShareMerged(conditions[m.Mine], conditions[m.Theirs], m.Built))
            })
        };
    }

    #endregion

    #region Helpers

    private static readonly JsonSerializerOptions Options = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    private static string Text(object value) => JsonSerializer.Serialize(value, Options);

    private bool Chance(double chance = 0.5) => Random.NextDouble() < chance;

    private T Any<T>(IEnumerable<T> from) => from.ElementAt(Random.Next(from.Count()));

    private List<T> Many<T>(int max, Func<T> make) => [.. Enumerable.Range(0, Random.Next(max + 1)).Select(_ => make())];

    private List<T> Shuffled<T>(IEnumerable<T> from) => [.. from.OrderBy(_ => Random.Next())];

    /// <summary>A list with a case on each line</summary>
    private void Lines(string name, IEnumerable<object> cases) =>
        Fixtures.Bytes($"esd_core/structure/{name}.json", Encoding.UTF8.GetBytes($"[\n{string.Join(",\n", cases.Select(Text))}\n]\n"));

    #endregion
}
