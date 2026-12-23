// dllhost <chunk prefix> <in dir> <out dir>: compiles every .lua of a folder with the real lua502.dll
using System.Text;
using LuaCompiler;
using LuaCompiler.Compilers;
Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
var latin = Encoding.Latin1;
foreach (var f in Directory.GetFiles(args[0], "*.lua").OrderBy(x => x, StringComparer.Ordinal))
{
    var name = Path.GetFileName(f);
    var outBase = Path.Combine(args[1], name);
    try { File.WriteAllBytes(outBase + ".luac", new Lua50Compiler().CompileSource(latin.GetString(File.ReadAllBytes(f)), latin, "@" + name)); }
    catch (CompileException e) { File.WriteAllBytes(outBase + ".err", latin.GetBytes(e.Message)); }
}
