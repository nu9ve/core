using System.Globalization;
using Nu9ve.Theme;

namespace Nu9ve.Format;

// nu9ve-controls-v1 §2 y §4 · par de LevelScale, LevelHold y MeterLook (swift/Sources/Nu9vePeriod/Nu9veLevelMeter.swift):
// los mismos números y las mismas pruebas.

public enum LevelZone { Normal, Warm, Hot }

/// <summary>The scale of a level meter, in dBFS: its ends, and where the level becomes a warning and a danger.</summary>
public sealed record LevelScale
{
    /// <summary>A ceiling at or under the floor becomes 1 dB above it.</summary>
    /// <param name="warm">Above it, <c>warning</c>.</param>
    /// <param name="hot">Above it, <c>danger</c>.</param>
    public LevelScale(double floor = -60, double ceiling = 0, double warm = -6, double hot = -1) =>
        (Floor, Ceiling, Warm, Hot) = (floor, Math.Max(ceiling, floor + 1), warm, hot);

    public double Floor { get; }
    public double Ceiling { get; }
    public double Warm { get; }
    public double Hot { get; }

    public static LevelScale Default { get; } = new();

    public LevelZone Zone(double level) => level > Hot ? LevelZone.Hot : level > Warm ? LevelZone.Warm : LevelZone.Normal;

    /// <summary>Where a level falls along the meter, 0 to 1. What is not a number is silence.</summary>
    public double Position(double level) =>
        double.IsNaN(level) ? 0 : (Math.Min(Ceiling, Math.Max(Floor, level)) - Floor) / (Ceiling - Floor);

    /// <summary>The dBFS of a linear peak (1 is 0 dBFS); minus infinity for silence.</summary>
    public static double Decibels(double linear) => linear > 0 ? 20 * Math.Log10(linear) : double.NegativeInfinity;

    /// <summary>The level as a screen reader says it; null is a channel that is off.</summary>
    public string Spoken(double? level, bool english = false)
    {
        if (level is not { } db) return english ? "Inactive" : "Inactivo";
        if (!(db > Floor)) return english ? "Silent" : "En silencio";
        if (double.IsPositiveInfinity(db)) db = Ceiling;
        return ((int)Math.Round(db, MidpointRounding.AwayFromZero)).ToString(CultureInfo.InvariantCulture) + " dBFS";
    }
}

/// <summary>The highest level of the last moments: it rises at once and lasts <see cref="Lasts"/>.</summary>
public sealed class LevelHold
{
    public static readonly TimeSpan Lasts = TimeSpan.FromSeconds(1.5);
    TimeSpan? since;

    public double Peak { get; private set; } = double.NegativeInfinity;

    /// <param name="now">Of any clock that only goes forward.</param>
    /// <returns>The mark is of this level, and lasts from now.</returns>
    public bool Feed(double level, TimeSpan now)
    {
        if (double.IsNaN(level) || (level < Peak && since is { } start && now - start < Lasts)) return false;
        (Peak, since) = (level, now);
        return true;
    }

    public void Clear() => (Peak, since) = (double.NegativeInfinity, null);
}

/// <summary>Meter fills must contrast with the actual empty track, including with a pale custom accent.</summary>
public readonly record struct LevelMeterColors(ThemeColor Track, ThemeColor Normal, ThemeColor Warm, ThemeColor Hot)
{
    public static LevelMeterColors For(ThemeRoles roles)
    {
        var opacity = roles.Skin.LineOpacity();
        var strength = roles.Skin switch
        {
            ThemeSkin.Glass => 1.0, ThemeSkin.Gothic => 0.45, ThemeSkin.Terminal => 0.3, _ => 0,
        };
        var back = roles.Skin == ThemeSkin.Terminal ? roles.Canvas : roles.Surface;
        var track = back.Mixed(roles.Line, (roles.Dark ? opacity.Dark : opacity.Light) * strength);
        ThemeColor Zone(ThemeColor hue) => hue.Readable([track, back], 3);
        return new(track, Zone(roles.Accent), Zone(ThemeColor.Hex("#E8870E")), Zone(ThemeColor.Hex("#E5372C")));
    }
}

public enum LevelMeterEdge { None, Line, Ink, Sunken }

/// <summary>A stretch along a meter, in DIPs from its silent end.</summary>
public readonly record struct LevelSpan(double From, double To)
{
    public double Length => Math.Max(0, To - From);
}

/// <summary>What each skin changes of a meter: its blocks, its edge and its track.</summary>
/// <param name="Block">The length of a block; null: a continuous bar.</param>
/// <param name="Track">The <c>line</c> track shows. In one bit, gray blocks would read as lit, and the era's bar had none.</param>
/// <param name="OnCanvas">The back is <c>canvas</c> and not <c>surface</c>.</param>
public sealed record LevelMeterLook(double? Block, double Gap, double Inset, double Radius, LevelMeterEdge Edge, bool Track, bool OnCanvas)
{
    public static LevelMeterLook For(ThemeSkin skin, double thickness) => skin switch
    {
        ThemeSkin.ClassicMac => new(4, 1, 1, 0, LevelMeterEdge.Ink, false, false),
        ThemeSkin.Win9x => new(6, 2, 1, 0, LevelMeterEdge.Sunken, false, false),
        ThemeSkin.Terminal => new(4, 2, 0, 0, LevelMeterEdge.None, true, true),
        ThemeSkin.Gothic => new(null, 0, 1, Math.Min(skin.ControlRadius(), thickness / 2), LevelMeterEdge.Line, true, false),
        _ => new(null, 0, 0, thickness / 2, LevelMeterEdge.None, true, false),
    };

    /// <summary>The cuts between blocks along <paramref name="length"/>. They go over the lit bar, so a block is also cut at the level and none rounds it.</summary>
    public IEnumerable<LevelSpan> Gaps(double length)
    {
        if (Block is not { } block) yield break;
        for (var from = block; from < length; from += block + Gap) yield return new(from, Math.Min(length, from + Gap));
    }

    /// <summary>The stretches lit at a level, in <c>accent</c>, <c>warning</c> and <c>danger</c>; null lights none.</summary>
    public static (LevelSpan Normal, LevelSpan Warm, LevelSpan Hot) Lit(LevelScale scale, double? level, double length)
    {
        if (level is not { } db) return default;
        double end = scale.Position(db) * length, warm = scale.Position(scale.Warm) * length;
        var hot = Math.Max(warm, scale.Position(scale.Hot) * length);
        return (new(0, Math.Min(end, warm)), new(warm, Math.Max(warm, Math.Min(end, hot))), new(hot, Math.Max(hot, end)));
    }

    /// <summary>The hairline at 0 dBFS, on a scale that goes past it.</summary>
    public static LevelSpan? Zero(LevelScale scale, double length)
    {
        if (scale.Floor >= 0 || scale.Ceiling <= 0) return null;
        var at = scale.Position(0) * length;
        return new(Math.Max(0, at - 0.5), at);
    }

    /// <summary>The mark of a peak, 1.5 DIP; none at the floor.</summary>
    public static LevelSpan? Mark(LevelScale scale, double? peak, double length)
    {
        if (peak is not { } db || !(db > scale.Floor)) return null;
        var at = Math.Max(1.5, scale.Position(db) * length);
        return new(at - 1.5, at);
    }
}
