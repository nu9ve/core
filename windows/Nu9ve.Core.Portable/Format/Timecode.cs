namespace Nu9ve.Format;

// nu9ve-controls-v1 §4 · par de Nu9veFormat Timecode.swift (nu9ve/core).

public static class Timecode
{
    /// <summary>«m:ss.cc», or «h:mm:ss.cc» from an hour on; «--:--.--» when not finite.</summary>
    public static string Format(double seconds)
    {
        if (!double.IsFinite(seconds)) return "--:--.--";
        var hundredths = Math.Round(Math.Abs(seconds) * 100, MidpointRounding.AwayFromZero);
        if (!(hundredths < 9e15)) return "--:--.--";
        var total = (ulong)hundredths;
        ulong cc = total % 100, s = total / 100 % 60, m = total / 6000 % 60, h = total / 360_000;
        var body = h > 0 ? $"{h}:{Pad(m, 2)}:{Pad(s, 2)}.{Pad(cc, 2)}" : $"{m}:{Pad(s, 2)}.{Pad(cc, 2)}";
        return (seconds < 0 && total > 0 ? NumberText.Minus : "") + body;
    }

    /// <summary>«h:mm:ss:ff» with a whole frame rate: the frame the time falls in.</summary>
    public static string Format(double seconds, int framesPerSecond)
    {
        if (!double.IsFinite(seconds) || framesPerSecond < 1) return "--:--:--:--";
        var frames = Math.Floor(Math.Abs(seconds) * framesPerSecond + 1e-9);
        if (!(frames < 9e15)) return "--:--:--:--";
        ulong total = (ulong)frames, fps = (ulong)framesPerSecond;
        ulong ff = total % fps, whole = total / fps;
        ulong s = whole % 60, m = whole / 60 % 60, h = whole / 3600;
        var body = $"{h}:{Pad(m, 2)}:{Pad(s, 2)}:{Pad(ff, (fps - 1).ToString(System.Globalization.CultureInfo.InvariantCulture).Length)}";
        return (seconds < 0 && total > 0 ? NumberText.Minus : "") + body;
    }

    /// <summary>
    /// The seconds of a time a person typed, or null: «1:05», «1:05.5», «1:02:05,50», «90». Alone, a number is seconds.
    /// Either decimal separator and any sign <see cref="NumberText.Parse"/> reads; after a «:» go one or two digits under 60.
    /// </summary>
    public static double? Parse(string text)
    {
        var rest = text.Replace(NumberText.UnitSpace, " ").Trim(' ');
        if (!rest.Contains(':')) return NumberText.Parse(rest);
        var negative = false;
        if (rest[0] is '+' or '-' or '−' or '–')
        {
            negative = rest[0] != '+';
            rest = rest[1..].TrimStart(' ');
        }
        var parts = rest.Split(':');
        if (parts.Length > 3 || rest.Length > 24) return null;
        var total = 0.0;
        for (var index = 0; index < parts.Length; index++)
        {
            var part = parts[index];
            var whole = part.TakeWhile(char.IsAsciiDigit).Count();
            if (whole == 0 || (index < parts.Length - 1 && whole != part.Length) || (index > 0 && whole > 2)
                || NumberText.Parse(part) is not { } value || (index > 0 && value >= 60)) return null;
            total = total * 60 + value;
        }
        return negative && total != 0 ? -total : total;
    }

    static string Pad(ulong value, int width) => value.ToString(System.Globalization.CultureInfo.InvariantCulture).PadLeft(width, '0');
}
