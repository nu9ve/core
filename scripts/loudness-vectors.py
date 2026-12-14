#!/usr/bin/env python3
"""Writes data/audio/loudness-vectors-v1.json, the vectors of rust/nu9ve-loudness.

Two kinds of case:

- goldens: SoundBender's 23 golden renders (its Tests/Goldens), copied as raw PCM to
  data/audio/loudness-goldens/ with the integrated LUFS its manifest records. They cannot be
  regenerated here: the recipes need SoundBender's own engine. So the PCM is the vector, and its
  sha256 is checked before anyone measures it.
- ebu: the EBU Tech 3341 (2023) and Tech 3342 (2023) minimum-requirement signals that can be
  synthesised, as recipes. Each implementation synthesises them and checks the expected values
  with the tolerance of the standard. Left out: the authentic programmes (3341 #7 and #8, 3342 #5
  and #6), which are recordings, and the 'live' meter cases (3341 #11 and #14), which check a
  series of readings over time rather than a file.

    python3 -I scripts/loudness-vectors.py                          rewrite the ebu part, keep the goldens
    python3 -I scripts/loudness-vectors.py --goldens <Tests/Goldens>  import the goldens again
    python3 -I scripts/loudness-vectors.py --check                  fail if the file is not what this writes
"""

import hashlib
import json
import shutil
import subprocess
import sys
from pathlib import Path

DATA = Path(__file__).resolve().parent.parent / 'data' / 'audio'
OUT = DATA / 'loudness-vectors-v1.json'
PCM = DATA / 'loudness-goldens'
RATES = [44100, 48000, 96000]
STEREO = [1.0, 1.0]
TOLERANCE_LU = {'below': 0.1, 'above': 0.1}
TOLERANCE_LRA = {'below': 1.0, 'above': 1.0}
TOLERANCE_TP = {'below': 0.4, 'above': 0.2}


def tones(levels, seconds, weights=STEREO):
    """Sine segments at 1 kHz; a level of None is silence. The phase runs on across segments."""
    return {
        'kind': 'sine_segments',
        'hz': 1000.0,
        'weights': weights,
        'segments': [{'seconds': s, 'dbfs': None if level is None else [level] * len(weights)}
                     for level, s in zip(levels, seconds)],
    }


def case(name, signal, expect, tolerance, note=None):
    out = {'name': name, 'sample_rates': RATES, 'signal': signal, 'expect': expect, 'tolerance': tolerance}
    if note:
        out['note'] = note
    return out


def tech3341():
    cases = [
        case('tech3341-1', tones([-23.0], [20.0]),
             {'momentary_max_lufs': -23.0, 'short_term_max_lufs': -23.0, 'integrated_lufs': -23.0}, TOLERANCE_LU),
        case('tech3341-2', tones([-33.0], [20.0]),
             {'momentary_max_lufs': -33.0, 'short_term_max_lufs': -33.0, 'integrated_lufs': -33.0}, TOLERANCE_LU),
        case('tech3341-3', tones([-36.0, -23.0, -36.0], [10.0, 60.0, 10.0]), {'integrated_lufs': -23.0}, TOLERANCE_LU),
        case('tech3341-4', tones([-72.0, -36.0, -23.0, -36.0, -72.0], [10.0, 10.0, 60.0, 10.0, 10.0]),
             {'integrated_lufs': -23.0}, TOLERANCE_LU),
        case('tech3341-5', tones([-26.0, -20.0, -26.0], [20.0, 20.1, 20.0]), {'integrated_lufs': -23.0}, TOLERANCE_LU),
        case('tech3341-6', {
            'kind': 'sine_segments',
            'hz': 1000.0,
            # L, R, C, Ls, Rs.
            'weights': [1.0, 1.0, 1.0, 1.41, 1.41],
            'segments': [{'seconds': 20.0, 'dbfs': [-28.0, -28.0, -24.0, -30.0, -30.0]}],
        }, {'integrated_lufs': -23.0}, TOLERANCE_LU),
        case('tech3341-9', tones([-20.0, -30.0] * 5, [1.34, 1.66] * 5), {'short_term_max_lufs': -23.0}, TOLERANCE_LU,
             'The standard asks for S = −23.0 constant after 3 s; a file meter checks its maximum.'),
    ]
    for i in range(20):
        cases.append(case(f'tech3341-10-{i:02d}', tones([None, -23.0, None], [round(i * 0.15, 2), 3.0, 1.0]),
                          {'short_term_max_lufs': -23.0}, TOLERANCE_LU))
    cases.append(case('tech3341-12', tones([-20.0, -30.0] * 25, [0.18, 0.22] * 25), {'momentary_max_lufs': -23.0},
                      TOLERANCE_LU, 'The standard asks for M = −23.0 constant after 1 s; a file meter checks its maximum.'))
    for i in range(20):
        cases.append(case(f'tech3341-13-{i:02d}', tones([None, -23.0, None], [round(i * 0.02, 2), 0.4, 1.0]),
                          {'momentary_max_lufs': -23.0}, TOLERANCE_LU))
    for name, divisor, amplitude, phase, peak in [
        ('tech3341-15', 4, 0.5, 0.0, -6.0),
        ('tech3341-16', 4, 0.5, 45.0, -6.0),
        ('tech3341-17', 6, 0.5, 60.0, -6.0),
        ('tech3341-18', 8, 0.5, 67.5, -6.0),
        ('tech3341-19', 4, 1.41, 45.0, 3.0),
    ]:
        cases.append(case(name, {
            'kind': 'sine_ratio',
            'rate_divisor': divisor,
            'amplitude': amplitude,
            'phase_degrees': phase,
            'seconds': 1.0,
            'fade_ms': 10.0,
            'channels': 2,
        }, {'true_peak_dbtp': peak}, TOLERANCE_TP))
    for offset in range(4):
        cases.append(case(f'tech3341-{20 + offset}', {
            'kind': 'oversampled_burst',
            'oversampling': 4,
            'base_divisor': 6,
            'base_amplitude': 0.5,
            'burst_divisor': 4,
            'burst_amplitude': 1.0,
            'seconds': 1.0,
            'fade_ms': 10.0,
            'lowpass_taps': 255,
            'offset': offset,
            'channels': 2,
        }, {'true_peak_dbtp': 0.0}, TOLERANCE_TP))
    return cases


def tech3342():
    return [
        case('tech3342-1', tones([-20.0, -30.0], [20.0, 20.0]), {'loudness_range_lu': 10.0}, TOLERANCE_LRA),
        case('tech3342-2', tones([-20.0, -15.0], [20.0, 20.0]), {'loudness_range_lu': 5.0}, TOLERANCE_LRA),
        case('tech3342-3', tones([-40.0, -20.0], [20.0, 20.0]), {'loudness_range_lu': 20.0}, TOLERANCE_LRA),
        case('tech3342-4', tones([-50.0, -35.0, -20.0, -35.0, -50.0], [20.0] * 5), {'loudness_range_lu': 15.0},
             TOLERANCE_LRA),
    ]


EBU = {
    'source': 'EBU Tech 3341 (2023) table 1 and EBU Tech 3342 (2023) table 1',
    'signals': {
        'sine_segments': 'Planar channels of a sine at hz, phase 0 at the first sample and running on across '
                         'segments; each segment lasts round(end · rate) − round(start · rate) samples, its '
                         'amplitude per channel is 10^(dbfs/20) (peak level), or silence when dbfs is null. '
                         'weights are the BS.1770 channel weights.',
        'sine_ratio': 'amplitude · sin(2π n / rate_divisor + phase_degrees), equal in every channel, with a '
                      'raised-cosine fade in and out of fade_ms.',
        'oversampled_burst': 'At oversampling · rate: a sine of rate/base_divisor and base_amplitude; at the zero '
                             'crossing nearest the middle, one period of rate/burst_divisor and burst_amplitude, '
                             'then the base sine again from phase 0; a raised-cosine fade of fade_ms. Low-passed '
                             'with a Hann-windowed sinc of lowpass_taps taps cut at rate/2 with unity gain at DC, '
                             'then one sample in oversampling kept, starting at offset.',
    },
    'tolerance': 'The expected value may be off by up to `below` under it and `above` over it.',
    'cases': tech3341() + tech3342(),
}


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def import_goldens(folder):
    folder = Path(folder).resolve()
    manifest = json.loads((folder / 'manifest.json').read_text())
    commit = subprocess.run(['git', '-C', str(folder), 'log', '-1', '--format=%h', '--', '.'],
                            capture_output=True, text=True, check=True).stdout.strip()
    PCM.mkdir(parents=True, exist_ok=True)
    cases = []
    for c in manifest['cases']:
        source = folder / c['file']
        digest = sha256(source)
        if digest != c['sha256']:
            sys.exit(f'{source}: sha256 {digest} is not the manifest\'s {c["sha256"]}')
        shutil.copyfile(source, PCM / c['file'])
        cases.append({
            'name': c['name'],
            'file': c['file'],
            'channels': c['channels'],
            'frames': c['frames'],
            'sha256': digest,
            'integrated_lufs': c.get('integratedLUFS'),
            # The manifest has no short-term value for renders under 3 s, which is all of them.
            'short_term_max_lufs': c.get('shortTermLUFS'),
        })
    return {
        'source': f'SoundBender Tests/Goldens at soundshop {commit}, rendered by its {manifest["engine"]} engine; '
                  'LUFS rounded to 1e-4 by its manifest',
        'folder': 'loudness-goldens',
        'format': 'float32 little endian, planar (all of channel 0, then channel 1), no header',
        'sample_rate': manifest['sampleRate'],
        'tolerance_lu': manifest['tolerance']['loudnessLU'],
        'cases': cases,
    }


def document(goldens):
    return {
        'piece': 'nu9ve-loudness',
        'version': 1,
        'written_by': 'scripts/loudness-vectors.py',
        'goldens': goldens,
        'ebu': EBU,
    }


def text(value):
    return json.dumps(value, ensure_ascii=False, indent=2) + '\n'


def main():
    args = sys.argv[1:]
    current = json.loads(OUT.read_text()) if OUT.exists() else None
    if args == ['--check']:
        if current is None:
            sys.exit(f'missing {OUT}')
        if OUT.read_text() != text(document(current['goldens'])):
            sys.exit(f'{OUT} is not what scripts/loudness-vectors.py writes. Run it and review the diff.')
        for c in current['goldens']['cases']:
            path = PCM / c['file']
            if not path.exists() or sha256(path) != c['sha256']:
                sys.exit(f'{path}: missing or not the sha256 the vectors record')
        print(f'{OUT.name}: up to date, {len(current["goldens"]["cases"])} goldens and '
              f'{len(EBU["cases"])} EBU cases.')
        return
    if len(args) == 2 and args[0] == '--goldens':
        goldens = import_goldens(args[1])
    elif not args and current is not None:
        goldens = current['goldens']
    else:
        sys.exit(__doc__)
    OUT.write_text(text(document(goldens)))
    print(f'Wrote {OUT}: {len(goldens["cases"])} goldens, {len(EBU["cases"])} EBU cases.')


if __name__ == '__main__':
    main()
