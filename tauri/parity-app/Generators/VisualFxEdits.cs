using Microsoft.Extensions.Logging;
using Microsoft.Extensions.Logging.Abstractions;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.FxEditor;
using StudioCore.Interface;
using System.Globalization;
using System.Reflection;

namespace Smithbox.Parity.VisualFxEditsFixtures;

/// <summary>
/// An effect of each of the newer games with every kind of node, what C# says about its nodes, and what each edit of its
/// tree makes of it.
/// </summary>
public sealed class VisualFxEdits : IFixtureGenerator
{
    private const int Host = 100, Target = 200, New = 300;

    public string Crate => "ed-fx";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(VisualFxEdits).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(Environment.CurrentDirectory, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= NullLoggerFactory.Instance;
        LOC.Setup();
        LOC.Load();

        var samples = Path.GetFullPath(Path.Join(root, "..", "crates", "sb-fx", "tests", "fixtures", "fxr3"));
        var schema = FxrSchema.Load(Path.Join("Assets", "FXR", "fxr_schema.json"));
        foreach (var game in new[] { FxrGame.DS3, FxrGame.SDT, FxrGame.ER, FxrGame.AC6, FxrGame.NR })
        {
            // Real contents for the slots: the actions of the games' own shape that the tests of sb-fx have
            var actions = new[] { "rich", "view", "small" }.Select(name => Path.Join(samples, $"{name}_{game}.fxr")).Where(File.Exists)
                .SelectMany(path => FXR.Walk(FXR.Read(File.ReadAllBytes(path)).Root)).SelectMany(FxNodeOps.OwnActions)
                .Where(action => action.Type != 0).GroupBy(action => (int)action.Type).ToDictionary(group => group.Key, group => group.First());
            fixtures.Json($"edits/{game.ToString().ToLowerInvariant()}.json", new Case(game, schema, actions).Run());
        }
    }

    private sealed class Case(FxrGame game, FxrSchema schema, Dictionary<int, FxrAction> actions)
    {
        private byte[] HostBytes, TargetBytes;

        public object Run()
        {
            HostBytes = Bytes(MakeHost());
            TargetBytes = Bytes(MakeTarget());
            var (host, target) = (FXR.Read(HostBytes), FXR.Read(TargetBytes));
            return new
            {
                Host = Convert.ToBase64String(HostBytes),
                Target = Convert.ToBase64String(TargetBytes),
                Starts = new[] { FxUsage.Targets(host), FxUsage.Targets(target) },
                Resources = new[] { host, target }.Select(fxr => FxUsage.ResourceNames(fxr, schema, game).Order(StringComparer.Ordinal)),
                Nodes = FXR.Walk(host.Root).Select(node => About(host, target, node)),
                Edits = Edits().ToList(),
            };
        }

        private static byte[] Bytes(FXR fxr)
        {
            if (fxr.Version == FXR.FXRVersion.Sekiro)
                fxr.RebuildReferences();
            return fxr.Write();
        }

        // ---- The effects ----

        private static FxrState State(params (byte Operator, int To, float Value)[] exits) => new()
        {
            Conditions = exits.Select(exit =>
            {
                var condition = FxStateOps.NewCondition();
                (condition.Operator, condition.TargetState, condition.Left.FloatValue) = (exit.Operator, exit.To, exit.Value);
                return condition;
            }).ToList(),
        };

        private static FxrAction Map(params int[] configs) => new() { Type = 199, Unk02 = 1, Section10s = [configs.ToList()] };

        /// <summary>A config with an action in each slot that there is one for, up to a slot. `skip` starts at another choice.</summary>
        private FxrConfig Config(short type, int count = int.MaxValue, int skip = 0)
        {
            var slots = FxSlotOps.SlotsFor(schema, type, game);
            return new()
            {
                Type = type,
                Actions = slots.Take(count).Select(types =>
                {
                    var known = types.Where(actions.ContainsKey).ToList();
                    return known.Count == 0 ? FxSlotOps.Empty() : FxClone.Action(actions[known[skip % known.Count]]);
                }).ToList(),
            };
        }

        private static FxrNode Node(short type, FxrAction[] actions, FxrConfig[] configs, params FxrNode[] children) =>
            new() { Type = type, Actions = [.. actions], Configs = [.. configs], Children = [.. children] };

        private FXR MakeHost()
        {
            var fxr = FXR.Create(game, Host);
            fxr.States = [State((3, 1, 1), (0, -1, 0)), State((3, 2, 2)), State((2, 0, 3), (3, 1, 4), (1, -1, 5))];
            var swapped = Config(1004);
            (swapped.Actions[1], swapped.Actions[2]) = (swapped.Actions[2], FxSlotOps.Empty());
            swapped.Actions.AddRange([FxSlotOps.Empty(), FxClone.Action(swapped.Actions[1])]);
            fxr.Root.Children =
            [
                Node(2200, [Map(0, 1, 0)], [Config(1004), Config(1004, 4, 1)], Node(2200, [Map(1)], [Config(1004, 6), Config(1004, 9, 2)])),
                Node(2202, [Map(0, 0, 0, 0)], [Config(1005)], Node(2200, [Map(0, 5, -1)], [Config(1004, 13)]), FxProxyOps.MakeProxy(Target)),
                Node(2002, [Map(0, 0, 0)], [], Node(2200, [], [Config(1004)]), FxProxyOps.MakeProxy(Target)),
                FxProxyOps.MakeProxy(Target),
                FxProxyOps.MakeProxy(999),
                FxProxyOps.MakeProxy(Host),
                Node(2001, [], []),
                Node(2200, [Map(2, 1, 0)], [swapped, Config(1004, 1), Config(1004, 2)]),
            ];
            return fxr;
        }

        private FXR MakeTarget()
        {
            var fxr = FXR.Create(game, Target);
            fxr.States = [State((3, 1, 1)), State((3, -1, 2))];
            fxr.Root.Children =
            [
                Node(2200, [Map(1, 0)], [Config(1004, 5), Config(1004, 7, 1)]),
                Node(2202, [Map(0, 0)], [Config(1005, skip: 1)], Node(2200, [Map()], [Config(1004)])),
            ];
            return fxr;
        }

        // ---- What is said about the nodes ----

        private object About(FXR host, FXR target, FxrNode node)
        {
            var data = new FxData(null) { Schema = schema, Game = game };
            var entry = new FxEntry { Id = Host, Fxr = host };
            var parent = FxNodeOps.FindParent(host.Root, node);
            return new
            {
                Path = FxNodeOps.PathOf(host.Root, node),
                Summaries = Enumerable.Range(0, 3).Select(state => FxNodeOps.Summary(data, entry, node, state)),
                Problems = FxNodeOps.StructureProblems(host, Host, id => id is Host or Target, node).Concat(FxNodeOps.SlotProblems(schema, game, node)),
                Refusal = FxProxyOps.Target(node) >= 0 ? FxProxyOps.ParentRefusal(parent) : null,
                Differences = FxProxyOps.Target(node) == Target ? FxProxyOps.InlineDifferences(host, target)
                    : FxProxyOps.Target(node) == Host ? FxProxyOps.InlineDifferences(host, host)
                    : FxProxyOps.Target(node) >= 0 ? [] : FxProxyOps.ExtractDifferences(host, parent),
                Slots = node.Configs.Select(config => FxSlotOps.SlotsFor(schema, config.Type, game)?.Select((types, index) => new
                {
                    Name = FxSlotOps.SlotName(schema, types, index),
                    Nullable = FxSlotOps.IsNullable(schema, types, index),
                    Types = FxSlotOps.TypesFor(schema, types, game),
                })),
            };
        }

        // ---- The edits ----

        /// <summary>What an edit is about by its places, and a hash of the effect that it leaves.</summary>
        private sealed record Edit(string Kind, string Hash)
        {
            public string Path;
            public int Index, To;

            public string Made;
        }

        private Edit Do(string kind, Action<FXR> change)
        {
            var fxr = FXR.Read(HostBytes);
            change(fxr);
            return new(kind, Hash(Bytes(fxr)));
        }

        private IEnumerable<Edit> Edits()
        {
            var host = FXR.Read(HostBytes);
            for (var state = 0; state < host.States.Count; state++)
            {
                var at = state;
                yield return Do("duplicateState", fxr => FxStateOps.Duplicate(fxr, at)) with { Index = at };
                yield return Do("deleteState", fxr => FxStateOps.Delete(fxr, at)) with { Index = at };
                if (at > 0)
                    yield return Do("moveState", fxr => FxStateOps.Swap(fxr, at, at - 1)) with { Index = at, To = -1 };
                if (at < host.States.Count - 1)
                    yield return Do("moveState", fxr => FxStateOps.Swap(fxr, at, at + 1)) with { Index = at, To = 1 };
                yield return Do("addExit", fxr => fxr.States[at].Conditions.Add(FxStateOps.NewCondition())) with { Index = at };
            }
            yield return Do("addState", fxr => FxStateOps.Add(fxr));

            foreach (var path in FXR.Walk(host.Root).Select(node => FxNodeOps.PathOf(host.Root, node)).Where(path => path != ""))
            {
                // The node, its parent and its place there
                Action<FXR> At(Action<FXR, FxrNode, FxrNode, int> change) => fxr =>
                {
                    var node = FxNodeOps.FromPath(fxr.Root, path);
                    var parent = FxNodeOps.FindParent(fxr.Root, node);
                    change(fxr, node, parent, parent.Children.IndexOf(node));
                };
                var shown = FxNodeOps.FromPath(host.Root, path);
                yield return Do("duplicateNode", At((_, node, parent, index) => parent.Children.Insert(index + 1, FxClone.Node(node)))) with { Path = path };
                yield return Do("deleteNode", At((_, _, parent, index) => parent.Children.RemoveAt(index))) with { Path = path };
                yield return Do("reparent", At((fxr, node, parent, index) =>
                {
                    parent.Children.RemoveAt(index);
                    fxr.Root.Children.Add(node);
                })) with { Path = path };
                yield return Do("pasteAfter", At((fxr, _, parent, index) =>
                {
                    var copy = FxClone.Node(FXR.Read(TargetBytes).Root.Children[0]);
                    FxNodeOps.FitStateMaps(copy, fxr.States.Count);
                    parent.Children.Insert(index + 1, copy);
                })) with { Path = path };
                yield return Do("pasteChild", At((fxr, node, _, _) =>
                {
                    var copy = FxClone.Node(FXR.Read(TargetBytes).Root.Children[1]);
                    FxNodeOps.FitStateMaps(copy, fxr.States.Count);
                    node.Children.Add(copy);
                })) with { Path = path };
                if (FxProxyOps.Target(shown) == Target && FxProxyOps.ParentRefusal(FxNodeOps.FindParent(host.Root, shown)) == null)
                    yield return Do("inline", At((fxr, _, parent, index) =>
                    {
                        parent.Children.RemoveAt(index);
                        parent.Children.InsertRange(index, FxProxyOps.InlineNodes(FXR.Read(TargetBytes), fxr.States.Count));
                    })) with { Path = path };
                string made = null;
                var extracted = Do("extract", At((fxr, node, parent, index) =>
                {
                    made = Hash(Bytes(FxProxyOps.ExtractEffect(fxr, game, New, node)));
                    parent.Children[index] = FxProxyOps.MakeProxy(New);
                }));
                yield return extracted with { Path = path, Made = made };

                for (var c = 0; c < shown.Configs.Count; c++)
                {
                    var config = c;
                    yield return Do("duplicateConfig", At((_, node, _, _) => node.Configs.Add(FxClone.Config(node.Configs[config])))) with { Path = path, Index = config };
                    foreach (var slot in Enumerable.Range(0, FxSlotOps.SlotsFor(schema, shown.Configs[config].Type, game).Count))
                        if (FxSlotOps.IsNullable(schema, FxSlotOps.SlotsFor(schema, shown.Configs[config].Type, game)[slot], slot))
                            yield return Do("clearSlot", At((_, node, _, _) =>
                            {
                                FxSlotOps.PadTo(node.Configs[config], slot);
                                node.Configs[config].Actions[slot] = FxSlotOps.Empty();
                            })) with { Path = path, Index = config, To = slot };
                }
            }
        }
    }

    /// <summary>Half of a 64-bit FNV-1a.</summary>
    private static string Hash(ReadOnlySpan<byte> data)
    {
        var hash = 0xcbf29ce484222325UL;
        foreach (var b in data)
            hash = (hash ^ b) * 0x100000001b3UL;
        return hash.ToString("x16")[..12];
    }
}
