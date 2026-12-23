import { describe, expect, test } from 'bun:test';
import examples from '../../../data/draw-list-examples-v1.json' with { type: 'json' };
import { play, type Call } from '../examples/play.ts';
import { DrawListPath, DrawListRecorder, OP } from '../src/index.ts';

const recorder = new DrawListRecorder();
function record(draw: (c: DrawListRecorder) => void): number[] {
  recorder.begin();
  draw(recorder);
  return Array.from(recorder.end());
}
const square = [OP.PATH, 13, 0, 0, 0, 1, 8, 0, 1, 8, 8, 1, 0, 8, 4];
const black = (path: number) => [OP.FILL, path, 0, 1, 0];

describe('data/draw-list-examples-v1.json', () => {
  for (const example of examples.valid) {
    test(example.name, () => {
      const list = record((c) => play(example.calls as unknown as Call[], c, DrawListPath));
      expect(list).toEqual((example.list as number[]).map(Math.fround));
    });
  }
});

describe('what is written', () => {
  test('nothing painted is an empty list', () => {
    expect(record(() => {})).toEqual([OP.END]);
    expect(
      record((c) => {
        c.save();
        c.translate(4, 4);
        c.lineWidth = 9;
        c.restore();
        c.clearRect();
      }),
    ).toEqual([OP.END]);
  });

  test('what paints nothing is left out', () => {
    const list = record((c) => {
      c.fill();
      c.fillStyle = 'transparent';
      c.fillRect(0, 0, 8, 8);
      c.fillStyle = '#000';
      c.globalAlpha = 0;
      c.fillRect(0, 0, 8, 8);
      c.globalAlpha = 1;
      c.fillStyle = c.createLinearGradient(0, 0, 8, 8);
      c.fillRect(0, 0, 8, 8);
      c.scale(0, 1);
      c.fillStyle = '#000';
      c.fillRect(0, 0, 8, 8);
    });
    expect(list).toEqual([OP.END]);
  });

  test('a save is written only around a clip, and closed at the end', () => {
    const list = record((c) => {
      c.save();
      c.rect(0, 0, 8, 8);
      c.clip();
      c.fill();
    });
    expect(list).toEqual([OP.SAVE, ...square, OP.CLIP, 0, 0, ...black(0), OP.RESTORE, OP.END]);
    const bare = record((c) => {
      c.rect(0, 0, 8, 8);
      c.clip();
    });
    expect(bare).toEqual([OP.SAVE, ...square, OP.CLIP, 0, 0, OP.RESTORE, OP.END]);
  });

  test('a path keeps its number until it changes', () => {
    const path = new DrawListPath();
    path.rect(0, 0, 8, 8);
    const list = record((c) => {
      c.fill(path);
      c.fill(path);
      path.lineTo(4, 4);
      c.fill(path);
    });
    expect(list.slice(0, 25)).toEqual([...square, ...black(0), ...black(0)]);
    expect(list.slice(-6)).toEqual([...black(1), OP.END]);
    expect(record((c) => c.fill(path))[0]).toBe(OP.PATH); // a new list knows nothing of the last
  });

  test('segments without length and closings of nothing are left out', () => {
    const list = record((c) => {
      c.moveTo(50, 50);
      c.closePath();
      c.moveTo(0, 0);
      c.lineTo(0, 0);
      c.bezierCurveTo(0, 0, 0, 0, 0, 0);
      c.lineTo(8, 0);
      c.lineTo(8, 8);
      c.lineTo(0, 8);
      c.closePath();
      c.closePath();
      c.moveTo(70, 70);
      c.fill();
    });
    expect(list).toEqual([...square, ...black(0), OP.END]);
  });

  test('the last move comes back if the path goes on', () => {
    const list = record((c) => {
      c.moveTo(1, 2);
      c.fill();
      c.lineTo(3, 4);
      c.stroke();
    });
    expect(list.slice(0, 8)).toEqual([OP.PATH, 6, 0, 1, 2, 1, 3, 4]);
  });

  test('stops arrive in order, and equal ones keep theirs', () => {
    const list = record((c) => {
      const g = c.createLinearGradient(0, 0, 8, 0);
      g.addColorStop(1, '#000003');
      g.addColorStop(0.5, '#000001');
      g.addColorStop(0.5, '#000002');
      g.addColorStop(0, '#000000');
      c.fillStyle = g;
      c.fillRect(0, 0, 8, 8);
    });
    expect(list.slice(5, 18)).toEqual([4, 0, 0, 1, 0.5, 1, 1, 0.5, 2, 1, 1, 3, 1]);
  });

  test('a full turn the other way round is a turn', () => {
    const turn = (from: number, to: number, back: boolean) => record((c) => (c.arc(0, 0, 8, from, to, back), c.fill()))[1];
    const whole = turn(0, 2 * Math.PI, false);
    expect(turn(0, 2 * Math.PI, true)).toBe(whole);
    expect(turn(0, -2 * Math.PI, true)).toBe(whole);
    expect(turn(2 * Math.PI, 0, false)).toBe(whole);
    expect(turn(0, 40, false)).toBe(whole);
    expect(turn(1, 1, false)).toBeUndefined(); // no turn at all: only the end
  });

  test('a list longer than the memory it starts with', () => {
    const list = record((c) => {
      for (let i = 1; i <= 5000; i++) c.fillRect(0, 0, i, i);
    });
    expect(list.length).toBe(5000 * 20 + 1);
  });
});

describe('colors', () => {
  const read = (style: string) => record((c) => ((c.fillStyle = style), c.fillRect(0, 0, 8, 8))).slice(17, 19);
  test('every way of writing one', () => {
    expect(read('#f80')).toEqual([0xff8800, 1]);
    expect(read('#FF8800')).toEqual([0xff8800, 1]);
    expect(read('#ff880080')).toEqual([0xff8800, Math.fround(128 / 255)]);
    expect(read('rgb(255, 136, 0)')).toEqual([0xff8800, 1]);
    expect(read('rgba(254.6,136,-3,.5)')).toEqual([0xff8800, 0.5]);
    expect(read('rgb(100% 0% 0% / 25%)')).toEqual([0xff0000, 0.25]);
    expect(read('white')).toEqual([0xffffff, 1]);
  });
  test('one that cannot be read throws', () => {
    for (const bad of ['', '#ff', '#ggg', 'rgb(1, 2)', 'rgb(a, b, c)', 'tomato', 'hsl(1 2% 3%)']) expect(() => read(bad)).toThrow('cannot read the color');
  });
});

test('what the list cannot say throws', () => {
  const canvas = recorder as unknown as Record<string, any>;
  const asks: ((c: Record<string, any>) => void)[] = [
    (c) => c.fillText('a', 0, 0),
    (c) => c.drawImage(),
    (c) => c.createPattern(),
    (c) => (c.shadowBlur = 4),
    (c) => (c.shadowOffsetX = 1),
    (c) => (c.globalCompositeOperation = 'multiply'),
    (c) => (c.filter = 'blur(2px)'),
    (c) => ((c.fillStyle = {}), c.fillRect(0, 0, 8, 8)),
    (c) => (c.fillRect(0, 0, 8, 8), c.clearRect(0, 0, 8, 8)),
  ];
  for (const ask of asks) expect(() => record(() => ask(canvas))).toThrow('not part of nu9ve-draw-list-v1');
  expect(() => record(() => Object.assign(canvas, { shadowBlur: 0, filter: 'none', globalCompositeOperation: 'source-over' }))).not.toThrow();
});

test('seven clips at once, and no more', () => {
  const nest = (count: number) =>
    record((c) => {
      for (let i = 0; i < count; i++) {
        c.save();
        c.rect(0, 0, 8, 8);
        c.clip();
      }
    });
  expect(nest(7).slice(-8)).toEqual([...Array(7).fill(OP.RESTORE), OP.END]);
  expect(() => nest(8)).toThrow('more than 7 clips');
  // Restored ones do not count.
  record((c) => {
    for (let i = 0; i < 20; i++) {
      c.save();
      c.rect(0, 0, 8, 8);
      c.clip();
      c.restore();
    }
  });
});

test('painting outside begin() and end() throws', () => {
  expect(() => new DrawListRecorder().fillRect(0, 0, 8, 8)).toThrow('without begin()');
  expect(() => new DrawListRecorder().end()).toThrow('without begin()');
});
