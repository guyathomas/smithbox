using SoulsFormats;
using System.Reflection;

namespace Smithbox.Parity.MsbTables;

public static class Program
{
    /// <summary>MsbTables [class] [folder]: writes the tables of a map format, such as MSBE, into the folder.</summary>
    public static int Main(string[] args)
    {
        if (args.Length < 1)
        {
            Console.Error.WriteLine("MsbTables <C# class> [<module folder>]");
            return 1;
        }
        var paths = typeof(Program).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().ToDictionary(a => a.Key, a => a.Value);
        var source = new Source(Path.GetFullPath(paths["FormatsDirectory"]));
        var game = typeof(MSBE).Assembly.GetType("SoulsFormats." + args[0]) ?? throw new ArgumentException($"No format {args[0]}");
        var generator = new Generator(source, game);
        generator.Run();
        foreach (var line in generator.Report.Lines)
            Console.WriteLine(line);
        foreach (var hook in generator.Hooks)
            Console.WriteLine($"HOOK {hook.Name} on {hook.Type}\n  read:\n    {hook.Read.Replace("\n", "\n    ")}\n  write:\n    {hook.Write.Replace("\n", "\n    ")}");
        if (args.Length > 1)
            generator.Write(args[1]);
        return 0;
    }
}
