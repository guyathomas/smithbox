using Andre.Formats;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.ParamEditor;
using System.Reflection;

namespace Smithbox.Parity.ParamReferencesFixtures;

/// <summary>
/// The rows that values lead to (ParamReferenceResolver) and the curves that rows stand for (ParamUtils).
/// </summary>
public sealed class ParamReferences : IFixtureGenerator
{
    public string Crate => "ed-param";

    public void Generate(Fixtures fixtures)
    {
        var root = typeof(ParamReferences).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(Environment.CurrentDirectory, "Assets"));
        Startup.Current ??= new Startup();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        CFG.Current ??= new CFG();
        fixtures.Json("references/curves.json", Curves());
    }

    private static List<object> Curves()
    {
        var curves = new List<object>();
        foreach (var game in new[] { ProjectType.DES, ProjectType.DS1R, ProjectType.BB, ProjectType.DS3, ProjectType.ER })
        {
            var folder = Path.Join(AppContext.BaseDirectory, "Assets", "PARAM", game.ToString());
            var def = PARAMDEF.XmlDeserialize(Path.Join(folder, "Defs", "CalcCorrectGraph.xml"), true);
            var meta = new ParamMeta(null);
            meta.XmlDeserialize(Path.Join(folder, "Param Meta", "CalcCorrectGraph.xml"), def);
            var random = new Random((int)game);
            for (var id = 0; id < 6; id++)
            {
                var param = new Param(def, false, 0);
                var row = new Param.Row(id, "row", param);
                param.AddRow(row);
                var values = new Dictionary<string, float>();
                void Set(string name, double value)
                {
                    var column = param[name];
                    column.SetValue(row, Convert.ChangeType(value, column.GetValue(row).GetType()));
                    values[name] = Convert.ToSingle(column.GetValue(row));
                }
                // The second curve has two stages at one place, the fourth goes down, the last is too short
                var at = id == 5 ? 4.0 : random.Next(0, 3);
                foreach (var (name, index) in meta.CalcCorrectDef.stageMaxVal.Select((name, index) => (name, index)))
                {
                    Set(name, id == 5 ? at - index : at);
                    at += id == 1 && index == 1 ? 0 : random.Next(1, 40);
                }
                foreach (var (name, index) in meta.CalcCorrectDef.stageMaxGrowVal.Select((name, index) => (name, index)))
                    Set(name, id == 3 ? 100 - 20 * index : index * 25 + Math.Round(random.NextDouble() * 10, 2));
                foreach (var name in meta.CalcCorrectDef.adjPoint_maxGrowVal)
                    Set(name, Math.Round(random.NextDouble() * 4 - 2, 1));
                Set(meta.SoulCostDef.init_inclination_soul, Math.Round(random.NextDouble(), 3));
                Set(meta.SoulCostDef.adjustment_value, random.Next(0, 100));
                Set(meta.SoulCostDef.boundry_inclination_soul, Math.Round(random.NextDouble() / 10, 3));
                Set(meta.SoulCostDef.boundry_value, random.Next(80, 120));
                var (correct, start, min, max) = ParamUtils.getCalcCorrectedData(meta.CalcCorrectDef, row);
                var (cost, most) = ParamUtils.getSoulCostData(meta.SoulCostDef, row);
                curves.Add(new
                {
                    Game = game.ToString(),
                    Fields = values,
                    CalcCorrect = new { Start = start, Min = min, Max = max, Values = correct },
                    // Every 50th level
                    SoulCost = new { Max = most, cost.Length, Values = cost.Where((_, level) => level % 50 == 0) }
                });
            }
        }
        return curves;
    }
}
