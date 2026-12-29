namespace Nu9ve.Format;

// nu9ve-controls-v1 §3.2 · par de Nu9veFormat NumberText.swift (nu9ve/core). Built digit by digit, without the
// culture's formatter, so every platform writes the same text.

public static class NumberText
{
    /// <summary>U+2212, as wide as a digit in most faces.</summary>
    public const string Minus = "−";
    /// <summary>A no-break space between a number and its unit.</summary>
    public const string UnitSpace = " ";
    public const string NotANumber = "—";
    public static readonly IReadOnlySet<string> TightUnits = new HashSet<string> { "×", "%", "°" };

    /// <summary>Rounded half away from zero to <paramref name="fractionDigits"/>.</summary>
    public static double Rounded(double value, int fractionDigits)
    {
        if (!double.IsFinite(value)) return value;
        var scale = Math.Pow(10, fractionDigits);
        return Math.Round(value * scale, MidpointRounding.AwayFromZero) / scale;
    }

    /// <summary>«−6,0 dB», «440 Hz», «1,25×». No grouping; a rounded zero has no sign.</summary>
    public static string Format(double value, int fractionDigits, string unit = "", string decimalSeparator = ",")
    {
        if (!double.IsFinite(value)) return NotANumber;
        var digits = Math.Max(0, Math.Min(9, fractionDigits));
        var scaled = Math.Round(Math.Abs(value) * Math.Pow(10, digits), MidpointRounding.AwayFromZero);
        if (!(scaled < 9e15)) return NotANumber;
        var units = (ulong)scaled;
        var body = units.ToString(System.Globalization.CultureInfo.InvariantCulture);
        if (digits > 0)
        {
            if (body.Length <= digits) body = new string('0', digits - body.Length + 1) + body;
            body = body[..^digits] + decimalSeparator + body[^digits..];
        }
        var sign = value < 0 && units > 0 ? Minus : "";
        return sign + body + UnitSuffix(unit);
    }

    /// <summary>
    /// What a person typed, or null when it is not one number: «-6», «−6,5 dB», «+3», «50 %». Either decimal separator is
    /// read, and any of the signs «-», «−» and «–». The unit is optional, in any case, and must be <paramref name="unit"/>;
    /// there is no grouping of thousands, so two separators are not a number.
    /// </summary>
    public static double? Parse(string text, string unit = "")
    {
        var rest = text.Replace(UnitSpace, " ").Trim(' ');
        if (unit.Length > 0 && rest.EndsWith(unit, StringComparison.OrdinalIgnoreCase)) rest = rest[..^unit.Length].Trim(' ');
        var negative = false;
        if (rest.Length > 0 && rest[0] is ('+' or '-' or '−' or '–'))
        {
            negative = rest[0] != '+';
            rest = rest[1..].Trim(' ');
        }
        var digits = rest.Replace(',', '.');
        if (digits.Length > 24 || !digits.Any(char.IsAsciiDigit) || digits.Count(c => c == '.') > 1
            || !digits.All(c => c == '.' || char.IsAsciiDigit(c))) return null;
        // The zeros let «,5» and «6,» be read.
        var number = double.Parse("0" + digits + (digits.Contains('.') ? "0" : ""), System.Globalization.CultureInfo.InvariantCulture);
        return negative && number != 0 ? -number : number;
    }

    /// <summary>Decimal units: «999 B», «1,2 KB», «120 GB». One decimal under 10, none from 10 on.</summary>
    public static string Bytes(long count, string decimalSeparator = ",")
    {
        string[] units = ["B", "KB", "MB", "GB", "TB", "PB", "EB"];
        var sign = count < 0 ? Minus : "";
        var magnitude = count == long.MinValue ? (double)long.MaxValue : Math.Abs((double)count);
        if (magnitude < 1000) return sign + ((long)magnitude).ToString(System.Globalization.CultureInfo.InvariantCulture) + UnitSpace + "B";
        var index = 0;
        var value = magnitude;
        while (value >= 1000 && index < units.Length - 1) { value /= 1000; index++; }
        var digits = value < 10 ? 1 : 0;
        var shown = Rounded(value, digits);
        if (shown >= 10 && digits == 1) { digits = 0; shown = Rounded(value, 0); }
        if (shown >= 1000 && index < units.Length - 1) { index++; shown = 1; digits = 1; }
        return sign + Format(shown, digits, "", decimalSeparator) + UnitSpace + units[index];
    }

    static string UnitSuffix(string unit) =>
        string.IsNullOrEmpty(unit) ? "" : TightUnits.Contains(unit) ? unit : UnitSpace + unit;
}
