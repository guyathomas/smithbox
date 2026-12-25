using System.Reflection;
using System.Runtime.CompilerServices;
using Havok.hk2018;
using Smithbox.Parity;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.BehaviorEditor;
using StudioCore.Editors.HavokEditor;
using Vector2 = System.Numerics.Vector2;

namespace Smithbox.ParityApp.HavokGraphs;

/// <summary>
/// Where the Graph windows of the Behavior Editor put the states of made-up state machines, and which links they show. The windows
/// themselves aren't drawn.
/// </summary>
public sealed class HavokGraphs : IFixtureGenerator
{
    private const BindingFlags Any = BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic;

    public string Crate => "ed-havok";

    public void Generate(Fixtures fixtures)
    {
        CFG.Current ??= new CFG();
        fixtures.Json("graphs/machines.json", Enumerable.Range(0, 60).Select(Machine).ToList());
        fixtures.Json("graphs/bhv.json", Enumerable.Range(0, 90).Select(Bhv).ToList());
    }

    /// <summary>States with the transitions of each, some with none and some with many.</summary>
    private static int[][] Links(Random random, int count, int most) => Enumerable.Range(0, count)
        .Select(_ => random.Next(2) == 0 ? [] : Enumerable.Range(0, random.Next(most + 1)).Select(_ => random.Next(count)).ToArray())
        .ToArray();

    private static object Machine(int seed)
    {
        var random = new Random(seed);
        var count = seed % 12 == 0 ? seed / 12 : random.Next(1, 40);
        var links = Links(random, count, 1 + seed % 4);
        var start = random.Next(-1, count);
        var view = RuntimeHelpers.GetUninitializedObject(typeof(HavokStateMachineGraphView));
        var states = Enumerable.Range(0, count).Select(object (at) => new hkbStateMachine.StateInfo { m_stateId = at }).ToList();
        var known = new List<(int From, int To, List<object> Transitions)>();
        for (var from = 0; from < count; from++)
            known.AddRange(links[from].Distinct().Select(to => (from, to, new List<object>())));
        Set(view, "Links", known);
        Set(view, "CellSize", Vector2.One);
        Set(view, "StateMachine", new hkbStateMachine { m_startStateId = start });
        var layout = (Dictionary<object, Vector2>)Call(view, "AutoLayout", states);
        return new
        {
            links,
            start = start < 0 ? (int?)null : start,
            places = states.Select(s => new[] { layout[s].X, layout[s].Y }).ToArray(),
        };
    }

    private static object Bhv(int seed)
    {
        var random = new Random(1000 + seed);
        var count = seed % 3 == 2 || seed % 9 == 0 ? random.Next(60, 200) : random.Next(1, 50);
        var links = Links(random, count, seed % 9 == 0 ? 12 : 1 + seed % 7);
        var steps = seed % 3;
        var focus = random.Next(count);
        var bhv = new BHV();
        foreach (var targets in links)
        {
            var state = new BHV.State();
            foreach (var to in targets)
                state.Transitions.Add(new BHV.Transition { TargetStateIndex = to });
            bhv.States.Add(state);
        }

        var window = new BhvGraphWindow(null);
        var incoming = Enumerable.Range(0, count).Select(i => links.Sum(l => l.Count(t => t == i))).ToArray();
        var columns = steps == 0 ? Call(window, "ColumnsAll", bhv, incoming) : Call(window, "ColumnsAround", bhv, focus, steps);
        columns = Call(window, "Cap", columns, focus);
        Set(window, "Columns", columns);
        Set(window, "Depth", steps);
        // A place in the list of states of its column, as all are of the same size
        var pad = new Vector2(1000, 1000);
        var sizes = (Dictionary<int, Vector2>)Get(window, "NodeSizes");
        for (var i = 0; i < count; i++)
            sizes[i] = pad;
        var layout = (Dictionary<int, Vector2>)Call(window, "Place", columns);
        var xs = layout.Values.Select(p => p.X).Distinct().Order().ToList();
        var ys = layout.Values.Select(p => p.Y).Distinct().Order().ToList();
        var shown = layout.Keys.Order().ToList();
        Set(window, "Shown", shown);
        Call(window, "BuildPairLinks", bhv, focus, new HashSet<int>(shown));
        var pairs = (List<(int From, int To)>)Get(window, "PairLinks");
        return new
        {
            links,
            focus,
            steps,
            places = shown.Select(s => new[] { s, xs.IndexOf(layout[s].X), ys.IndexOf(layout[s].Y) }).ToArray(),
            hiddenStates = (int)Get(window, "HiddenCount"),
            pairs = pairs.Select(p => new[] { p.From, p.To }).ToArray(),
            hiddenLinks = (int)Get(window, "HiddenLinks"),
        };
    }

    private static object Get(object of, string field) => of.GetType().GetField(field, Any)!.GetValue(of);

    private static void Set(object of, string field, object value) => of.GetType().GetField(field, Any)!.SetValue(of, value);

    private static object Call(object of, string method, params object[] args) => of.GetType().GetMethod(method, Any)!.Invoke(of, args);
}
