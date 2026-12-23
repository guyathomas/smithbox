using Andre.Core.Util;
using Andre.IO.VFS;
using Microsoft.Extensions.Logging;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using System.Reflection;

namespace Smithbox.Parity.CoreVfsFixtures;

/// <summary>Which file the project's file systems give, how it compares with the game's, and what a save leaves on disk.</summary>
public sealed class CoreVfs : IFixtureGenerator
{
    public string Crate => "sb-project";

    private const string Both = "/chr/c1000.anibnd.dcx";
    private const string First = "/chr/c1000.chrbnd.dcx";
    private const string Second = "/param/gameparam/gameparam.parambnd.dcx";
    private const string Unknown = "/unknown/file.bin";

    public void Generate(Fixtures fixtures)
    {
        // The dictionaries are read from the working directory
        var project = typeof(CoreVfs).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(project, "..", "..", "src", "Smithbox.Data"));
        Startup.Current ??= new Startup();
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= LoggerFactory.Create(_ => { });

        var temp = Directory.CreateTempSubdirectory("CoreVfs").FullName;
        try
        {
            Reading(fixtures, Path.Join(temp, "reading"));
            Saving(fixtures, Path.Join(temp, "saving"));
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private static byte[] Text(string text) => System.Text.Encoding.ASCII.GetBytes(text);

    private static string Hex(ReadOnlySpan<byte> data) => Convert.ToHexString(data);

    private static void Put(string root, string path, byte[] data)
    {
        var file = Path.Join(root, path);
        Directory.CreateDirectory(Path.GetDirectoryName(file));
        File.WriteAllBytes(file, data);
    }

    private static Dictionary<string, string> Tree(string root) => Directory.EnumerateFiles(root, "*", SearchOption.AllDirectories)
        .ToDictionary(f => Path.GetRelativePath(root, f), f => Hex(File.ReadAllBytes(f)))
        .OrderBy(f => f.Key, StringComparer.Ordinal).ToDictionary(f => f.Key, f => f.Value);

    private static void Archive(string game, string name, params (string Path, byte[] Data)[] files)
    {
        var bdt = new BinaryWriterEx(false);
        bdt.WriteASCII("BDF4 data", true);
        var bhd = new BHD5(BHD5.Game.DarkSouls3) { Salt = "salt", Buckets = [[], []] };
        foreach (var (path, data) in files)
        {
            bdt.Pad(0x10);
            var hash = BhdDictionary.ComputeHash(path, BHD5.Game.DarkSouls3);
            bhd.Buckets[(int)(hash % 2)].Add(new BHD5.FileHeader { FileNameHash = hash, FileOffset = bdt.Position, PaddedFileSize = data.Length, UnpaddedFileSize = data.Length });
            bdt.WriteBytes(data);
        }
        using var header = new MemoryStream();
        bhd.Write(header);
        Put(game, $"{name}.bhd", header.ToArray());
        Put(game, $"{name}.bdt", bdt.FinishBytes());
    }

    private static ProjectEntry Open(string root, ProjectType type)
    {
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor
            {
                ProjectName = "Test",
                ProjectType = type,
                ProjectPath = Path.Join(root, "project"),
                DataPath = Path.Join(root, "game")
            }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        return entry;
    }

    private static void Reading(Fixtures fixtures, string root)
    {
        var (game, project) = (Path.Join(root, "game"), Path.Join(root, "project"));
        var data = Text("the same data, compressed in two ways");
        Archive(game, "Data1", (Both, Text("Data1")), (First, DCX.Compress(data, DCX.Type.DCX_DFLT_10000_44_9)), (Unknown, Text("unknown")));
        Archive(game, "Data2", (Both, Text("Data2")), (Second, Text("Data2 param")), ("/chr/c1000.texbnd.dcx", Text("same")));
        Put(game, Second, Text("loose param"));
        Put(game, "regulation.bin", Text("loose regulation"));
        Put(project, First, DCX.Compress(data, DCX.Type.DCX_DFLT_10000_24_9));
        Put(project, "/chr/c1000.texbnd.dcx", Text("same"));
        Put(project, "/chr/new.bin", Text("new"));
        Put(project, "regulation.bin", Text("mod regulation"));
        Put(project, "/.smithbox/Project/x.json", Text("{}"));

        string[] paths = [Both, First, Second, Unknown, "/chr/c1000.texbnd.dcx", "/chr/new.bin", "regulation.bin", @"\Chr\C1000.ANIBND.dcx", "/chr//c1000.anibnd.dcx/", "/missing.bin", "/chr"];
        string[] folders = ["/", "/chr", "/param", "/param/gameparam", "/missing", "/unknown"];
        var cases = new List<object>();
        foreach (var preferLoose in new[] { false, true })
        {
            CFG.Current.Project.Project_VFS_Prefer_Loose_Files = preferLoose;
            var vfs = Open(root, ProjectType.DS3).VFS;
            string Read(VirtualFileSystem fs, string path) => fs.ReadFile(path) is { } found ? Hex(found.Span) : null;
            VanillaStatus Status(string path)
            {
                vfs.FileStatus(path);
                Thread.Sleep(300);
                return vfs.FileStatus(path);
            }
            object List(VirtualFileSystem fs, string path)
            {
                var folder = fs.GetDirectory(path);
                return new
                {
                    Folders = folder?.EnumerateDirectoryNames().Order(StringComparer.Ordinal).ToArray() ?? [],
                    Files = folder?.EnumerateFileNames().Order(StringComparer.Ordinal).ToArray() ?? []
                };
            }
            cases.Add(new
            {
                PreferLoose = preferLoose,
                Files = paths.Select(path => new
                {
                    Path = path,
                    Merged = Read(vfs.FS, path),
                    Vanilla = Read(vfs.VanillaFS, path),
                    Project = Read(vfs.ProjectFS, path),
                    GameFolder = Read(vfs.VanillaRealFS, path),
                    Archives = Read(vfs.VanillaBinderFS, path),
                    Status = Status(path)
                }).ToArray(),
                Folders = folders.Select(path => new { Path = path, Merged = List(vfs.FS, path), Vanilla = List(vfs.VanillaFS, path) }).ToArray()
            });
            vfs.Dispose();
        }
        fixtures.Json("vfs/reading.json", new { Game = Tree(game), Project = Tree(project), Cases = cases });
        CFG.Current.Project.Project_VFS_Prefer_Loose_Files = false;
    }

    private static void Saving(Fixtures fixtures, string root)
    {
        var cases = new List<object>();
        // Not the comprehensive backups: on Linux the C# takes their full path for one inside the project, and the save fails
        foreach (var prev in new[] { true, false })
        {
            CFG.Current.Project.Project_Enable_Backup_Saves = prev;
            var folder = Path.Join(root, prev.ToString());
            var project = Path.Join(folder, "project");
            Directory.CreateDirectory(project);
            Put(folder, "game/map/a.bin", Text("plain"));
            Put(folder, "game/map/a.bin.dcx", DCX.Compress(Text("plain"), DCX.Type.DCX_DFLT_10000_24_9));
            var entry = Open(folder, ProjectType.DES);
            foreach (var text in new[] { "first", "second" })
            {
                ProjectUtils.WriteBytesWithBackup(entry, entry.VFS.ProjectFS, "/map/a.bin.dcx", Text(text), DCX.Type.DCX_DFLT_10000_24_9);
                ProjectUtils.WriteBytesWithBackup(entry, entry.VFS.ProjectFS, "/map/b.bin", Text(text), DCX.Type.None);
            }
            entry.VFS.ProjectFS.WritePair("/map/c.bhd", Text("header"), "/map/c.bdt", Text("data"));
            entry.VFS.Dispose();
            cases.Add(new { Prev = prev, Project = Tree(project) });
        }
        fixtures.Json("vfs/saving.json", new { Game = Tree(Path.Join(root, "True", "game")), Cases = cases });
    }
}
