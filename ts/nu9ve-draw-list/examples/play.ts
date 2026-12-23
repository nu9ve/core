/**
 * A drawing as data. Each call is a method and its arguments, or one of these:
 *   ["=", property, value]                                  sets a property; {"gradient": name} is a gradient
 *   ["gradient", name, "linear" | "radial", points, stops]  makes one; each stop is [offset, color]
 *   ["path", name, calls]                                   makes a Path2D; {"path": name} as an argument is that path
 */
export type Call = readonly [string, ...unknown[]];

type Target = Record<string, any>;

/** Plays the calls on a 2D context: the recorder, or a browser's canvas with its own `Path2D`. */
export function play(calls: readonly Call[], context: Target, Path: new () => Target): void {
  const named = new Map<string, unknown>();
  const value = (v: unknown): unknown => {
    if (v === null || typeof v !== 'object' || Array.isArray(v)) return v;
    const [kind, name] = Object.entries(v)[0];
    const found = named.get(`${kind}:${name}`);
    if (!found) throw new Error(`no ${kind} named ${name}`);
    return found;
  };
  for (const [name, ...args] of calls) {
    if (name === '=') context[args[0] as string] = value(args[1]);
    else if (name === 'gradient') {
      const [key, kind, points, stops] = args as [string, string, number[], [number, string][]];
      const made = kind === 'linear' ? context.createLinearGradient(...points) : context.createRadialGradient(...points);
      for (const [offset, color] of stops) made.addColorStop(offset, color);
      named.set(`gradient:${key}`, made);
    } else if (name === 'path') {
      const path = new Path();
      for (const [method, ...rest] of args[1] as Call[]) path[method](...rest.map(value));
      named.set(`path:${args[0]}`, path);
    } else context[name](...args.map(value));
  }
}
