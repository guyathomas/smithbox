using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.TimeActEditor;
using StudioCore.Interface;

namespace Smithbox.Parity.ScriptTaePlaybackFixtures;

/// <summary>
/// Run the application's simulation on generated events using the games' actual XML templates and metadata.
/// Samples go backwards as well as forwards, and overlap operations that persist with ones that expire.
/// </summary>
public sealed class ScriptTaePlayback : IFixtureGenerator
{
    public string Crate => "ed-tae";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(ScriptTaePlayback).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
            .First(a => a.Key == "ProjectDirectory").Value;
        var assets = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data", "Assets"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, assets);
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        LOC.Setup();
        LOC.Load();
        var options = CFG.Current.TimeActEditor;
        var target = options.TimeActEditor_Turn_Target_Angle;
        var assume = options.TimeActEditor_Assume_SpEffects;
        try
        {
            var games = new[] {ProjectType.ER, ProjectType.DS3, ProjectType.SDT, ProjectType.DS1};
            fixtures.Json("playback/simulation.json", games.Select(Samples).ToArray());
        }
        finally
        {
            options.TimeActEditor_Turn_Target_Angle = target;
            options.TimeActEditor_Assume_SpEffects = assume;
        }
    }

    private static object Samples(ProjectType game)
    {
        var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Playback", ProjectType = game } };
        project.Handler = new ProjectEditorHandler(project);
        project.Handler.ProjectData = new ProjectData(project);
        var data = project.Handler.TimeActData = new TimeActData(project);
        var source = (TimeActContainerWrapper)RuntimeHelpers.GetUninitializedObject(typeof(TimeActContainerWrapper));
        source.Name = "c1234";
        var def = data.GetTemplate(source);
        var animation = new TAE.Animation(100, new TAE.Animation.AnimMiniHeader.Standard(), "");
        void Add(int id, float start, float end, params (string Field, object Value)[] values)
        {
            var ev = new TAE.Event(start, end, id, 0, false, def[id]);
            foreach (var (key, value) in values)
                ev.Parameters[key] = Convert.ChangeType(value, ev.Parameters[key].GetType());
            animation.Events.Add(ev);
        }

        switch (game)
        {
            case ProjectType.ER:
                Add(0, .25f, .75f, ("FlagType", 3), ("StateInfo", 15));
                Add(16, 0, .325f);
                Add(32, .1f, .4f, ("WeaponStyle", 2));
                Add(193, .125f, 100, ("OpacityAtEventStart", .95f), ("OpacityAtEventEnd", -.4f));
                Add(224, .0f, 100, ("TurnSpeed", 40f));
                Add(224, .2f, .65f, ("TurnSpeed", 120f));
                Add(224, .35f, .5f, ("TurnSpeed", -15f));
                Add(233, .125f, .22f, ("Mask0", 1), ("Mask1", 0), ("Mask2", -1));
                Add(601, .05f, .8f, ("AnimType", 1), ("WeightAtEventStart", .3f), ("WeightAtEventEnd", .9f), ("SpEffectID_Exist", 7));
                Add(602, .25f, .6f, ("StayAnimType", 1), ("WeightAtEventStart", -.25f), ("WeightAtEventEnd", .75f));
                Add(609, .3f, 100, ("StayAnimType1", 2), ("StayAnimType2", 3), ("WeightAtEventStart", .2f), ("WeightAtEventEnd", 1.1f));
                Add(608, .2f, 100, ("SpeedAtStart", 2f), ("SpeedAtEnd", 0f));
                Add(608, .6f, .9f, ("SpeedAtStart", .2f), ("SpeedAtEnd", .65f));
                Add(710, .1f, .7f, ("LeftHand", true), ("RightHand_WithScabbard", true));
                Add(711, .2f, .8f, ("Mask0", true));
                Add(712, .375f, .875f, ("RHModel0ChangeType", 2));
                Add(713, .3f, .6f, ("Mask1", true));
                break;
            case ProjectType.DS3:
                Add(603, .1f, .95f, ("AnimSpeed", 22));
                Add(603, .2f, .4f, ("AnimSpeed", 0));
                Add(603, .5f, 100, ("AnimSpeed", 12));
                break;
            case ProjectType.SDT:
                Add(715, .15f, .8f, ("WeaponModelType", 0), ("Model0DummyPolyID", 101));
                Add(715, .3f, .7f, ("WeaponModelType", 1), ("Model0DummyPolyID", 1));
                break;
            case ProjectType.DS1:
                Add(303, .1f, .2f, ("AnimID", 40003));
                Add(303, .5f, .55f, ("AnimID", 40003));
                break;
        }

        var sim = new TimeActSimulation(null, project);
        object At(float time, bool assume, float target)
        {
            CFG.Current.TimeActEditor.TimeActEditor_Assume_SpEffects = assume;
            CFG.Current.TimeActEditor.TimeActEditor_Turn_Target_Angle = target;
            sim.Update(animation, time, 1);
            return new
            {
                time, assume, target,
                speed = sim.SpeedMultiplier, speedEvent = animation.Events.IndexOf(sim.SpeedEvent),
                masks = string.Concat(sim.MaskOverrides.Select(x => x == null ? '-' : x.Value ? '1' : '0')),
                style = sim.WeaponStyle,
                locations = sim.WeaponLocationEvents.Select(e => animation.Events.IndexOf(e)).ToArray(),
                hidden = new[] { sim.HideRightWeapon, sim.HideLeftWeapon },
                dummies = new[] { sim.RightWeaponDummy, sim.LeftWeaponDummy },
                turn = sim.Turn, hasTurns = sim.HasTurnEvents, opacity = sim.Opacity,
                layers = sim.AdditiveLayers.Select(x => new { id = x.AnimationId, time = x.Time, weight = x.Weight, oneShot = x.OneShot }).ToArray()
            };
        }
        var times = new[] { 0f, .1f, .2f, .45f, .6f, .75f, 1f, .3f, .125f, .66f, .875f, .25f };
        return new
        {
            game, blend = sim.GetBlendDuration(animation),
            events = animation.Events.Select(e => new { id = e.Type, start = e.StartTime, end = e.EndTime, bytes = e.GetParameterBytes(false).Select(b => (int)b).ToArray() }).ToArray(),
            samples = times.Select((t, i) => At(t, i % 2 == 0, i % 3 == 1 ? 80 : -72)).ToArray()
        };
    }
}
