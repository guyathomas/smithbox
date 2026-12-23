using System.Reflection; using System.Text.Json; using System.Text;
using Andre.Formats; using Microsoft.Extensions.Logging; using Smithbox.ParityApp.LuaSim; using SoulsFormats; using SoulsFormats.Util; using StudioCore.Application; using StudioCore.Editors.LuaEditor;
static class Params
{
    const BindingFlags Any = BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public;
    static object Get(string name) => typeof(ScriptLuaSim).GetField(name, Any).GetValue(null);
    static object Call(string name, params object[] a) => typeof(ScriptLuaSim).GetMethods(Any).First(m => m.Name == name && m.GetParameters().Length == a.Length && m.GetParameters().Zip(a).All(p => p.Second == null || p.First.ParameterType.IsInstanceOfType(p.Second))).Invoke(null, a);
    public static void Run(StreamWriter o, int from, int count)
    {
        var data = "/home/user/wt/lua-sim/src/Smithbox.Data";
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside)) Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        CFG.Current ??= new CFG(); StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });
        Environment.CurrentDirectory = data;
        var npcRows = (int[])Get("NpcRows"); var thinkRows = (int[])Get("ThinkRows"); var goals = (int?[])Get("Goals"); var chars = (string[])Get("Characters");
        var games = (Array)Get("Games");
        for (var i = from; i < from + count; i++)
        {
            var r = new Random(i);
            int Id() { var c = r.Next(1000, 1006) + (r.Next(8) == 0 ? 8994 : 0); return r.Next(9) switch { 0 => c * 10000, 1 => c * 10000 + r.Next(3), 2 => c * 1000 + r.Next(3), 3 => c * 100 + r.Next(2), 4 => -c * 10000, 5 => new[] { 0, 1, -1, 999, 99999, 100000, 9999999, 99999999, 100000000, int.MaxValue, int.MinValue }[r.Next(11)], 6 => r.Next(int.MinValue, int.MaxValue), _ => c * 10000 + r.Next(2) }; }
            for (var k = 0; k < npcRows.Length; k++) npcRows[k] = Id();
            for (var k = 0; k < thinkRows.Length; k++) thinkRows[k] = r.Next(2) == 0 ? npcRows[r.Next(npcRows.Length)] : Id();
            for (var k = 1; k < goals.Length; k++) goals[k] = r.Next(5) == 0 ? r.Next() : r.Next(-1, 6);
            for (var k = 0; k < chars.Length; k++) chars[k] = $"c{r.Next(999, 1007) + (r.Next(8) == 0 ? 8993 : 0):D4}";
            dynamic game = null; var g = games.GetValue(i % games.Length); var type = (ProjectType)g.GetType().GetProperty("Type").GetValue(g); var version = (string)g.GetType().GetProperty("Version").GetValue(g);
            var path = (string)g.GetType().GetProperty("Path").GetValue(g); var comp = (DCX.Type)g.GetType().GetProperty("Compression").GetValue(g);
            int[] effects = [10, 20, 20, r.Next(100), 40];
            var files = new[] { ("NpcParam", npcRows), ("NpcThinkParam", thinkRows), ("SpEffectParam", effects) }.Select((p, index) =>
            {
                var param = (Param)Call("Rows", g, p.Item1, p.Item2, r);
                foreach (var row in param.Rows)
                    foreach (var cell in row.Cells)
                    {
                        var name = cell.Def.InternalName.ToLowerInvariant();
                        var mine = name.StartsWith("speffectid") || name.StartsWith("modeldispmask") || name is "animidoffset" or "animidoffset2" or "behaviorvariationid" or "hitradius" or "turnvellocity" or "normalchangemodelid" or "normalchangeanimchrid" or "normalchangetexchrid" or "logicid" or "battlegoalid" or "maxbackhomedist" or "eye_dist" or "ear_dist";
                        if (!mine || r.Next(2) == 0) continue;
                        cell.SetValue(cell.Value switch
                        {
                            int => name.StartsWith("speffectid") ? r.Next(7) switch { 0 => int.MaxValue, 1 => int.MinValue, 2 => 0, _ => effects[r.Next(5)] } : name.StartsWith("normal") ? r.Next(998, 1008) : r.Next(4) == 0 ? r.Next(int.MinValue, int.MaxValue) : r.Next(-1, 6),
                            uint => (uint)(name.StartsWith("speffectid") ? effects[r.Next(5)] : r.Next(4) == 0 ? r.Next() : r.Next(0, 6)),
                            short => name.StartsWith("normal") ? (short)r.Next(998, 1008) : (short)r.Next(short.MinValue, short.MaxValue), ushort => (ushort)r.Next(0, 65536),
                            byte => (byte)(name.StartsWith("modeldisp") ? r.Next(2) : r.Next(256)), sbyte => (sbyte)r.Next(-128, 128),
                            float => new[] { 0f, -0f, 1.1f, 1e-30f, -5f, float.NaN, float.PositiveInfinity, 359.99f, (float)r.NextDouble() }[r.Next(9)],
                            var other => other,
                        });
                    }
                return new BinderFile(SoulsFormats.Binder.FileFlags.Flag1, index, $"N:/GAME/data/param/{p.Item1}.param", param.Write());
            }).ToList();
            var binder = new BND4 { Files = files, Version = version, Compression = comp }; var iv = new byte[16];
            var file = type switch
            {
                ProjectType.DES or ProjectType.DS1R => new BND3 { Files = files, Version = version }.Write(comp),
                ProjectType.DS3 => SFUtil.EncryptDS3Regulation(binder, iv), ProjectType.ER => SFUtil.EncryptERRegulation(binder, iv), ProjectType.AC6 => SFUtil.EncryptAC6Regulation(binder, iv), _ => binder.Write(comp),
            };
            var temp = Directory.CreateTempSubdirectory("lua-sim2").FullName;
            try
            {
                Directory.CreateDirectory(Path.Join(temp, "project")); var at = Path.Join(temp, "game", path); Directory.CreateDirectory(Path.GetDirectoryName(at)); File.WriteAllBytes(at, file);
                List<string> expected;
                try { expected = (List<string>)typeof(ScriptLuaSim).GetMethods(Any).First(m => m.Name == "Npcs" && m.GetParameters()[0].ParameterType == typeof(ProjectEntry)).Invoke(null, [Call("Open", type, temp)]); }
                catch (TargetInvocationException e) { Console.Error.WriteLine($"{i} {type} {e.InnerException.GetType().Name} {e.InnerException.StackTrace.Split('\n')[1]}"); continue; }
                o.WriteLine(JsonSerializer.Serialize(new { Game = type.ToString(), Path = path, Characters = chars, Goals = goals, File = Convert.ToBase64String(file), Expected = expected }, ScriptLuaSim.Json));
            }
            finally { Directory.Delete(temp, true); }
        }
    }
}
