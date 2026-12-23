/**
 * Writes data/draw-list-examples-v1.json: the drawings and the list the recorder gives for each.
 *   bun examples/write.ts            writes it; then run scripts/draw-list-examples.py, which paints the images
 *   bun examples/write.ts --check    fails if the file is not what this would write
 */
import { readFileSync, writeFileSync } from 'node:fs';
import { DrawListPath, DrawListRecorder } from '../src/index.ts';
import { drawings, rejected } from './drawings.ts';
import { play } from './play.ts';

const file = new URL('../../../data/draw-list-examples-v1.json', import.meta.url);

/** The shortest decimal that is the same 32-bit number. */
function shortest(value: number): number {
  for (let digits = 1; digits < 9; digits++) {
    const short = Number(value.toPrecision(digits));
    if (Math.fround(short) === value) return short;
  }
  return Number(value.toPrecision(9));
}

const recorder = new DrawListRecorder();
const valid = drawings.map(({ calls, ...rest }) => {
  recorder.begin();
  play(calls, recorder, DrawListPath);
  return { ...rest, calls, list: Array.from(recorder.end(), shortest) };
});

const lines = (items: readonly unknown[], indent: string) => items.map((item) => indent + JSON.stringify(item)).join(',\n');
const text = `{
  "contract": "nu9ve-draw-list-v1",
  "tolerance": {"different": 0.02, "ssim": 0.98},
  "valid": [
${valid
  .map(
    (d) => `    {
      "name": ${JSON.stringify(d.name)},
      "about": ${JSON.stringify(d.about)},
      "width": ${d.width},
      "height": ${d.height},${d.tolerance ? `\n      "tolerance": ${JSON.stringify(d.tolerance)},` : ''}
      "calls": [
${lines(d.calls, '        ')}
      ],
      "list": ${JSON.stringify(d.list)}
    }`,
  )
  .join(',\n')}
  ],
  "invalid": [
${lines(rejected, '    ')}
  ]
}
`;

if (process.argv.includes('--check')) {
  if (readFileSync(file, 'utf8') !== text) {
    console.error('data/draw-list-examples-v1.json is out of date: run bun examples/write.ts');
    process.exit(1);
  }
} else {
  writeFileSync(file, text);
  console.log(`${valid.length} drawings, ${rejected.length} rejected lists`);
}
