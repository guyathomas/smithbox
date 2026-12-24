using Andre.Formats;
using Microsoft.Extensions.Logging;
using Smithbox.Parity;
using SoulsFormats;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.MapEditor;
using StudioCore.Editors.ParamEditor;
using StudioCore.Interface;
using StudioCore.Renderer;
using StudioCore.Utilities;
using System.Collections;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.ParityApp.MapGenerators;

/// <summary>
/// The generators, events and object instances of a Dark Souls II map: the objects that the application makes of the rows of six
/// params, what it says about them, and the params that it saves after some edits.
/// </summary>
/// <remarks>
/// Without a renderer it can't draw the places of events, so their objects are added here. The application gives copies the ID of
/// the original, with which it refuses to save the map. Here they get the next free one, as the user would have to do it.
/// </remarks>
public sealed class MapGenerators : IFixtureGenerator
{
    private const string Map = "m10_02_00_00";
    private const BindingFlags All = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;
    private const string EventPlaces = "eventlocation";

    private static readonly string[] Params = ["generatorregistparam", "generatorlocation", "generatorparam", "eventparam", EventPlaces, "mapobjectinstanceparam"];
    private static readonly Errors Log = new();

    public string Crate => "ed-map";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(MapGenerators).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        Environment.CurrentDirectory = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(Environment.CurrentDirectory, "Assets"));
        Startup.Current ??= new Startup { SetProgramLanguage = true, Program_Language = "English" };
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory = LoggerFactory.Create(builder => builder.AddProvider(Log));
        LOC.Setup();
        LOC.Load();
        StudioCore.Smithbox.Instance = Blank<StudioCore.Smithbox>();
        StudioCore.Smithbox.Instance.CurrentBackend = RenderingBackend.OpenGL;

        fixtures.Json("generators/plain.json", Run([[1, 2, 3], [10, 20, 30, 40], [10, 20, 40, 50], [5, 6], [7, 8], [9]],
            ["save", "move generator_20", "move eventloc_8", "copy generator_10", "copy eventloc_7", "copy regist_2", "copy event_6", "copy objinstance_9", "save",
                "delete generator_40", "delete event_5", "copy generator_30", "copy generator_50", "delete regist_1", "save"]));
        fixtures.Json("generators/duplicates.json", Run([[1, 2, 1], [10, 20, 10, 30], [20, 10, 10, 40, 40, 20], [5, 5, 6], [7, 8], [9, 9]], ["save", "delete event_5", "save"]));
        fixtures.Json("generators/missing.json", Run([[1], [10], null, [5], null, [9]], []));
    }

    private static T Blank<T>() where T : class
    {
        var made = (T)RuntimeHelpers.GetUninitializedObject(typeof(T));
        GC.SuppressFinalize(made);
        return made;
    }

    private static void Set(object target, string name, object value)
    {
        for (var type = target.GetType(); type != null; type = type.BaseType)
        {
            if (type.GetField(name, All) is { } field) { field.SetValue(target, value); return; }
            if (type.GetProperty(name, All) is { CanWrite: true } property) { property.SetValue(target, value); return; }
        }
        throw new MissingMemberException(target.GetType().Name, name);
    }

    ///------------------------------------------------------------
    /// The files
    ///------------------------------------------------------------
    private static Param NewParam(string def, IEnumerable<(int Id, string Name)> rows, Action<Param.Row> fill)
    {
        var param = new Param(PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", "DS2S", "Defs", def + ".xml"), true), false, ulong.MaxValue)
        {
            Format2D = Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset,
            Format2E = Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
            ParamdefFormatVersion = 203
        };
        foreach (var (id, name) in rows)
        {
            var row = new Param.Row(id, name, param);
            row.SetRawData(new byte[param.RowSize]);
            fill(row);
            param.AddRow(row);
        }
        return param;
    }

    private static IEnumerable<(string, byte[])> Files(int[][] ids)
    {
        byte[] start = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
        var enemies = NewParam("CHR_PARAM", [(100, "first"), (200, "second")], row => row["modelId"].Value.SetValue(row.ID == 100 ? 120 : 5010));
        var binder = new BND4 { Version = "14.04.21", Files = [new BinderFile(SoulsFormats.Binder.FileFlags.Flag1, 0, "EnemyParam.param", enemies.Write(DCXType.None))] };
        byte[] counter = [0x80, .. start, 0, 0, 0, 1];
        yield return ("enc_regulation.bnd.dcx", [.. start, .. new byte[21], .. SoulsFormats.Util.CryptographyUtility.EncryptAesCtr(binder.Write(), SoulsFormats.Util.Keys.DS2_REGULATION_KEY, counter)]);

        string[] defs = ["GENERATOR_REGIST_PARAM", "GENERATOR_LOCATION_PARAM", "GENERATOR_PARAM", "EVENT_PARAM", "GENERAL_LOCATION_EVENT_PARAM_ST", "MAP_OBJECT_INSTANCE_PARAM"];
        var next = 0;
        foreach (var ((name, def), rows) in Params.Zip(defs).Zip(ids))
        {
            if (rows == null) continue;
            // Every third row has a name of its own
            yield return ($"Param/{name}_{Map}.param", NewParam(def, rows.Select((id, i) => (id, i % 3 == 1 ? $"{name} 名 {i}" : null)), row =>
            {
                next++;
                foreach (var column in row.Columns)
                {
                    var cell = row[column.Def.InternalName].Value;
                    if (column.Def.DisplayType == PARAMDEF.DefType.f32)
                        cell.SetValue(column.Def.InternalName.StartsWith("Scale") ? next / 4f : column.Def.InternalName.StartsWith("Rot") ? next * 7 % 180 : next * 1.5f);
                }
                row["GeneratorRegistParam"]?.SetValue(row.ID / 10);
                row["EnemyId"]?.SetValue(row.ID * 100);
            }).Write(DCXType.None));
        }
    }

    private static object Run(int[][] ids, string[] commands)
    {
        var temp = Directory.CreateTempSubdirectory("MapGenerators").FullName;
        try
        {
            Directory.CreateDirectory(Path.Join(temp, "project"));
            foreach (var (path, content) in Files(ids))
            {
                var file = Path.Join(temp, "game", path);
                Directory.CreateDirectory(Path.GetDirectoryName(file));
                File.WriteAllBytes(file, content);
            }
            var files = Directory.GetFiles(temp, "*", SearchOption.AllDirectories).Order(StringComparer.Ordinal)
                .ToDictionary(f => Path.GetRelativePath(temp, f).Replace('\\', '/'), f => Convert.ToBase64String(File.ReadAllBytes(f)));

            var project = new ProjectEntry { Descriptor = new ProjectDescriptor { ProjectName = "Test", ProjectType = ProjectType.DS2S, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game") } };
            project.VFS = new ProjectVFS(project);
            project.VFS.Initialize();
            project.Handler = new ProjectEditorHandler(project) { ParamEditor = Blank<ParamEditorScreen>() };
            Set(project.Handler.ParamEditor, "Project", project);
            project.Handler.ProjectData = new ProjectData(project);
            var data = project.Handler.ParamData = new ParamData(project);
            data.SetupParamDefs().Wait();
            data.PrimaryBank = new("Primary", project, project.VFS.FS);
            data.PrimaryBank.Load().Wait();
            Log.Take();

            var world = new World(project);
            var loaded = world.Load();
            var steps = commands.Select(command => new { Command = command, State = world.Do(command) }).ToArray();
            return new { Files = files, Log = loaded, Objects = world.Before, Steps = steps };
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    ///------------------------------------------------------------
    /// The map
    ///------------------------------------------------------------
    private sealed class World
    {
        private readonly ProjectEntry _project;
        private readonly MapUniverse _universe = Blank<MapUniverse>();
        private readonly MapContainer _map;

        public World(ProjectEntry project)
        {
            _project = project;
            var view = Blank<MapEditorView>();
            view.Project = project;
            Set(view, "Universe", _universe);
            Set(_universe, "Project", project);
            Set(_universe, "View", view);
            _map = new MapContainer(view, Map);
        }

        public string[] Before { get; private set; }

        public string[] Load()
        {
            var rows = new List<Param.Row>();
            if (_project.Handler.ParamData.PrimaryBank.Params.TryGetValue($"{EventPlaces}_{Map}", out var places))
            {
                rows = [.. places.Rows];
                places.ClearRows();
            }
            try
            {
                _universe.LoadDS2Generators(Map, _map);
            }
            // The last thing it does is to load the models of the characters
            catch (Exception e) when (e.StackTrace.Contains("LoadAssets"))
            {
            }
            var at = _map.Objects.FindIndex(o => o is MsbEntity { Type: MsbEntityType.DS2ObjectInstance });
            foreach (var row in rows)
            {
                places.AddRow(row);
                if (!_map.DS2GeneratorsLoaded) continue;
                if (string.IsNullOrEmpty(row.Name))
                    row.Name = "eventloc_" + row.ID;
                var entity = new MsbEntity(_universe, _map, row, MsbEntityType.DS2EventLocation);
                GC.SuppressFinalize(entity);
                _map.Objects.Insert(at++, entity);
                _map.MapOffsetNode.AddChild(entity);
            }
            Before = Objects();
            return Log.Take();
        }

        private static int Id(Entity entity) => entity.WrappedObject is MergedParamRow merged ? merged.ID : ((Param.Row)entity.WrappedObject).ID;

        // An entity keeps the name that it had when somebody first asked
        private static string Name(Entity entity) => entity.WrappedObject is MergedParamRow merged ? merged.Name : ((Param.Row)entity.WrappedObject).Name;

        private string[] Objects() => _map.Objects.OfType<MsbEntity>().Select(o =>
        {
            var rows = o.WrappedObject is MergedParamRow merged ? $"{(merged.GetRow("generator-loc") == null ? "" : "location")}{(merged.GetRow("generator") == null ? "" : "row")}" : "row";
            return $"{o.Type}|{Id(o)}|{Name(o)}|{rows}|{(o.Parent == _map.MapOffsetNode ? "offset" : "")}|{o.ModelName}";
        }).ToArray();

        public string[] Do(string command)
        {
            if (command == "save")
                return Save();
            var (verb, start) = (command.Split(' ')[0], command.Split(' ')[1]);
            // `{kind}_{ID}`, whatever its name is
            var type = start.Split('_')[0] switch
            {
                "generator" => MsbEntityType.DS2Generator, "regist" => MsbEntityType.DS2GeneratorRegist, "event" => MsbEntityType.DS2Event,
                "eventloc" => MsbEntityType.DS2EventLocation, _ => MsbEntityType.DS2ObjectInstance
            };
            var number = int.Parse(start.Split('_')[1]);
            var entity = _map.Objects.OfType<MsbEntity>().First(o => o.Type == type && Id(o) == number);
            var index = _map.Objects.IndexOf(entity);
            switch (verb)
            {
                case "delete":
                    _map.Objects.RemoveAt(index);
                    entity.Parent?.RemoveChild(entity);
                    break;
                case "copy":
                    var copy = (MsbEntity)entity.Clone();
                    GC.SuppressFinalize(copy);
                    var next = _map.Objects.OfType<MsbEntity>().Where(o => o.Type == type).Max(Id) + 1;
                    var name = $"{start.Split('_')[0]}_";
                    if (Name(copy) == name + number)
                        SetValue(copy, "Name", name + next);
                    SetValue(copy, "ID", next);
                    _map.Objects.Insert(index + 1, copy);
                    entity.Parent?.AddChild(copy);
                    break;
                case "move":
                    entity.GetUpdateTransformAction(new Transform(new Vector3(1, -2.5f, 3), new Vector3(0.25f, 0.5f, -0.75f))).Execute();
                    break;
            }
            return Objects();
        }

        private static void SetValue(MsbEntity entity, string name, object value) =>
            entity.WrappedObject.GetType().GetProperty(name).SetValue(entity.WrappedObject, value);

        /// <summary>The bytes of the params, or why there are none.</summary>
        private string[] Save()
        {
            var made = (IEnumerable)typeof(MapUniverse).GetMethod("SerializeDS2Generators", All).Invoke(_universe, [_map]);
            if (made == null)
                return Log.Take();
            return made.Cast<object>().Select(pair =>
            {
                var (param, path) = ((Param, string))pair;
                return $"{Path.GetFileName(path)} {Convert.ToBase64String(param.Write(DCXType.None))}";
            }).ToArray();
        }
    }

    private sealed class Errors : ILoggerProvider, ILogger
    {
        public List<string> Lines { get; } = [];

        /// <summary>Without those of the models, which other threads look for in vain.</summary>
        public string[] Take()
        {
            lock (Lines)
            {
                string[] lines = [.. Lines.Where(line => line.Contains("ID") || line.Contains(Map))];
                Lines.Clear();
                return lines;
            }
        }

        public ILogger CreateLogger(string category) => this;

        public IDisposable BeginScope<T>(T state) => null;

        public bool IsEnabled(LogLevel level) => level >= LogLevel.Error;

        public void Log<T>(LogLevel level, EventId id, T state, Exception exception, Func<T, Exception, string> format)
        {
            if (!IsEnabled(level)) return;
            lock (Lines)
                Lines.Add(format(state, exception));
        }

        public void Dispose() { }
    }
}
