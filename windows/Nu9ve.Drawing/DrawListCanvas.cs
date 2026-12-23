using System.Numerics;
using System.Runtime.InteropServices;
using Microsoft.Graphics.Canvas;
using Microsoft.Graphics.Canvas.Brushes;
using Microsoft.Graphics.Canvas.Geometry;
using Windows.Foundation;
using Windows.Graphics.DirectX;
using Windows.UI;

namespace Nu9ve.Drawing;

// nu9ve-draw-list-v1 · origen: DrawListCoreGraphics.swift de swift/Sources/Nu9veDrawList. Direct2D sirve igual para lo
// chico y lo grande (suaviza cada figura con su cobertura, no con muestras), así que aquí hay un solo reproductor: el que
// pide la imagen elige el dispositivo, con GPU o sin ella.

/// <summary>
/// Paints a <see cref="DrawList"/> with Direct2D (Win2D), on a swap chain or on an image. Keep one for a drawing that
/// moves: making the brush of a gradient costs more than painting with it, and from one frame to the next most of them only
/// change place. From one thread at a time.
/// </summary>
public sealed class DrawListCanvas : IDisposable
{
    readonly Dictionary<float[], Shade> shades = new(new SameNumbers());
    CanvasDevice? device;
    int turn;

    /// <summary>
    /// Paints the list on <paramref name="session"/>, over what it has. The session's units are the pixels of the list: a
    /// target at 96 DPI, or <see cref="CanvasUnits.Pixels"/>. Its transform is kept.
    /// </summary>
    public void Draw(CanvasDrawingSession session, DrawList list)
    {
        if (session.Device != device)
        {
            Dispose();
            device = session.Device;
        }
        turn++;
        var before = session.Transform;
        using (var player = new Player(this, session, list, before)) player.Play();
        session.Transform = before;
        // A gradient that changes its colors makes a brush each time: the old ones go.
        foreach (var (key, shade) in shades)
            if (shade.Turn < turn - 1)
            {
                shade.Dispose();
                shades.Remove(key);
            }
    }

    /// <summary>Lets go of the brushes. It may paint again.</summary>
    public void Dispose()
    {
        foreach (var shade in shades.Values) shade.Dispose();
        shades.Clear();
        device = null;
    }

    /// <summary>The list on a transparent image, premultiplied, in the sRGB values of the list.</summary>
    public static CanvasRenderTarget Image(DrawList list, ICanvasResourceCreator device, int width, int height)
    {
        var image = new CanvasRenderTarget(device, width, height, 96, DirectXPixelFormat.B8G8R8A8UIntNormalized, CanvasAlphaMode.Premultiplied);
        using var session = image.CreateDrawingSession();
        session.Clear(Color.FromArgb(0, 0, 0, 0));
        using var player = new DrawListCanvas();
        player.Draw(session, list);
        return image;
    }

    struct State()
    {
        public Matrix3x2 Matrix = Matrix3x2.Identity;
        public int Clips = 0;
        public float Alpha = 1;
        public float Width = 1;
        public CanvasCapStyle Cap = CanvasCapStyle.Flat;
        public CanvasLineJoin Join = CanvasLineJoin.MiterOrBevel;
        public float Miter = 10;
        public float Phase = 0;
        public float[] Dashes = [];
    }

    /// <summary>The geometry of a path is made when it is first used, once per fill rule.</summary>
    sealed class Path(int from, int to)
    {
        public readonly int From = from, To = to;
        public CanvasGeometry? Winding, EvenOdd;
    }

    /// <summary>The brush of some stops, anywhere.</summary>
    sealed class Shade(ICanvasBrush brush) : IDisposable
    {
        public readonly ICanvasBrush Brush = brush;
        /// <summary>The last drawing that used it.</summary>
        public int Turn;
        public void Dispose() => (Brush as IDisposable)?.Dispose();
    }

    sealed class SameNumbers : IEqualityComparer<float[]>, IAlternateEqualityComparer<ReadOnlySpan<float>, float[]>
    {
        public bool Equals(float[]? a, float[]? b) => a.AsSpan().SequenceEqual(b);
        public int GetHashCode(float[] numbers) => GetHashCode(numbers.AsSpan());
        public bool Equals(ReadOnlySpan<float> a, float[] b) => a.SequenceEqual(b);
        public int GetHashCode(ReadOnlySpan<float> numbers)
        {
            var hash = new HashCode();
            hash.AddBytes(MemoryMarshal.AsBytes(numbers));
            return hash.ToHashCode();
        }
        public float[] Create(ReadOnlySpan<float> numbers) => numbers.ToArray();
    }

    // The list was checked: codes, counts and numbers are good.
    sealed class Player(DrawListCanvas canvas, CanvasDrawingSession session, DrawList list, Matrix3x2 before) : IDisposable
    {
        readonly CanvasSolidColorBrush solid = new(session, Color.FromArgb(255, 0, 0, 0));
        readonly List<Path> paths = new(list.PathCount);
        /// <summary>Where each gradient starts in the list.</summary>
        readonly List<int> gradients = new(list.GradientCount);
        readonly Stack<State> saved = new();
        readonly Stack<CanvasActiveLayer> layers = new();
        State state = new();
        CanvasStrokeStyle? line;

        public void Play()
        {
            var values = list.Values;
            for (var i = 0; (DrawOrder)(int)values[i] is var order and not DrawOrder.End;)
            {
                var size = DrawList.SizeOf(values, i);
                Play(order, i, values.Slice(i, size));
                i += size;
            }
        }

        void Play(DrawOrder order, int at, ReadOnlySpan<float> v)
        {
            switch (order)
            {
                case DrawOrder.Save:
                    saved.Push(state);
                    break;
                case DrawOrder.Restore:
                    state = saved.Pop();
                    while (layers.Count > state.Clips) layers.Pop().Dispose();
                    Forget(ref line);
                    session.Transform = state.Matrix * before;
                    break;
                case DrawOrder.Clip:
                    layers.Push(session.CreateLayer(1, Geometry((int)v[1], evenOdd: v[2] == 1)));
                    state.Clips++;
                    break;
                case DrawOrder.Transform:
                    state.Matrix = new Matrix3x2(v[1], v[2], v[3], v[4], v[5], v[6]);
                    session.Transform = state.Matrix * before;
                    break;
                case DrawOrder.Path:
                    paths.Add(new Path(at + 2, at + v.Length));
                    break;
                case DrawOrder.Linear:
                case DrawOrder.Radial:
                    gradients.Add(at);
                    break;
                case DrawOrder.Fill:
                    session.FillGeometry(Geometry((int)v[1], evenOdd: v[4] == 1), Solid(v[2], v[3]));
                    break;
                case DrawOrder.FillGradient:
                    Paint(Geometry((int)v[1], evenOdd: v[3] == 1), gradients[(int)v[2]], stroke: false);
                    break;
                case DrawOrder.Stroke:
                    session.DrawGeometry(Geometry((int)v[1], evenOdd: false), Solid(v[2], v[3]), state.Width, Line());
                    break;
                case DrawOrder.StrokeGradient:
                    Paint(Geometry((int)v[1], evenOdd: false), gradients[(int)v[2]], stroke: true);
                    break;
                case DrawOrder.Line:
                    state.Width = v[1];
                    state.Cap = (int)v[2] switch { 1 => CanvasCapStyle.Round, 2 => CanvasCapStyle.Square, _ => CanvasCapStyle.Flat };
                    state.Join = (int)v[3] switch { 1 => CanvasLineJoin.Round, 2 => CanvasLineJoin.Bevel, _ => CanvasLineJoin.MiterOrBevel };
                    state.Miter = v[4];
                    Forget(ref line);
                    break;
                case DrawOrder.Dash:
                    state.Phase = v[1];
                    state.Dashes = v[3..].ToArray();
                    Forget(ref line);
                    break;
                case DrawOrder.Alpha:
                    state.Alpha = v[1];
                    break;
            }
        }

        // MARK: Shapes

        CanvasGeometry Geometry(int index, bool evenOdd)
        {
            var path = paths[index];
            return evenOdd ? path.EvenOdd ??= Build(path, true) : path.Winding ??= Build(path, false);
        }

        CanvasGeometry Build(Path path, bool evenOdd)
        {
            var values = list.Values;
            using var builder = new CanvasPathBuilder(session);
            builder.SetFilledRegionDetermination(evenOdd ? CanvasFilledRegionDetermination.Alternate : CanvasFilledRegionDetermination.Winding);
            var first = Vector2.Zero;
            var open = false;
            for (var k = path.From; k < path.To;)
            {
                var segment = (DrawSegment)(int)values[k];
                var v = values.Slice(k, DrawList.SizeOf(segment));
                k += v.Length;
                if (segment == DrawSegment.Move)
                {
                    if (open) builder.EndFigure(CanvasFigureLoop.Open);
                    open = false;
                    first = new Vector2(v[1], v[2]);
                    continue;
                }
                // After closing, whatever follows starts another figure at the same point (§3).
                if (!open) builder.BeginFigure(first);
                open = true;
                switch (segment)
                {
                    case DrawSegment.Line: builder.AddLine(v[1], v[2]); break;
                    case DrawSegment.Quad: builder.AddQuadraticBezier(new(v[1], v[2]), new(v[3], v[4])); break;
                    case DrawSegment.Cubic: builder.AddCubicBezier(new(v[1], v[2]), new(v[3], v[4]), new(v[5], v[6])); break;
                    default:
                        builder.EndFigure(CanvasFigureLoop.Closed);
                        open = false;
                        break;
                }
            }
            if (open) builder.EndFigure(CanvasFigureLoop.Open);
            return CanvasGeometry.CreatePath(builder);
        }

        /// <summary>The line of the state. Direct2D measures the dashes and their phase in widths of the line.</summary>
        CanvasStrokeStyle Line()
        {
            if (line is not null) return line;
            line = new CanvasStrokeStyle
            {
                StartCap = state.Cap, EndCap = state.Cap, DashCap = state.Cap, LineJoin = state.Join, MiterLimit = state.Miter,
                TransformBehavior = CanvasStrokeTransformBehavior.Normal,
            };
            if (state.Dashes.Length > 0)
            {
                var width = state.Width;
                line.CustomDashStyle = Array.ConvertAll(state.Dashes, length => length / width);
                line.DashOffset = state.Phase / width;
            }
            return line;
        }

        // MARK: Colors

        /// <summary>The color goes opaque and the alpha apart, so it is not rounded to 8 bits before mixing.</summary>
        CanvasSolidColorBrush Solid(float rgb, float alpha)
        {
            solid.Color = Opaque((int)rgb);
            solid.Opacity = alpha * state.Alpha;
            return solid;
        }

        void Paint(CanvasGeometry shape, int gradient, bool stroke)
        {
            var values = list.Values;
            var v = values.Slice(gradient, DrawList.SizeOf(values, gradient));
            if ((DrawOrder)(int)v[0] == DrawOrder.Linear)
            {
                var (start, end) = (new Vector2(v[1], v[2]), new Vector2(v[3], v[4]));
                if (start == end) return;
                var linear = (CanvasLinearGradientBrush)Brush(v[6..], from: 0, to: 1, linear: true);
                (linear.StartPoint, linear.EndPoint) = (start, end);
                Paint(shape, linear, stroke);
                return;
            }
            var (c0, r0, c1, r1) = (new Vector2(v[1], v[2]), v[3], new Vector2(v[4], v[5]), v[6]);
            if (c0 == c1 && r0 == r1) return;
            // Direct2D knows one circle and the point its rays leave from. When one of the two circles holds the other,
            // every point has a single circle, and following them down to radius zero gives that point; the position in
            // the gradient is then the radius over that of the large circle.
            if (Vector2.Distance(c0, c1) > Math.Abs(r1 - r0) * 0.98f)
            {
                using var cone = new Cone(v).Paint(session, state.Matrix, stroke
                    ? shape.ComputeStrokeBounds(state.Width, Line(), state.Matrix, CanvasGeometry.DefaultFlatteningTolerance)
                    : shape.ComputeBounds(state.Matrix));
                if (cone is not null) Paint(shape, cone, stroke);
                return;
            }
            var (center, radius) = r1 > r0 ? (c1, r1) : (c0, r0);
            var radial = (CanvasRadialGradientBrush)Brush(v[8..], from: r0 / radius, to: r1 / radius, linear: false);
            (radial.Center, radial.RadiusX, radial.RadiusY) = (center, radius, radius);
            radial.OriginOffset = c0 + (c1 - c0) * (r0 / (r0 - r1)) - center;
            Paint(shape, radial, stroke);
        }

        void Paint(CanvasGeometry shape, ICanvasBrush brush, bool stroke)
        {
            brush.Opacity = state.Alpha;
            if (stroke) session.DrawGeometry(shape, brush, state.Width, Line());
            else session.FillGeometry(shape, brush);
        }

        /// <summary>The brush of these stops, set between two positions of its own: the one of the last frame, if they are
        /// the same. Its place is still to be given.</summary>
        ICanvasBrush Brush(ReadOnlySpan<float> stops, float from, float to, bool linear)
        {
            var length = stops.Length + 3;
            Span<float> key = length <= 128 ? stackalloc float[length] : new float[length];
            (key[0], key[1], key[2]) = (linear ? 1 : 0, from, to);
            stops.CopyTo(key[3..]);
            var known = canvas.shades.GetAlternateLookup<ReadOnlySpan<float>>();
            if (!known.TryGetValue(key, out var shade))
            {
                var made = Stops(stops, from, to);
                shade = new Shade(linear
                    ? new CanvasLinearGradientBrush(session, made, CanvasEdgeBehavior.Clamp, CanvasAlphaMode.Straight)
                    : new CanvasRadialGradientBrush(session, made, CanvasEdgeBehavior.Clamp, CanvasAlphaMode.Straight));
                known[key] = shade;
            }
            shade.Turn = canvas.turn;
            return shade.Brush;
        }

        static CanvasGradientStop[] Stops(ReadOnlySpan<float> v, float from, float to)
        {
            var stops = new CanvasGradientStop[v.Length / 3];
            for (var n = 0; n < stops.Length; n++)
            {
                var color = Opaque((int)v[n * 3 + 1]);
                color.A = (byte)MathF.Round(v[n * 3 + 2] * 255);
                stops[n] = new CanvasGradientStop { Position = from + v[n * 3] * (to - from), Color = color };
            }
            // From the large circle to the small one the radii go down, and Direct2D wants them going up.
            if (stops.Length > 1 && stops[0].Position > stops[^1].Position) Array.Reverse(stops);
            return stops;
        }

        static Color Opaque(int rgb) => Color.FromArgb(255, (byte)(rgb >> 16), (byte)(rgb >> 8), (byte)rgb);

        static void Forget(ref CanvasStrokeStyle? style)
        {
            style?.Dispose();
            style = null;
        }

        public void Dispose()
        {
            while (layers.TryPop(out var layer)) layer.Dispose();
            foreach (var path in paths)
            {
                path.Winding?.Dispose();
                path.EvenOdd?.Dispose();
            }
            Forget(ref line);
            solid.Dispose();
        }
    }

    /// <summary>
    /// A gradient between two circles, neither inside the other: it is a cone, with points where nothing is painted.
    /// Direct2D has no brush for it, so its pixels are worked out here, as the contract's reference does.
    /// </summary>
    sealed class Cone
    {
        readonly Vector2 c0, d;
        readonly double r0, dr;
        readonly (float At, Vector4 Color)[] stops;

        public Cone(ReadOnlySpan<float> v)
        {
            c0 = new(v[1], v[2]);
            d = new Vector2(v[4], v[5]) - c0;
            r0 = v[3];
            dr = v[6] - r0;
            stops = new (float, Vector4)[(v.Length - 8) / 3];
            for (var n = 0; n < stops.Length; n++)
            {
                var rgb = (int)v[8 + n * 3 + 1];
                stops[n] = (v[8 + n * 3], new Vector4(rgb >> 16, rgb >> 8 & 255, rgb & 255, v[8 + n * 3 + 2] * 255));
            }
        }

        /// <summary>A brush with the pixels of <paramref name="bounds"/>, in pixels of the list; null when it has none.</summary>
        public CanvasImageBrush? Paint(CanvasDrawingSession session, Matrix3x2 matrix, Rect bounds)
        {
            // Only what a canvas may have: a shape may be much larger, and a session does not say its size.
            const int Largest = 4096;
            var left = (int)Math.Max(Math.Floor(bounds.Left) - 1, 0);
            var top = (int)Math.Max(Math.Floor(bounds.Top) - 1, 0);
            var width = (int)Math.Min(Math.Ceiling(bounds.Right) + 1 - left, Largest);
            var height = (int)Math.Min(Math.Ceiling(bounds.Bottom) + 1 - top, Largest);
            if (width <= 0 || height <= 0 || !Matrix3x2.Invert(matrix, out var inverse)) return null;

            var pixels = new byte[width * height * 4];
            var row = MemoryMarshal.Cast<byte, uint>(pixels.AsSpan());
            for (var y = 0; y < height; y++)
                for (var x = 0; x < width; x++)
                    if (Place(Vector2.Transform(new(left + x + 0.5f, top + y + 0.5f), inverse)) is { } t)
                        row[y * width + x] = Color(t);
            // The brush keeps its image alive; both go with the brush.
            var image = CanvasBitmap.CreateFromBytes(session, pixels, width, height, DirectXPixelFormat.B8G8R8A8UIntNormalized, 96, CanvasAlphaMode.Premultiplied);
            return new CanvasImageBrush(session, image)
            {
                SourceRectangle = new Rect(0, 0, width, height),
                // Back from the pixels to the space of the shape, where a brush lives.
                Transform = Matrix3x2.CreateTranslation(left, top) * inverse,
            };
        }

        /// <summary>The largest position whose circle passes through the point, with a radius from zero up (§4).</summary>
        double? Place(Vector2 point)
        {
            double x = point.X - c0.X, y = point.Y - c0.Y;
            // A t² − 2 B t + C = 0.
            double a = (double)d.X * d.X + (double)d.Y * d.Y - dr * dr, b = x * d.X + y * d.Y + r0 * dr, c = x * x + y * y - r0 * r0;
            if (Math.Abs(a) <= 1e-6 * Math.Max(d.LengthSquared(), dr * dr))
            {
                if (b == 0) return null;
                var only = c / (2 * b);
                return r0 + only * dr >= 0 ? only : null;
            }
            var q = b * b - a * c;
            if (q < 0) return null;
            q = Math.Sqrt(q);
            var (one, other) = ((b + q) / a, (b - q) / a);
            if (one < other) (one, other) = (other, one);
            return r0 + one * dr >= 0 ? one : r0 + other * dr >= 0 ? other : null;
        }

        /// <summary>Mixed without premultiplying, and premultiplied to store it: BGRA.</summary>
        uint Color(double t)
        {
            var color = stops[0].Color;
            for (var k = 1; k < stops.Length && t >= stops[k - 1].At; k++)
                color = t >= stops[k].At ? stops[k].Color : Vector4.Lerp(stops[k - 1].Color, stops[k].Color, (float)((t - stops[k - 1].At) / (stops[k].At - stops[k - 1].At)));
            var alpha = color.W / 255;
            return (uint)MathF.Round(color.W) << 24 | (uint)MathF.Round(color.X * alpha) << 16 | (uint)MathF.Round(color.Y * alpha) << 8 | (uint)MathF.Round(color.Z * alpha);
        }
    }
}
