using System.Reflection;
using System.Text;
using StudioCore.Editors.LuaEditor;
// cs <dir> <rust pack>: the same facts from the C#, compared
Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
StudioCore.Application.Startup.Current = new StudioCore.Application.Startup { Program_Language = "English", SetProgramLanguage = true };
var pack = new BinaryReader(File.OpenRead(args[1]));
string Next() => Encoding.UTF8.GetString(pack.ReadBytes(pack.ReadInt32()));
int same = 0, different = 0, errors = 0, reopen = 0, renamed = 0, incomplete = 0;
while (pack.BaseStream.Position < pack.BaseStream.Length)
{
    string name = Next(), rraw = Next(), rreadable = Next(), rglobals = Next(), rre = Next();
    var data = File.ReadAllBytes(Path.Combine(args[0], name));
    string T(bool r) { try { return LuaDecompile.ToText(data, r); } catch (Exception e) { if (name.Contains("r3_00548")) Console.WriteLine(e.ToString()[..Math.Min(1500, e.ToString().Length)]); return "ERROR"; } }
    var raw = T(false); var readable = T(true);
    string globals; try { globals = string.Join("\n", LuaDecompile.BytecodeGlobals(data)); } catch (Exception) { globals = "ERROR"; }
    var re = LuaCompile.CanReopen(data) ? "true" : "false";
    if (raw == "ERROR") errors++;
    if (re == "true") reopen++;
    if (raw != readable) renamed++;
    if (LuaDecompile.IsIncomplete(raw)) incomplete++;
    if (raw == rraw && readable == rreadable && globals == rglobals && re == rre) same++;
    else { File.WriteAllText("cs_" + name + ".txt", readable); File.WriteAllText("rs_" + name + ".txt", rreadable); }
    if (!(raw == rraw && readable == rreadable && globals == rglobals && re == rre) && ++different <= 10)
        Console.WriteLine($"{name}: raw {raw == rraw}, readable {readable == rreadable}, globals {globals == rglobals}, reopen {re} {rre}");
}
Console.WriteLine($"{same} same, {different} different; {errors} errors, {incomplete} incomplete, {reopen} can reopen, {renamed} renamed");
if (args.Length > 2)
{
    pack.BaseStream.Position = 0;
    for (;;)
    {
        string name = Next(), rraw = Next(), rreadable = Next(), rglobals = Next(), rre = Next();
        if (name != args[2]) continue;
        string t; try { t = LuaDecompile.ToText(File.ReadAllBytes(Path.Combine(args[0], name)), true); } catch (Exception e) { t = e.ToString(); }
        File.WriteAllText("cs.txt", t); File.WriteAllText("rs.txt", rreadable); File.WriteAllText("raw.txt", rraw);
        break;
    }
}
