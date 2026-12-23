using Andre.Formats;
using SoulsFormats;
using StudioCore;
using StudioCore.Application;
using StudioCore.Editors.Common;
using StudioCore.Editors.ParamEditor;
using StudioCore.Editors.ProjectileEditor;
using StudioCore.Interface;
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Runtime.CompilerServices;
using Binder = SoulsFormats.Binder;
using DCXType = SoulsFormats.DCX.Type;

namespace Smithbox.Parity.VisualProjectileSimFixtures;

/// <summary>
/// The Projectile Editor's simulation: the rows it reads, the flights it makes of them, and what the editor shows of a small
/// project of Elden Ring. The .bin files are 32-bit words, which the tests read in the order they are written here.
/// </summary>
public sealed class VisualProjectileSim : IFixtureGenerator
{
    public string Crate => "ed-projectile";

    public void Generate(Fixtures fixtures)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        var root = typeof(VisualProjectileSim).Assembly.GetCustomAttributes<AssemblyMetadataAttribute>().First(a => a.Key == "ProjectDirectory").Value;
        var data = Path.GetFullPath(Path.Join(root, "..", "..", "src", "Smithbox.Data"));
        // Some files are read from the working directory, the rest from beside the program
        Environment.CurrentDirectory = data;
        var beside = Path.Join(AppContext.BaseDirectory, "Assets");
        if (!Path.Exists(beside))
            Directory.CreateSymbolicLink(beside, Path.Join(data, "Assets"));
        Startup.Current ??= new Startup();
        Startup.Current.SetProgramLanguage = true;
        Startup.Current.Program_Language = "English";
        CFG.Current ??= new CFG();
        StudioCore.Smithbox.SbLoggerFactory ??= Microsoft.Extensions.Logging.LoggerFactory.Create(_ => { });
        LOC.Setup();
        LOC.Load();

        fixtures.Bytes("projectile_sim/random.bin", RandomNumbers().ToArray());
        fixtures.Bytes("projectile_sim/math.bin", Functions().ToArray());
        fixtures.Bytes("projectile_sim/queue.bin", Queues().ToArray());
        fixtures.Bytes("projectile_sim/rows.bin", Rows.Write().ToArray());
        fixtures.Bytes("projectile_sim/flights.bin", Flights.Write().ToArray());
        fixtures.Json("projectile_sim/editor.json", Editor.Write());
    }

    private static Words RandomNumbers()
    {
        var words = new Words();
        // Among the draws of the last two is one that rounds to 1, which is drawn again
        foreach (var seed in new[] { 0, 1, 2, -1, 42, 161803398, int.MaxValue, int.MinValue, int.MinValue + 1, 801560, 739145 })
        {
            var random = new Random(seed);
            words.Add(seed);
            for (var i = 0; i < 120; i++)
                words.Add(random.NextSingle());
        }
        return words;
    }

    /// <summary>What comes out of a queue, for each number that went in or was taken out</summary>
    private static Words Queues()
    {
        var words = new Words();
        var random = new Random(11);
        float[] priorities = [0, -0f, 1, 1, 1, 2, 2.5f, 3, -4, float.NaN];
        for (var round = 0; round < 40; round++)
        {
            var queue = new PriorityQueue<int, float>();
            for (var i = 0; i < 60; i++)
            {
                var takes = queue.Count > 0 && random.Next(100) < round * 2;
                words.Add(takes);
                if (takes)
                {
                    queue.TryPeek(out _, out var first);
                    words.Add(first, queue.Dequeue());
                    continue;
                }
                // Few priorities, so that many are equal
                var priority = priorities[random.Next(priorities.Length)];
                words.Add(priority, i);
                queue.Enqueue(i, priority);
            }
        }
        return words;
    }

    private static Words Functions()
    {
        var words = new Words();
        float[] values = [0, -0f, 1, -1, 0.1f, 0.7f, 33.3f, 90, 180, 360, -45.5f, 1e-30f, 3e38f, float.NaN, float.PositiveInfinity, float.NegativeInfinity];
        foreach (var x in values)
        {
            words.Add(x, float.DegreesToRadians(x), float.RadiansToDegrees(x), Math.Clamp(x, 0, 1), Math.Clamp(x, -90, 90));
            foreach (var y in values)
                words.Add(MathF.Max(x, y), MathF.Min(x, y), Math.Max(x, y), Math.Min(x, y), float.Lerp(x, y, 0.3f), float.Lerp(0.6f, x, y));
        }
        return words;
    }
}

public sealed class Words
{
    private readonly List<uint> _words = [];

    public int Count => _words.Count;

    public void Add(params object[] values)
    {
        foreach (var value in values)
        {
            switch (value)
            {
                case float v: _words.Add(BitConverter.SingleToUInt32Bits(v)); break;
                case int v: _words.Add((uint)v); break;
                case uint v: _words.Add(v); break;
                case bool v: _words.Add(v ? 1u : 0u); break;
                case Enum v: _words.Add((uint)Convert.ToInt32(v)); break;
                case Vector3 v: Add(v.X, v.Y, v.Z); break;
                case AttackDamage v: Add(v.Physical, v.Magic, v.Fire, v.Lightning, v.Dark, v.Stamina); break;
                default: throw new ArgumentException($"{value?.GetType()} has no form here.");
            }
        }
    }

    public void AddList(IReadOnlyCollection<int> ids)
    {
        Add(ids.Count);
        foreach (var id in ids)
            Add(id);
    }

    /// <summary>Other words, after their number</summary>
    public void AddPart(Words other)
    {
        Add(other.Count);
        _words.AddRange(other._words);
    }

    /// <summary>Bytes, padded with 0 to whole words</summary>
    public void AddBytes(byte[] bytes)
    {
        for (var i = 0; i < bytes.Length; i += 4)
            _words.Add((uint)Enumerable.Range(0, 4).Where(b => i + b < bytes.Length).Sum(b => (long)bytes[i + b] << b * 8));
    }

    public void AddAttack(AttackDefinition attack)
    {
        Add(attack != null);
        if (attack != null)
            Add(attack.RowId, attack.Flat, attack.Correction, attack.Radius);
    }

    public void AddBullet(BulletDefinition b)
    {
        Add(b.RowId);
        AddAttack(b.Attack);
        Add(b.DamageInterval, b.Life, b.LifeRandom, b.Range, b.GravityInRange, b.GravityOutRange, b.GravityStartTime,
            b.AccelInRange, b.AccelOutRange, b.AccelStartTime, b.AccelEndTime, b.InitialSpeed, b.MaxSpeed, b.MinSpeed,
            b.ExternalForce, b.Radius, b.RadiusMax, b.SpreadTime, b.HomingRate, b.HomingBeginDistance, b.HomingBeginTime,
            b.HomingEndDistance, b.HomingStopRange, b.HomingStopAngle, b.HomingOffset, b.HomingHeightOffset,
            b.NoLockTargetDistance, b.VolleyCount, b.VolleyInterval, b.VolleyAngleY, b.VolleyAngleX, b.ShotsPerVolley,
            b.ShotAngleY, b.ShotAngleX, b.BatchInterval, b.AngleY, b.AngleX, b.AngleYRandom, b.AngleXRandom, b.LockAngle,
            b.LeadsTarget);
        AddList(b.ChainChildren.ToArray());
        Add(b.ChainCondition, b.ChainDelay);
        AddList(b.IntervalChildren.ToArray());
        Add(b.IntervalMin, b.IntervalMax, b.IntervalWait, b.IntervalLimit, b.Howitzer, b.HowitzerAngleMin, b.HowitzerAngleMax,
            b.HowitzerSpeedMin, b.HowitzerSpeedMax, b.EmitPosition, b.EmitRadius != null, b.EmitRadius ?? 0,
            b.Posture != null, b.Posture ?? 0, b.ChildAimedFromOwner, b.ChildInheritsSpeed, b.PenetratesMap,
            b.PenetratesCharacter, b.DistanceUpRate, b.DamageFalloff, b.Ignored);
    }

    /// <summary>A number that says whether other words are the same</summary>
    public uint Hash()
    {
        var hash = 2166136261;
        foreach (var word in _words)
        {
            // There are several NaN
            var value = (word & 0x7fffffff) > 0x7f800000 ? 0x7fc00000 : word;
            for (var i = 0; i < 32; i += 8)
                hash = (hash ^ (value >> i & 0xff)) * 16777619;
        }
        return hash;
    }

    public byte[] ToArray() => _words.SelectMany(BitConverter.GetBytes).ToArray();
}

/// <summary>What is read from the rows of each game, with bytes at random and with values that rows have</summary>
public static class Rows
{
    private static readonly string[] Games = ["DES", "DS1", "DS1R", "DS2", "DS2S", "DS3", "BB", "SDT", "ER", "AC6", "NR", "DB", "DB_NT"];

    public static Words Write()
    {
        var words = new Words();
        var random = new Random(7);
        for (var game = 0; game < Games.Length; game++)
        {
            var defs = Path.Join("Assets", "PARAM", Games[game], "Defs");
            string[][] files = [["Bullet.xml", "BulletParam.xml", "BULLET_PARAM.xml"], ["AtkParam.xml"], ["Magic.xml", "MagicParam.xml", "SPELL_PARAM.xml"]];
            for (var kind = 0; kind < files.Length; kind++)
            {
                var file = files[kind].FirstOrDefault(f => File.Exists(Path.Join(defs, f)));
                if (file == null)
                    continue;
                var param = new Param(PARAMDEF.XmlDeserialize(Path.Join(defs, file), true), false, ulong.MaxValue);
                words.Add(game, kind, Array.IndexOf(files[kind], file), (int)param.RowSize);
                for (var i = 0; i < 12; i++)
                {
                    var row = new Param.Row(1000 + i, "", param);
                    var bytes = new byte[param.RowSize];
                    if (i < 5)
                        random.NextBytes(bytes);
                    row.SetRawData(bytes);
                    if (i >= 5)
                        Fill(row, random);
                    param.AddRow(row);
                    words.AddBytes(row.GetRawData());
                    switch (kind)
                    {
                        case 0:
                            words.Add(BulletDefinition.IsReadable(row));
                            words.AddBullet(BulletDefinition.FromRow(row, id => id % 3 == 0 ? null : new AttackDefinition(id, AttackDamage.One, default, 0)));
                            words.Add(ProjectileParams.GetAttackId(row), ProjectileParams.GetFlightEffect(row), ProjectileParams.GetHitEffect(row));
                            words.AddList(ProjectileParams.GetChildBullets(row).Select(child => child.Id).ToArray());
                            break;
                        case 1:
                            words.AddAttack(AttackDefinition.FromRow(row));
                            break;
                        case 2:
                            var bullets = BulletDefinition.GetSpellBullets(row);
                            words.AddList(bullets.SelectMany(b => new[] { b.Id, (int)b.Slot }).ToArray());
                            words.AddList(ProjectileParams.GetCastBullets(row, false));
                            words.AddList(ProjectileParams.GetCastBullets(row, true));
                            break;
                    }
                }
            }
        }
        return words;
    }

    /// <summary>Small numbers, which many of the fields have a meaning for</summary>
    private static void Fill(Param.Row row, Random random)
    {
        foreach (var cell in row.Cells)
        {
            var number = random.Next(4) switch { 0 => 0, 1 => 1, 2 => random.Next(4), _ => random.Next(-3, 120) };
            // Some of the bullets are the same
            if (cell.Def.InternalName.StartsWith("refCategory"))
                number = random.Next(3);
            switch (cell.Value)
            {
                case float: cell.Value = random.Next(3) == 0 ? number : number * random.NextSingle(); break;
                case byte: cell.Value = (byte)(cell.Def.BitSize > 0 ? number & (1 << cell.Def.BitSize) - 1 : Math.Max(0, number)); break;
                case sbyte: cell.Value = (sbyte)number; break;
                case short: cell.Value = (short)number; break;
                case ushort: cell.Value = (ushort)Math.Max(0, number); break;
                case int: cell.Value = number; break;
                case uint: cell.Value = (uint)Math.Max(0, number); break;
            }
        }
    }
}

/// <summary>Made-up bullets that fire each other in made-up places</summary>
public static class Flights
{
    private static Random Random;

    private static bool Chance(int percent) => Random.Next(100) < percent;
    private static float Number(float low, float high) => low + (high - low) * Random.NextSingle();
    private static float Maybe(int percent, float low, float high, float otherwise = 0) => Chance(percent) ? Number(low, high) : otherwise;
    private static T One<T>(params T[] values) => values[Random.Next(values.Length)];

    public static Words Write()
    {
        var words = new Words();
        const int cases = 640;
        var chosen = Chosen();
        words.Add(cases + chosen.Length);
        for (var i = 0; i < cases; i++)
        {
            Random = new Random(1000 + i);
            var settings = Settings();
            var count = Random.Next(1, 6);
            // The last few cases have numbers that no row should have
            var bullets = Enumerable.Range(1, count).Select(id => Bullet(id, count, i % 8 == 7)).ToDictionary(b => b.RowId);
            var roots = Enumerable.Range(0, Chance(20) ? 3 : 1).Select(_ => Random.Next(1, Chance(10) ? count + 2 : count + 1)).ToArray();
            Run(words, settings, bullets, roots);
        }
        foreach (var (settings, bullets) in chosen)
            Run(words, settings, bullets.ToDictionary(b => b.RowId), [1]);
        return words;
    }

    private static void Run(Words words, SimulationSettings settings, Dictionary<int, BulletDefinition> bullets, int[] roots)
    {
        Settings(words, settings);
        words.Add(bullets.Count);
        foreach (var bullet in bullets.Values)
            words.AddBullet(bullet);
        words.AddList(roots);
        var result = new Words();
        Result(result, ProjectileSimulation.Run(roots, id => bullets.GetValueOrDefault(id), settings), settings);
        words.AddPart(result);
    }

    /// <summary>What numbers at random hardly ever come to. Bullet 1 is fired, and creates bullet 2.</summary>
    private static (SimulationSettings, BulletDefinition[])[] Chosen()
    {
        var plain = new SimulationSettings(1.5f, 1, 1, 1, 1, CastOrientation.Forward, true, false, 10, 20, 20, ImpactSurface.Map, false,
            new Vector3(0, 1.5f, 15), 0.5f, TargetMotion.Still, 0, 0, 1);
        var target = plain with { SimulateTarget = true };
        var water = plain with { SimulateWall = true, Surface = ImpactSurface.Water };
        BulletDefinition Row(int id, float life, float speed, float radius = 0.1f, BulletChainCondition condition = 0, bool penetrates = false,
            float batch = 0, float interval = 0, bool howitzer = false, float angle = 0) => new()
        {
            RowId = id, Name = $"B{id}", Life = life, Range = 100, InitialSpeed = speed, MaxSpeed = 100, Radius = radius, RadiusMax = radius,
            VolleyCount = 1, ShotsPerVolley = 1, DistanceUpRate = 1, AccelEndTime = 100, BatchInterval = batch,
            ChainChildren = id == 1 && interval == 0 ? [2] : [], ChainCondition = condition, PenetratesMap = penetrates,
            IntervalChildren = interval > 0 ? [2] : [], IntervalMax = interval,
            Howitzer = howitzer, HowitzerAngleMax = 90, AngleX = angle, GravityInRange = howitzer ? 9.8f : 0, GravityOutRange = howitzer ? 9.8f : 0
        };
        var child = Row(2, 0.1f, 1);
        return
        [
            // Two elevations reach the target, and the one nearer to the row's is taken
            (target, [Row(1, 9, 20, howitzer: true, angle: 80), child]),
            (target, [Row(1, 9, 20, howitzer: true, angle: 20), child]),
            // Water is part of the map for the chain, but nothing passes through it
            (water, [Row(1, 3, 20, condition: BulletChainCondition.MapOnly), child]),
            (water, [Row(1, 3, 20, penetrates: true), child]),
            (water with { Surface = ImpactSurface.Map }, [Row(1, 3, 20, penetrates: true), child]),
            // Volleys that fit in the time of the emitter, but for rounding
            (plain with { EmitterDuration = 0.9f }, [Row(1, 0.1f, 1, batch: 0.3f), child]),
            (plain with { EmitterDuration = 0.45f }, [Row(1, 0.1f, 1, batch: 0.09f), child]),
            (plain with { EmitterDuration = 1.3f }, [Row(1, 0.1f, 1, batch: 0.1f), child]),
            // No more than one bullet a step
            (plain, [Row(1, 1, 1, interval: 0.01f), child]),
            // Resting on the ground without a size
            (plain with { LaunchHeight = 0 }, [Row(1, 1, 0, radius: 0, condition: BulletChainCondition.MapOnly), child])
        ];
    }

    private static SimulationSettings Settings()
    {
        return new SimulationSettings(One(1.5f, 0, 8, Number(0, 20)), Number(0, 5), Number(0, 30), Number(0, 30), Number(0, 30),
            Chance(75) ? CastOrientation.Forward : (CastOrientation)Random.Next(4), Chance(75), Chance(35), Number(0.5f, 30),
            Number(1, 50), Number(1, 50), Chance(60) ? ImpactSurface.Map : (ImpactSurface)Random.Next(4), Chance(65),
            new Vector3(Number(-15, 15), Number(-2, 10), Number(-5, 30)), Number(0.1f, 3), Chance(40) ? TargetMotion.Still : (TargetMotion)Random.Next(5),
            Maybe(90, 0.5f, 30), Maybe(90, 0.5f, 30), Random.Next(), Maybe(40, 0, 10), Chance(70) ? 1 : Number(0.1f, 3), Chance(30));
    }

    private static BulletDefinition Bullet(int id, int count, bool isOdd)
    {
        // One field in some of the odd cases is not a number that a row should have
        var odd = isOdd ? Random.Next(60) : -1;
        var field = 0;
        float Odd(float value) => field++ == odd ? One(float.NaN, float.PositiveInfinity, float.NegativeInfinity, 1e30f, -1e30f, -0f, -7) : value;

        var radius = Odd(Number(0.05f, 1));
        var interval = Number(0.03f, 0.6f);
        int[] children = Enumerable.Range(0, Random.Next(1, 4)).Select(_ => Chance(8) ? id : Random.Next(1, Chance(10) ? count + 2 : count + 1)).Distinct().ToArray();
        return new BulletDefinition
        {
            RowId = id,
            Name = $"B{id}",
            Attack = Chance(60) ? new AttackDefinition(id * 10, Damage(100), Damage(150), Maybe(40, 0, 3)) : null,
            DamageInterval = Odd(Maybe(40, 0.02f, 1)),
            Life = Odd(Chance(12) ? One(-1, 0) : Number(0.1f, Chance(10) ? 12 : 3)),
            LifeRandom = Odd(Maybe(20, -1, 1)),
            Range = Odd(Maybe(80, 0, 40)),
            GravityInRange = Odd(Maybe(45, -5, 30)),
            GravityOutRange = Odd(Maybe(60, -5, 30)),
            GravityStartTime = Odd(Maybe(15, 0, 1)),
            AccelInRange = Odd(Maybe(25, -40, 60)),
            AccelOutRange = Odd(Maybe(25, -40, 60)),
            AccelStartTime = Odd(Maybe(25, 0, 1)),
            AccelEndTime = Odd(Maybe(25, 0, 2, float.MaxValue)),
            InitialSpeed = Odd(Maybe(85, 1, 60)),
            MaxSpeed = Odd(Maybe(50, 0, 80, float.MaxValue)),
            MinSpeed = Odd(Maybe(20, 0, 30)),
            ExternalForce = Odd(Maybe(12, -1, 1)),
            Radius = radius,
            RadiusMax = Odd(Chance(60) ? radius : Number(0, 5)),
            SpreadTime = Odd(Maybe(30, 0, 2)),
            HomingRate = Odd(Maybe(45, 5, 720)),
            HomingBeginDistance = Odd(Maybe(20, 0, 10)),
            HomingBeginTime = Odd(Maybe(20, 0, 1)),
            HomingEndDistance = Odd(Maybe(15, 0, 40)),
            HomingStopRange = Odd(Maybe(25, 0, 5)),
            HomingStopAngle = Odd(Maybe(15, 0, 120)),
            HomingOffset = Odd(Maybe(20, 0, 3)),
            HomingHeightOffset = Odd(Maybe(30, -2, 4)),
            NoLockTargetDistance = Odd(One(0, 0, -1, 25)),
            VolleyCount = Chance(60) ? 1 : Random.Next(1, Chance(5) ? 700 : 9),
            VolleyInterval = Odd(Maybe(25, 0, 0.5f)),
            VolleyAngleY = Odd(Maybe(60, -40, 40)),
            VolleyAngleX = Odd(Maybe(30, -20, 20)),
            ShotsPerVolley = Chance(80) ? 1 : Random.Next(1, 5),
            ShotAngleY = Odd(Maybe(60, -40, 40)),
            ShotAngleX = Odd(Maybe(30, -20, 20)),
            BatchInterval = Odd(Maybe(30, 0.05f, 2)),
            AngleY = Odd(Maybe(40, -180, 180)),
            AngleX = Odd(Maybe(60, -90, 90)),
            AngleYRandom = Odd(Maybe(30, 0, 90)),
            AngleXRandom = Odd(Maybe(30, 0, 45)),
            LockAngle = Maybe(35, 0, 180),
            LeadsTarget = Chance(35),
            ChainChildren = Chance(50) ? children : [],
            ChainCondition = One<BulletChainCondition>(0, 0, 0, 0, (BulletChainCondition)1, (BulletChainCondition)2, (BulletChainCondition)3,
                (BulletChainCondition)4, (BulletChainCondition)5, (BulletChainCondition)6, (BulletChainCondition)7, (BulletChainCondition)254, (BulletChainCondition)255),
            ChainDelay = Odd(Maybe(30, 0, 0.5f)),
            IntervalChildren = Chance(25) ? children.Where(_ => Chance(70)).ToArray() : [],
            // Not odd ones: C# goes on forever with some
            IntervalMin = interval,
            IntervalMax = Chance(50) ? interval : Maybe(85, 0.03f, 0.6f),
            IntervalWait = Maybe(40, -1, 1),
            IntervalLimit = Chance(50) ? 0 : Random.Next(-1, 6),
            Howitzer = Chance(15),
            HowitzerAngleMin = Odd(Number(-100, 60)),
            HowitzerAngleMax = Odd(Number(0, 100)),
            HowitzerSpeedMin = Odd(Maybe(30, 0, 20)),
            HowitzerSpeedMax = Odd(Chance(25) ? float.MaxValue : Maybe(50, 5, 60)),
            EmitPosition = Chance(50) ? BulletEmitPosition.Source : (BulletEmitPosition)Random.Next(8),
            EmitRadius = Chance(50) ? null : Odd(Number(0, 6)),
            Posture = Chance(30) ? null : (BulletChildPosture)Random.Next(4),
            ChildAimedFromOwner = Chance(15),
            ChildInheritsSpeed = Chance(20),
            PenetratesMap = Chance(20),
            PenetratesCharacter = Chance(20),
            DistanceUpRate = Odd(Maybe(50, 0.5f, 2, 1)),
            DamageFalloff = Chance(30) ? new AttackDamage(Maybe(70, 0, 3), Maybe(70, 0, 1), Maybe(70, 0, 1), Maybe(70, 0, 1), Maybe(70, 0, 1), Maybe(70, -1, 1)) : default,
            Ignored = (BulletIgnoredBehavior)Random.Next(16)
        };
    }

    private static AttackDamage Damage(float high) => new(Maybe(60, 0, high), Maybe(60, 0, high), Maybe(60, 0, high), Maybe(60, 0, high), Maybe(60, 0, high), Maybe(60, 0, high));

    private static void Settings(Words words, SimulationSettings s)
    {
        words.Add(s.LaunchHeight, s.EmitHeight, s.FixedEmitRadius, s.BehindTargetHeight, s.BehindTargetDistance, s.Orientation,
            s.GroundCollision, s.SimulateWall, s.WallDistance, s.WallWidth, s.WallHeight, s.Surface, s.SimulateTarget,
            s.TargetPosition, s.TargetRadius, s.Motion, s.TargetSpeed, s.TargetRange, s.Seed, s.EmitterDuration,
            s.DistanceScale, s.DistanceUpEffect);
    }

    /// <summary>Everything in one number, and enough beside it to see where something goes another way</summary>
    private static void Result(Words words, SimulationResult result, SimulationSettings settings)
    {
        var all = new Words();
        words.Add(result.Tracks.Count);
        for (var i = 0; i < result.Tracks.Count; i++)
        {
            var track = result.Tracks[i];
            foreach (var to in i < 6 ? new[] { words, all } : [all])
            {
                to.Add(track.RowId, track.Origin, track.Parent, track.Generation, track.SpawnTime, track.EndTime, track.End,
                    track.ChainWithheld, track.Samples.Count);
                for (var sample = 0; sample < track.Samples.Count; sample += to == all ? 1 : 24)
                    to.Add(track.Samples[sample].Time, track.Samples[sample].Position);
                to.Add(track.Samples[^1].Position);
            }
            if (i >= 3)
                continue;
            for (var at = 0; at < 4; at++)
            {
                var time = track.SpawnTime + (track.EndTime - track.SpawnTime) * One(-0.1f, 0.01f, 0.31f, 0.77f, 1, 1.2f);
                words.Add(time, track.IsActive(time), track.GetPosition(time), track.GetRadius(time));
            }
        }
        words.Add(result.Damage.Count);
        for (var i = 0; i < result.Damage.Count; i++)
        {
            var damage = result.Damage[i];
            foreach (var to in i < 3 ? new[] { words, all } : [all])
                to.Add(damage.Time, damage.Track, damage.Attack.RowId, damage.Rates, damage.Flat, damage.Correction);
        }
        words.Add(result.Duration, result.Warnings, result.Ignored, result.BoundsMin, result.BoundsMax, all.Hash());
        words.Add(settings.TargetPeriod, settings.GetTargetPosition(1.7f));
    }
}

/// <summary>A small project of Elden Ring, what the editor does with it, and its texts</summary>
public static class Editor
{
    private const uint Version = 11601000;

    private static readonly (string Param, string Def, (int Id, string Name, (string Field, object Value)[] Values)[] Rows)[] Params =
    [
        // Not the order that the editor shows them in
        ("EnemyMagic", "MagicParam", [(1, "Enemy spell", [])]),
        ("Magic", "MagicParam",
        [
            (10, "Both casts", [("refCategory1", 1), ("refId1", 100), ("consumeType1", 0), ("refCategory2", 1), ("refId2", 200), ("consumeType2", 1), ("refCategory3", 1), ("refId3", 100), ("consumeType3", 2), ("refCategory4", 0), ("refId4", 300)]),
            (20, "Charged only", [("refCategory1", 1), ("refId1", 200), ("consumeType1", 1), ("refCategory2", 1), ("refId2", 999), ("consumeType2", 2)]),
            (30, "No bullets", [("refCategory1", 0), ("refId1", 100)]),
            (40, "", [("refCategory1", 1), ("refId1", 999)])
        ]),
        ("Bullet_Other", "BulletParam", [(100, "Other", [("life", 1f), ("initVellocity", 3f), ("maxVellocity", 3f)])]),
        ("Bullet", "BulletParam",
        [
            (100, "Dart", [("atkId_Bullet", 1000), ("sfxId_Bullet", 7), ("life", 1f), ("dist", 30f), ("initVellocity", 20f), ("maxVellocity", 40f), ("hitRadius", 0.2f), ("hitRadiusMax", -1f), ("HitBulletID", 101), ("numShoot", (byte)3), ("shootAngleInterval", (short)10)]),
            (101, "", [("atkId_Bullet", 1001), ("life", 0.2f), ("hitRadius", 0.5f), ("hitRadiusMax", 3f), ("spreadTime", 0.2f)]),
            (200, "Heavy", [("atkId_Bullet", 1002), ("life", 5f), ("dist", 10f), ("initVellocity", 15f), ("maxVellocity", 100f), ("gravityInRange", 9.8f), ("gravityOutRange", 9.8f), ("hitRadius", 0.3f), ("hitRadiusMax", -1f), ("homingAngle", (short)90), ("HitBulletID", 100), ("launchConditionType", (byte)254)]),
            (300, "Self", [("atkId_Bullet", 5), ("life", -1f), ("initVellocity", 1f), ("maxVellocity", 1f), ("HitBulletID", 300), ("intervalCreateBulletId", 300), ("intervalCreateTimeMin", 1f), ("intervalCreateTimeMax", 1f), ("FollowType", (byte)1)]),
            (400, "Lost", [("life", 0.5f), ("intervalCreateBulletId", 101), ("intervalCreateTimeMin", 0.2f), ("intervalCreateTimeMax", 0.2f), ("HitBulletID", 999), ("launchConditionType", (byte)6)]),
            (100, "Dart again", [("life", 4f), ("initVellocity", 1f), ("maxVellocity", 1f)])
        ]),
        ("AtkParam_Pc", "AtkParam",
        [
            (1000, "", [("atkPhys", (ushort)120), ("atkPhysCorrection", (ushort)100), ("atkMag", (ushort)30), ("atkMagCorrection", (ushort)55), ("hit0_Radius", 0.7f)]),
            (1002, "", [("atkPhysCorrection", (ushort)100), ("atkMagCorrection", (ushort)100)])
        ]),
        ("AtkParam_Npc", "AtkParam",
        [
            (1000, "", [("atkFire", (ushort)77), ("atkFireCorrection", (ushort)100), ("hit3_Radius", 2.5f)]),
            (1001, "", [("atkDarkCorrection", (ushort)80), ("atkStam", (ushort)12)])
        ])
    ];

    private static readonly object[][] Steps =
    [
        ["select", "Bullet", 100], ["advance", 0.25f], ["toggle"], ["toggle"], ["advance", 0.5f], ["advance", 5f],
        ["set", "ProjectileEditor_Loop", false], ["advance", 0.75f], ["advance", 5f], ["toggle"], ["advance", 0.1f], ["stop"], ["advance", 0.1f],
        ["select", "Bullet", 100], ["seek", 0.6f], ["advance", 0.1f], ["edit", "Bullet", 100, "life", 0.3f], ["edit", "Bullet", 101, "life", 0f], ["undo"], ["undo"],
        ["set", "ProjectileEditor_SimulateTarget", true], ["select", "Bullet", 300], ["select", "Bullet", 400], ["select", "Bullet", 200], ["select", "Bullet", 100],
        ["set", "ProjectileEditor_UseEnemyAttacks", true], ["set", "ProjectileEditor_SimulateWall", true],
        ["set", "ProjectileEditor_Speed", 0.5f], ["toggle"], ["advance", 0.3f], ["edit", "AtkParam_Npc", 1000, "atkFire", (ushort)78], ["edit", "Bullet", 100, "Name", "Renamed"],
        ["set", "ProjectileEditor_SimulateTarget", false], ["set", "ProjectileEditor_UseEnemyAttacks", false], ["set", "ProjectileEditor_SimulateWall", false], ["set", "ProjectileEditor_Loop", true],
        ["select", "Bullet_Other", 100], ["select", "Bullet", 101], ["select", "Bullet", 200], ["select", "Bullet", 300], ["select", "Bullet", 400],
        ["select", "Magic", 10], ["advance", 0.2f], ["enable", 200, true], ["advance", 0.2f], ["enable", 100, false], ["enable", 200, false], ["advance", 0.2f], ["toggle"], ["enable", 100, true],
        ["edit", "Bullet", 100, "life", 0.6f], ["edit", "AtkParam_Pc", 1000, "atkPhys", (ushort)121], ["undo"], ["undo"],
        ["set", "ProjectileEditor_Auto_Play_On_Select", false], ["select", "Magic", 20], ["select", "Magic", 30], ["select", "Magic", 40], ["select", "EnemyMagic", 1],
        ["select", "Bullet", 200], ["delete", "Bullet", 101], ["toggle"], ["delete", "Bullet", 200], ["undo"], ["select", "Bullet", 200], ["replace", "Bullet", 200], ["undo"], ["select", "Bullet", 999], ["last", "Bullet", 100], ["advance", 0.1f]
    ];

    private sealed class Change(Action execute, Action undo) : EditorAction
    {
        public override ActionEvent Execute() { execute(); return ActionEvent.NoEvent; }
        public override ActionEvent Undo() { undo(); return ActionEvent.NoEvent; }
    }

    public static object Write()
    {
        var temp = Directory.CreateTempSubdirectory("VisualProjectileSim").FullName;
        try
        {
            var regulation = Build();
            var project = Open(Path.Join(temp, "ER"), ProjectType.ER, "regulation.bin", regulation);
            var regulation2 = BuildDs2();
            var project2 = Open(Path.Join(temp, "DS2S"), ProjectType.DS2S, "enc_regulation.bnd.dcx", regulation2);
            return new
            {
                Regulation = Convert.ToBase64String(regulation),
                Shown = ProjectileParams.GetProjectileParams(project),
                Spells = ProjectileParams.GetSpellParamName(project),
                Regulation2 = Convert.ToBase64String(regulation2),
                Shown2 = ProjectileParams.GetProjectileParams(project2),
                Spells2 = ProjectileParams.GetSpellParamName(project2),
                Bullets2 = new[] { "BulletParam", "EnemyBulletParam" }.Single(name => ProjectileParams.GetParam(project2, name) == ProjectileParams.GetSpellBulletParam(project2)),
                // For each condition, with nothing hit and with each surface
                Chains = Enumerable.Range(-1, 9).Concat([254, 255]).Select(c => new[] { c }.Concat(new ImpactSurface?[] { null, ImpactSurface.Map, ImpactSurface.Character, ImpactSurface.Water }
                    .Select(surface => ProjectileSimulation.AllowsChain((BulletChainCondition)c, surface) ? 1 : 0)).ToArray()).ToArray(),
                Steps = Run(project),
                Damage = Damage(),
                Names = Enumerable.Range(-1, 6).Select(i => new[] { ProjectileFormat.GetMotionName((TargetMotion)i), ProjectileFormat.GetOrientationName((CastOrientation)i), ProjectileFormat.GetSurfaceName((ImpactSurface)i) }),
                Colors = Enumerable.Range(0, 8).Select(ProjectileFormat.GetColor).Append(ProjectileFormat.TargetColor).Append(ProjectileFormat.ReachColor)
                    .Append(ProjectileFormat.DamageColor).Append(ProjectileFormat.WallColor).Select(Color)
            };
        }
        finally
        {
            Directory.Delete(temp, true);
        }
    }

    private static byte[] Build()
    {
        var files = Params.Select((param, index) =>
        {
            var def = PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", "ER", "Defs", $"{param.Def}.xml"), true);
            var table = new Param(def, false, Version)
            {
                Format2D = Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset | Param.FormatFlags1.OffsetParamType,
                Format2E = Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
                ParamdefFormatVersion = 203
            };
            foreach (var (id, name, values) in param.Rows)
            {
                var row = new Param.Row(id, name, table);
                row.SetRawData(new byte[table.RowSize]);
                table.AddRow(row);
                foreach (var (field, value) in values)
                    Set(row, field, value);
            }
            return new BinderFile(Binder.FileFlags.Flag1, index, $"N:/GAME/data/param/{param.Param}.param", table.Write());
        });
        return SFUtil.EncryptERRegulation(new BND4 { Files = files.ToList(), Version = $"{Version}", Compression = DCXType.DCX_ZSTD }, new byte[16]);
    }

    /// <summary>The params of Dark Souls II have names and types of their own</summary>
    private static byte[] BuildDs2()
    {
        var files = new[] { ("SpellParam", "SPELL_PARAM"), ("EnemyBulletParam", "BULLET_PARAM"), ("BulletParam", "BULLET_PARAM") }.Select((param, index) =>
        {
            var table = new Param(PARAMDEF.XmlDeserialize(Path.Join("Assets", "PARAM", "DS2S", "Defs", $"{param.Item2}.xml"), true), false, 0)
            {
                Format2D = Param.FormatFlags1.Flag01 | Param.FormatFlags1.LongDataOffset,
                Format2E = Param.FormatFlags2.UnicodeRowNames | Param.FormatFlags2.Flag02 | Param.FormatFlags2.Flag04,
                ParamdefFormatVersion = 203
            };
            var row = new Param.Row(1, param.Item1, table);
            row.SetRawData(new byte[table.RowSize]);
            table.AddRow(row);
            return new BinderFile(Binder.FileFlags.Flag1, index, $"N:/GAME/data/param/{param.Item1}.param", table.Write());
        });
        return new BND4 { Files = files.ToList(), Version = "14.04.21" }.Write(DCXType.None);
    }

    private static void Set(Param.Row row, string field, object value)
    {
        if (field == "Name")
        {
            row.Name = (string)value;
            return;
        }
        if (row[field] is not { } cell)
            throw new ArgumentException($"There is no {field}");
        cell.Value = Convert.ChangeType(value, cell.Value.GetType());
    }

    private static ProjectEntry Open(string temp, ProjectType game, string regulation, byte[] bytes)
    {
        foreach (var part in new[] { "project", "game" })
        {
            Directory.CreateDirectory(Path.Join(temp, part));
            File.WriteAllBytes(Path.Join(temp, part, regulation), bytes);
        }
        var entry = new ProjectEntry
        {
            Descriptor = new ProjectDescriptor
            {
                ProjectName = "Test", ProjectType = game, ProjectPath = Path.Join(temp, "project"), DataPath = Path.Join(temp, "game")
            }
        };
        entry.VFS = new ProjectVFS(entry);
        entry.VFS.Initialize();
        entry.Handler = new ProjectEditorHandler(entry);
        var data = entry.Handler.ParamData = new ParamData(entry);
        data.SetupParamDefs().Wait();
        data.PrimaryBank = new("Primary", entry, entry.VFS.FS);
        data.PrimaryBank.Load().Wait();
        var screen = (ParamEditorScreen)RuntimeHelpers.GetUninitializedObject(typeof(ParamEditorScreen));
        screen.Project = entry;
        screen.ActionManager = new ActionManager();
        entry.Handler.ParamEditor = screen;
        return entry;
    }

    private static List<object> Run(ProjectEntry project)
    {
        var simulator = new ProjectileSimulator(project);
        var actions = project.Handler.ParamEditor.ActionManager;
        CFG.Current = new CFG();
        var states = new List<object>();
        foreach (var step in Steps)
        {
            var seconds = 0f;
            var name = (string)step[0];
            var param = step.Length > 1 && step[1] is string s ? ProjectileParams.GetParam(project, s) : null;
            var row = param != null ? param[(int)step[2]] : null;
            switch (name)
            {
                case "select":
                    if (row != null)
                        simulator.Select((string)step[1], row);
                    break;
                // The second row with its ID
                case "last": simulator.Select((string)step[1], param.Rows.Last(r => r.ID == row.ID)); break;
                case "advance": seconds = (float)step[1]; break;
                case "toggle": simulator.TogglePlay(); break;
                case "stop": simulator.Stop(); break;
                // As ProjectileSimulationSettings and ProjectilePlaybackTool do
                case "seek": simulator.Time = (float)step[1]; simulator.Playing = false; break;
                case "enable":
                    if ((bool)step[2])
                    {
                        simulator.DisabledBullets.Remove((int)step[1]);
                        simulator.Time = 0;
                        simulator.Playing = true;
                    }
                    else
                        simulator.DisabledBullets.Add((int)step[1]);
                    simulator.Invalidate();
                    break;
                case "set":
                    var settings = CFG.Current.ProjectileEditor;
                    var type = settings.GetType();
                    if (type.GetField((string)step[1]) is { } field)
                        field.SetValue(settings, step[2]);
                    else
                        type.GetProperty((string)step[1]).SetValue(settings, step[2]);
                    simulator.Invalidate();
                    break;
                case "edit":
                    var before = (string)step[3] == "Name" ? row.Name : row[(string)step[3]].Value.Value;
                    actions.ExecuteAction(new Change(() => Set(row, (string)step[3], step[4]), () => Set(row, (string)step[3], before)));
                    break;
                case "delete":
                    var index = param.Rows.ToList().IndexOf(row);
                    actions.ExecuteAction(new Change(() => param.RemoveRow(row), () => param.InsertRow(index, row)));
                    break;
                case "replace":
                    // Another row with the ID, as when the params are read again
                    var other = new Param.Row(row);
                    var place = param.Rows.ToList().IndexOf(row);
                    actions.ExecuteAction(new Change(() => { param.RemoveRow(row); param.InsertRow(place, other); }, () => { param.RemoveRow(other); param.InsertRow(place, row); }));
                    break;
                case "undo": actions.UndoAction(); break;
            }
            // When playing nothing moves without time, but at the end of a flight of no length
            simulator.Update(seconds);
            states.Add(new { Step = step, State = State(project, simulator) });
        }
        return states;
    }

    private static float[] Color(Vector4 color) => [color.X, color.Y, color.Z, color.W];

    private static object State(ProjectEntry project, ProjectileSimulator simulator)
    {
        var bullets = simulator.IsSpell ? ProjectileParams.GetSpellBulletParam(project) : ProjectileParams.GetParam(project, simulator.ParamName ?? "");
        var label = typeof(ProjectileSimulationSettings).GetMethod("GetSpellBulletLabel", BindingFlags.NonPublic | BindingFlags.Static);
        var result = simulator.Result;
        return new
        {
            Param = simulator.ParamName,
            Id = simulator.Row?.ID,
            simulator.IsSpell,
            Label = simulator.Row != null ? ProjectileParams.RowLabel(simulator.Row.ID, simulator.Row.Name) : null,
            simulator.Playing,
            simulator.Time,
            SpellBullets = simulator.IsSpell
                ? BulletDefinition.GetSpellBullets(simulator.Row).Select(b => new { Label = (string)label.Invoke(null, [bullets?[b.Id], b]), Enabled = !simulator.DisabledBullets.Contains(b.Id) }).ToArray()
                : [],
            HasResult = result != null,
            Duration = result?.Duration ?? 0,
            Tracks = result?.Tracks.Select(track => new
            {
                Label = $"{track.SpawnTime:F2}s {ProjectileParams.RowLabel(track.RowId, track.Name)}",
                Description = ProjectileFormat.DescribeTrack(result, track, ProjectType.ER),
                Id = track.RowId,
                Start = track.SpawnTime,
                End = track.EndTime,
                Color = Color(ProjectileFormat.GetColor(track.Generation))
            }).ToArray() ?? [],
            Warnings = (int)(result?.Warnings ?? 0),
            // With no target the C# leaves out all but some
            Ignored = (int)(result?.Ignored ?? 0),
            Damage = result?.Damage.Count ?? 0
        };
    }

    private static List<object> Damage()
    {
        float[] values = [0, 0.4f, 0.5f, 1.5f, 2.5f, 99.6f, 100, 1234.5f, -3];
        var random = new Random(3);
        var texts = new List<object>();
        for (var i = 0; i < 60; i++)
        {
            float Pick() => random.Next(100) < i ? 0 : values[random.Next(values.Length)];
            var flat = new AttackDamage(Pick(), Pick(), Pick(), Pick(), Pick(), Pick());
            var correction = new AttackDamage(Pick(), Pick(), Pick(), Pick(), Pick(), Pick());
            var game = i % 3 == 0 ? ProjectType.ER : i % 3 == 1 ? ProjectType.NR : ProjectType.DS3;
            texts.Add(new
            {
                Game = game,
                Flat = new[] { flat.Physical, flat.Magic, flat.Fire, flat.Lightning, flat.Dark, flat.Stamina },
                Correction = new[] { correction.Physical, correction.Magic, correction.Fire, correction.Lightning, correction.Dark, correction.Stamina },
                Text = ProjectileFormat.FormatDamage(flat, correction, game)
            });
        }
        return texts;
    }
}
