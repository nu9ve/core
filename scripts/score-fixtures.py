#!/usr/bin/env python3
"""Writes the score manifests that Nu9veScore's tests render (swift/Tests/Nu9veScoreTests/Fixtures/).

v1.json uses only what the first engine had, so revision 1 must render it with the same samples as that
engine; v2.json uses everything the second engine added (world percussion, FX, synths, insert EQ, LFOs,
tension, tape, clips), so revision 2 must match that engine. v2-layers.json adds what the second engine
brought later behind new parameters (layered, drifting and wavetable pads, unison leads, two-band basses,
the jingle drum, per-stem bus FX, ducked returns and the morph lane), also at revision 2. v2-sections.json
and v2-performance.json are shaped like what the second engine's manifest writer sends at its revisions 3
and 4: layered instruments, stem chains, breathing returns and section lanes; then the horn model
(`model: "horn"` on brass), the palette of lead voices, grace notes and performance lanes (drifting
filters, moving beds, echo throws). Those revisions live in the writer, not in the engine, so both render
at engine revision 2. Short (2.5 to 3 s), so the debug tests stay fast.

    python3 -I scripts/score-fixtures.py          rewrite the files
    python3 -I scripts/score-fixtures.py --check  fail if they are not what this script writes
"""

import json
import sys
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / 'swift' / 'Tests' / 'Nu9veScoreTests' / 'Fixtures'


def inst(voice, stem, **params):
    item = {'id': '%s-%d' % (voice, len(params)), 'kind': voice, 'stem': stem, 'gain_db': -6, 'pan': 0,
            'params': params, 'sends': {'room': 0.2, 'hall': 0.15}}
    return item


def manifest(schema, instruments, extra):
    events = []
    for index, _ in enumerate(instruments):
        start = round(0.04 * (index % 40), 4)
        note = 48 + (index * 5) % 24
        events.append([start, 0.45, index, note, 0.8, ((index % 5) - 2) * 0.2])
    value = {
        'schema': schema, 'sample_rate': 48000, 'duration': 2.5, 'seed': 7,
        'instruments': instruments, 'events': events,
        'automation': [{'inst': 0, 'param': 'cutoff', 't': [0, 2.5], 'v': [0.4, 1]}],
        'duck': {'rate': 20, 'values': [0, 0.5, 1, 0.5, 0] * 10, 'depth_db': 9},
        'delay_segments': [[0, 0.25, 0.375, 0.35, 3800]],
        'buses': {'hall': {'rt60': 2.4}},
        'master': {'gain_db': -6, 'glue_threshold_db': -20, 'glue_ratio': 1.8, 'ceiling_db': -1,
                   'low_shelf_db': 1, 'high_shelf_db': 1},
    }
    value.update(extra)
    return value


def first_engine():
    drums = ['kick', 'snare', 'clap', 'brush', 'rimshot', 'rim', 'hat', 'ohat', 'ride', 'crash', 'tom', 'conga',
             'bongo', 'tambora', 'timbale', 'cowbell', 'metal', 'clave', 'shaker', 'guiro', 'tick', 'glitch']
    instruments = [inst('pad', 'harmony', wave=w) for w in ('saw', 'tri', 'square', 'mix')]
    instruments += [inst('stab', 'harmony'), inst('keys', 'harmony'), inst('modal', 'harmony', material='glass'),
                    inst('pluck', 'lead')]
    instruments += [inst('bass', 'bass', mode=m) for m in ('round', 'sub', '808', 'acid', 'reese')]
    instruments += [inst('lead', 'lead', wave=w) for w in ('saw', 'square', 'tri', 'sine', 'pulse', 'supersaw', 'chip', 'flute')]
    instruments += [inst('drum', 'drums', kind=k) for k in drums]
    instruments += [inst('texture', 'texture', kind=k, notes=[60, 64, 67], density=40) for k in ('drone', 'air', 'hiss', 'crackle', 'grains', 'data')]
    instruments += [inst('fx', 'fx', kind=k) for k in ('riser', 'downlifter', 'impact', 'swell')]
    for item in instruments:
        if item['kind'] == 'bass':
            item['insert'] = {'drive': 0.6}
    return manifest('first-score-v1', instruments, {'level': {'rate': 20, 'values_db': [0, -3, -6, -3, 0] * 10}})


def second_engine():
    base = first_engine()['instruments']
    instruments = [dict(item) for item in base]
    instruments += [inst('drum', 'drums', kind=k) for k in ('rattle', 'snap', 'gsnare')]
    instruments += [inst('membrane', 'drums', mode=m) for m in ('huehuetl', 'teponaztli')]
    instruments += [inst(k, 'harmony') for k in ('bird', 'conch', 'whistle', 'fm', 'piano', 'strings', 'brass', 'growl', 'logdrum')]
    instruments += [inst('guitar', 'lead', articulation=a) for a in ('open', 'mute')]
    instruments += [inst('texture', 'texture', kind=k, notes=[60, 64, 67], density=40) for k in ('cloud', 'insects')]
    instruments += [inst('fx', 'fx', kind=k) for k in ('subdrop', 'reverse', 'shepard', 'scratch')]
    instruments += [inst('lead', 'lead', wave='square', lfo_shape='sh', lfo_rate=3, lfo2_rate=0.5, lfo2_pitch=20, lfo2_pan=0.3, pwm=0.2),
                    inst('bass', 'bass', mode='acid', lfo_shape='tri', lfo_rate=2, lfo_depth=0.5)]
    instruments.append({**inst('lead', 'lead', wave='saw'), 'insert': {'drive': 1.2, 'highpass': 120, 'lowpass': 4200, 'scoop': 0.5, 'presence': 0.4}})
    value = manifest('second-score-v1', instruments, {'tension': {'t': [0, 1.2, 2.5], 'v': [0.2, 0.6, 1]}})
    value['master'].update({'soft_clip': 0.3, 'drum_clip': 0.8, 'tape': 0.5})
    return value


def layers():
    """Only parameters that leave older manifests untouched, so v1.json and v2.json keep their samples."""
    instruments = [
        {**inst('pad', 'harmony', wave='wt', morph=0.5, morph_env=1.2, morph_lfo=0.6, lfo_rate=0.8), 'id': 'pad-wt'},
        inst('pad', 'harmony', wave='saw', layer_wave='square', layer_semi=12, layer_mix=0.35, drift=8),
        inst('pad', 'harmony', wave='tri', layer_wave='sine', drift=12),
        inst('lead', 'lead', wave='saw', unison=3, unison_cents=14, spread=0.7, layer_wave='sine', layer_semi=-12, drift=6),
        inst('lead', 'lead', wave='square', unison=5, unison_cents=20, spread=1),
        inst('lead', 'lead', wave='pulse', unison=2, layer_wave='tri', layer_mix=0.2),
        inst('lead', 'lead', wave='tri', layer_wave='saw', drift=10),
    ]
    instruments += [inst('bass', 'bass', mode=m, top=0.5, top_hz=650, top_drive=0.8) for m in ('round', 'sub', '808', 'reese')]
    instruments += [{**inst('drum', 'drums', kind='kick'), 'pump_source': True},
                    inst('drum', 'drums', kind='jingle'), inst('drum', 'drums', kind='jingle', decay=1.6, tune=1.1)]
    value = manifest('second-score-v1', instruments, {
        'engine_revision': 2,
        'space_duck': 0.5,
        'stem_fx': {
            'drums': {'gain_db': -1.5, 'bell_db': -2, 'bell_hz': 380, 'high_shelf_db': 1.5, 'high_shelf_hz': 9000,
                      'drive': 0.4, 'drive_mix': 0.3},
            'bass': {'mono_below': 150, 'bell_db': -1.5, 'bell_hz': 260, 'drive': 0.5, 'drive_mix': 0.2},
            'harmony': {'gain_db': 2, 'highpass': 140, 'bell_db': -2.5, 'bell_hz': 320, 'high_shelf_db': 2,
                        'high_shelf_hz': 7000, 'width': 1.2},
            'lead': {'gain_db': 1, 'bell_db': 1.8, 'bell_hz': 2800, 'bell_q': 1.2},
            'space': {'highpass': 220, 'bell_db': -2, 'bell_hz': 500, 'low_shelf_db': -1, 'low_shelf_hz': 120},
        },
    })
    value['automation'].append({'inst': 0, 'param': 'morph', 't': [0, 1.2, 2.5], 'v': [0, 1.5, 0.5]})
    # The kick, the last instrument but two, plays on every beat so the returns duck.
    kick = len(instruments) - 3
    value['events'] += [[round(0.5 * beat, 4), 0.2, kick, 36, 0.9, 0] for beat in range(5)]
    return value


def named(item_id, voice, stem, params, sends, gain_db=-6, pan=0):
    return {'id': item_id, 'kind': voice, 'stem': stem, 'gain_db': gain_db, 'pan': pan, 'params': params, 'sends': sends}


def writer_mix():
    """The buses, echo, master and stem chains the writer sends from its revision 3 on."""
    return {
        'delay_segments': [[0, 0.375, 0.375, 0.36, 4200]],
        'pump_release': 0.225,
        'buses': {'room': {'rt60': 0.8, 'size': 0.5, 'damp': 6500},
                  'hall': {'rt60': 2.6, 'size': 1, 'damp': 5200, 'predelay': 0.022},
                  'space': {'rt60': 6.5, 'size': 1.6, 'damp': 4200, 'predelay': 0.045}},
        'master': {'gain_db': -8, 'glue_threshold_db': -22, 'glue_ratio': 1.8, 'ceiling_db': -1, 'low_shelf_db': 0,
                   'high_shelf_db': 1.5, 'soft_clip': 0.25, 'tape': 0.15, 'drum_clip': 1},
        'space_duck': 0.22,
        'stem_fx': {
            'drums': {'highpass': 28, 'low_shelf_db': -1, 'low_shelf_hz': 60, 'bell_db': -2, 'bell_hz': 380, 'bell_q': 1,
                      'high_shelf_db': 1.5, 'high_shelf_hz': 9000, 'drive': 0.6, 'drive_mix': 0.22, 'gain_db': -1.5},
            'bass': {'highpass': 30, 'mono_below': 150, 'bell_db': -1.5, 'bell_hz': 260, 'drive': 0.5, 'drive_mix': 0.18},
            'harmony': {'highpass': 140, 'bell_db': -2.5, 'bell_hz': 320, 'bell_q': 0.8, 'high_shelf_db': 2,
                        'high_shelf_hz': 7000, 'width': 1.2, 'gain_db': 2},
            'lead': {'highpass': 170, 'bell_db': 1.8, 'bell_hz': 2800, 'bell_q': 0.7, 'high_shelf_db': 1,
                     'high_shelf_hz': 9000, 'gain_db': 1},
            'texture': {'highpass': 180, 'width': 1.25, 'gain_db': 2},
            'space': {'highpass': 220, 'bell_db': -2, 'bell_hz': 500, 'width': 1.15},
            'fx': {'highpass': 35},
        },
    }


def writer_manifest(seed, revision, instruments, events, automation):
    return {'schema': 'second-score-v1', 'sample_rate': 48000, 'duration': 3, 'seed': seed, 'revision': revision,
            'instruments': instruments, 'events': sorted(events), 'automation': automation, **writer_mix()}


def sections():
    """Revision 3 of the writer: layers on the usual recipes, stem chains, breathing returns, section lanes."""
    pad = {'wave': 'saw', 'unison': 4, 'detune': 12, 'env_amount': 2.3, 'attack': 0.22, 'f_attack': 0.6, 'f_decay': 2.2,
           'f_sustain': 0.55, 'decay': 1.5, 'sustain': 0.85, 'release': 0.6, 'lfo_rate': 0.09, 'lfo_depth': 0.18,
           'width': 0.9, 'resonance': 0.1}
    instruments = [
        {**named('pad', 'pad', 'harmony', {**pad, 'wave': 'wt', 'cutoff': 910, 'morph': 1.6, 'morph_env': 0.8, 'morph_lfo': 0.35,
                                            'drift': 6, 'layer_wave': 'square', 'layer_semi': 12, 'layer_mix': 0.12},
                 {'hall': 0.3}, gain_db=-7), 'insert': {'chorus': 0.25, 'highpass': 120}, 'pump': 0.4, 'duck': 0.7},
        named('pad-tri', 'pad', 'harmony', {**pad, 'wave': 'tri', 'cutoff': 650, 'drift': 7, 'layer_wave': 'sine',
                                             'layer_semi': -12, 'layer_mix': 0.25}, {'hall': 0.6}, gain_db=-8),
        named('lead', 'lead', 'lead', {'wave': 'pulse', 'cutoff': 2600, 'resonance': 0.18, 'env_amount': 0.8, 'vibrato': 0.14,
                                       'attack': 0.01, 'release': 0.18, 'unison': 3, 'unison_cents': 11, 'spread': 0.55,
                                       'drift': 3, 'layer_wave': 'sine', 'layer_semi': -12, 'layer_mix': 0.2},
              {'hall': 0.3, 'delay': 0.25}),
        named('pluck', 'lead', 'lead', {'wave': 'saw', 'cutoff': 1300, 'resonance': 0.35, 'env_amount': 2.6, 'f_decay': 0.13,
                                        'attack': 0.002, 'decay': 0.25, 'sustain': 0.18, 'release': 0.22, 'vibrato': 0,
                                        'drive': 0.15, 'unison': 2, 'unison_cents': 9, 'spread': 0.6},
              {'delay': 0.28, 'hall': 0.3}, gain_db=-4),
        named('stab', 'pad', 'harmony', {'wave': 'square', 'unison': 2, 'detune': 10, 'cutoff': 1400, 'env_amount': 2.2,
                                         'f_attack': 0.002, 'f_decay': 0.16, 'f_sustain': 0.1, 'attack': 0.002, 'decay': 0.18,
                                         'sustain': 0.12, 'release': 0.2, 'lfo_depth': 0, 'resonance': 0.3, 'drift': 3,
                                         'layer_wave': 'square', 'layer_semi': 12, 'layer_mix': 0.12},
              {'room': 0.2, 'delay': 0.22, 'hall': 0.15}, gain_db=-5),
        named('choir', 'pad', 'harmony', {'wave': 'saw', 'unison': 5, 'detune': 9, 'cutoff': 2600, 'attack': 0.25, 'release': 0.6,
                                          'vowel': 'a', 'vowel_mix': 0.85, 'vibrato': 0.1, 'lfo_depth': 0.12, 'drift': 9},
              {'hall': 0.4, 'space': 0.3}, gain_db=-12),
        named('strings', 'strings', 'harmony', {'spiccato': 0, 'attack': 0.4, 'brightness': 0.55, 'vibrato': 0.09, 'release': 0.7},
              {'hall': 0.45, 'space': 0.15}, gain_db=-7),
        {**named('kick', 'drum', 'drums', {'kind': 'kick'}, {'room': 0.1}), 'pump_source': True},
        named('hat', 'drum', 'drums', {'kind': 'hat'}, {'room': 0.15}, gain_db=-12),
    ]
    instruments += [named('bass-%s' % mode, 'bass', 'bass', {'mode': mode, 'cutoff': 320, **top}, {}, gain_db=-8)
                    for mode, top in (('sub', {'top': 0.32, 'top_hz': 560}), ('808', {'top': 0.4, 'top_hz': 720, 'top_drive': 0.9}),
                                      ('round', {'top': 0.18, 'top_hz': 820}), ('reese', {'top': 0.12, 'top_hz': 900}))]
    events = []
    for index, item in enumerate(instruments):
        if item['stem'] == 'drums':
            continue
        low = item['stem'] == 'bass'
        for step in range(3):
            events.append([round(0.05 * index + 0.8 * step, 4), 0.35 if low else 0.6, index,
                           (36 if low else 48) + (index * 7 + step * 5) % 24, round(0.7 + 0.1 * step, 4), ((index % 5) - 2) * 0.2])
    kick, hat = 7, 8
    events += [[0.5 * beat, 0.2, kick, 36, 0.9, 0] for beat in range(6)]
    events += [[0.5 * beat + 0.25, 0.08, hat, 42, 0.6, 0.1] for beat in range(6)]

    def lane(f):
        """An intro, then a section at 1.5 s, ramping over the last beat before it."""
        return {'t': [0, 1, 1.5, 3], 'v': [round(f(0.4), 4), round(f(0.4), 4), round(f(0.9), 4), round(f(0.9), 4)]}
    automation = []
    for index, item in enumerate(instruments):
        if item['stem'] in ('harmony', 'lead') and item['kind'] in ('pad', 'lead', 'strings'):
            automation.append({'inst': index, 'param': 'cutoff', **lane(lambda e: 0.7 + 0.45 * e)})
            if item['sends'].get('hall', 0) > 0:
                automation.append({'inst': index, 'param': 'send:hall', **lane(lambda e: 1.35 - 0.5 * e)})
        if item['params'].get('wave') == 'wt':
            automation.append({'inst': index, 'param': 'morph', **lane(lambda e: -0.7 + 1.3 * e)})
    return writer_manifest(11, 3, instruments, events, automation)


def performance():
    """Revision 4 of the writer: horn players, the lead palette, grace notes and performance lanes."""
    horn = {'model': 'horn'}
    instruments = [
        named('tuba-low', 'brass', 'bass', {**horn, 'players': 1, 'body_hz': 170, 'body_mix': 0.55, 'brightness': 0.95, 'attack': 0.05,
                                            'release': 0.16, 'vibrato': 0.025, 'vibrato_delay': 0.55, 'air': 0.45, 'sub': 0.6, 'swell': 0.25}, {}),
        named('tuba', 'brass', 'bass', {**horn, 'players': 1, 'body_hz': 230, 'body_mix': 0.5, 'brightness': 0.8, 'attack': 0.045,
                                        'release': 0.14, 'vibrato': 0.03, 'vibrato_delay': 0.5, 'air': 0.5, 'sub': 0.35, 'swell': 0.2}, {}),
        named('baritone', 'brass', 'bass', {**horn, 'players': 2, 'body_hz': 430, 'body_mix': 0.5, 'brightness': 0.85, 'attack': 0.035,
                                            'release': 0.2, 'vibrato': 0.04, 'vibrato_delay': 0.5, 'air': 0.35, 'swell': 0.35, 'detune': 6,
                                            'spread': 0.3}, {'room': 0.15, 'hall': 0.12}),
        named('trumpet', 'brass', 'lead', {**horn, 'players': 2, 'body_hz': 1250, 'body_mix': 0.45, 'brightness': 1.15, 'attack': 0.022,
                                           'release': 0.22, 'vibrato': 0.15, 'vibrato_rate': 5.5, 'vibrato_delay': 0.26, 'air': 0.3,
                                           'swell': 0.5, 'detune': 7, 'spread': 0.45}, {'room': 0.18, 'hall': 0.34, 'space': 0.1}),
        named('reeds', 'brass', 'lead', {**horn, 'players': 3, 'body_hz': 900, 'body_mix': 0.35, 'brightness': 0.85, 'attack': 0.035,
                                         'release': 0.09, 'scoop': 0, 'chiff': 0.6, 'vibrato': 0, 'air': 0.14, 'swell': 0.55, 'detune': 11,
                                         'spread': 0.35}, {'room': 0.2, 'delay': 0.34, 'hall': 0.14}),
        named('trombones', 'brass', 'harmony', {**horn, 'players': 3, 'body_hz': 520, 'body_mix': 0.5, 'brightness': 0.9, 'attack': 0.03,
                                                'release': 0.25, 'vibrato': 0.05, 'vibrato_delay': 0.5, 'air': 0.35, 'swell': 0.4, 'detune': 9,
                                                'spread': 0.8}, {'room': 0.2, 'hall': 0.32}),
        named('horn-stab', 'brass', 'harmony', {**horn, 'players': 4, 'body_hz': 520, 'attack': 0.018, 'release': 0.16, 'swell': 0},
              {'room': 0.22, 'hall': 0.2}),
        named('brass', 'brass', 'harmony', {'brightness': 0.6}, {'room': 0.2, 'hall': 0.25}),
        named('lead', 'modal', 'lead', {'material': 'marimba', 'decay': 1.2, 'brightness': 0.6, 'strike': 0.35},
              {'room': 0.2, 'hall': 0.25, 'delay': 0.14}),
        named('vibes', 'modal', 'lead', {'material': 'vibes', 'decay': 2.8, 'brightness': 0.55, 'strike': 0.2},
              {'hall': 0.4, 'space': 0.2, 'delay': 0.18}),
        named('kalimba', 'modal', 'lead', {'material': 'kalimba', 'decay': 1.5, 'brightness': 0.65, 'strike': 0.4},
              {'room': 0.15, 'hall': 0.3, 'delay': 0.22}),
        named('steel', 'modal', 'lead', {'material': 'steel', 'decay': 1.7, 'brightness': 0.7, 'strike': 0.3},
              {'room': 0.2, 'hall': 0.3, 'delay': 0.16}),
        named('harp', 'pluck', 'lead', {'brightness': 0.6, 'decay': 1.6, 'body': 0.3, 'body_hz': 240, 'lowpass': 6500},
              {'room': 0.18, 'hall': 0.3, 'delay': 0.2}),
        named('hollow', 'lead', 'lead', {'wave': 'square', 'cutoff': 1900, 'resonance': 0.1, 'env_amount': 0.6, 'f_decay': 0.35, 'vibrato': 0.16,
                                         'vibrato_delay': 0.22, 'attack': 0.02, 'release': 0.2}, {'hall': 0.3, 'delay': 0.22}),
        named('theremin', 'lead', 'lead', {'wave': 'sine', 'vibrato': 0.3, 'vibrato_rate': 5.8, 'vibrato_delay': 0.12, 'attack': 0.06, 'decay': 0.3,
                                           'sustain': 0.9, 'release': 0.35}, {'hall': 0.45, 'space': 0.15, 'delay': 0.25}),
        named('organ', 'pad', 'lead', {'wave': 'square', 'unison': 3, 'detune': 4, 'cutoff': 3000, 'env_amount': 0.2, 'attack': 0.015, 'decay': 0.4,
                                       'sustain': 0.95, 'release': 0.2, 'lfo_depth': 0, 'lfo2_rate': 5.8, 'lfo2_pitch': 7, 'lfo2_pan': 0.3, 'pwm': 0.12,
                                       'width': 0.8, 'resonance': 0.05, 'sub': 0.2, 'layer_wave': 'sine', 'layer_semi': -12, 'layer_mix': 0.22},
              {'room': 0.2, 'hall': 0.3}),
        named('acid', 'lead', 'lead', {'wave': 'saw', 'cutoff': 700, 'resonance': 0.72, 'env_amount': 2.6, 'f_decay': 0.16, 'drive': 0.5, 'vibrato': 0,
                                       'attack': 0.004, 'release': 0.12}, {'delay': 0.3, 'room': 0.1}),
        named('voice', 'pad', 'lead', {'wave': 'saw', 'unison': 2, 'detune': 8, 'cutoff': 3000, 'attack': 0.03, 'decay': 0.2, 'sustain': 0.7,
                                       'release': 0.22, 'vowel': 'a', 'vowel_mix': 0.9, 'vibrato': 0.2, 'lfo_depth': 0, 'drift': 9},
              {'hall': 0.35, 'delay': 0.2}),
        named('rhodes', 'keys', 'lead', {'index': 1.7, 'tine': 0.4, 'decay': 2.6, 'tremolo': 0.16, 'drive': 0.22},
              {'room': 0.2, 'hall': 0.2, 'delay': 0.1}),
        named('chip', 'lead', 'lead', {'wave': 'chip', 'duty': 0.25, 'vibrato': 0.2, 'vibrato_rate': 5.6, 'vibrato_delay': 0.2, 'attack': 0.006,
                                       'decay': 0.3, 'sustain': 0.75, 'release': 0.12}, {'delay': 0.32, 'hall': 0.26, 'space': 0.1}),
        named('accordion', 'pad', 'lead', {'wave': 'square', 'unison': 3, 'detune': 16, 'cutoff': 2400, 'env_amount': 0.5, 'f_attack': 0.02,
                                           'f_decay': 0.3, 'f_sustain': 0.7, 'attack': 0.025, 'decay': 0.3, 'sustain': 0.9, 'release': 0.12,
                                           'lfo_depth': 0, 'lfo2_rate': 5.6, 'lfo2_pitch': 4, 'lfo2_pan': 0.08, 'width': 0.5, 'resonance': 0.12,
                                           'drive': 0.15, 'layer_wave': 'saw', 'layer_semi': 12, 'layer_mix': 0.14, 'vibrato': 0.05},
              {'room': 0.2, 'delay': 0.38}),
        named('pad', 'pad', 'harmony', {'wave': 'saw', 'unison': 4, 'detune': 12, 'cutoff': 910, 'env_amount': 2.3, 'attack': 0.22, 'release': 0.6,
                                        'drift': 6, 'layer_wave': 'square', 'layer_semi': 12, 'layer_mix': 0.14}, {'hall': 0.3}, gain_db=-8),
        named('strings', 'strings', 'harmony', {'spiccato': 0, 'attack': 0.4, 'brightness': 0.55, 'vibrato': 0.09, 'release': 0.7},
              {'hall': 0.45, 'space': 0.15}, gain_db=-8),
        named('tambora', 'drum', 'drums', {'kind': 'tambora'}, {'room': 0.15}, gain_db=-9),
    ]
    events = []
    for index, item in enumerate(instruments):
        if item['stem'] == 'drums':
            continue
        low = item['stem'] == 'bass'
        pan = ((index % 5) - 2) * 0.2
        for step in range(2):
            start = round(0.06 * (index % 20) + 1.2 * step, 4)
            note = (36 if low else 55) + (index * 5 + step * 7) % 12
            # Phrasing: the second note leans in and is held; on the beat it gets a grace note a step below.
            velocity = round(0.8 * (0.94 + 0.08 * step), 4)
            if step and not low:
                events.append([round(start - 0.06, 4), 0.06, index, note - 2, round(velocity * 0.7, 4), pan])
            events.append([start, 0.9 if step else 0.4, index, note, velocity, pan])
    tambora = len(instruments) - 1
    events += [[0.375 * k, 0.15, tambora, 50, 0.8 if k % 2 else 0.95, 0] for k in range(8)]
    grid = [0, 0.5, 1, 1.5, 2, 2.5, 3]
    automation = []
    for index, item in enumerate(instruments):
        # Filters drift around the section lanes; pads and strings swell on their own.
        if item['stem'] in ('harmony', 'lead') and item['kind'] in ('pad', 'lead', 'strings', 'brass'):
            depth = 0.16 if item['kind'] in ('pad', 'strings') else 0.1 if item['kind'] == 'lead' else 0.12
            automation.append({'inst': index, 'param': 'cutoff', 't': grid,
                               'v': [round((0.88 if t < 1.5 else 1.105) * (1 + depth * ((index * 3 + k * 5) % 7 - 3) / 3), 4)
                                     for k, t in enumerate(grid)]})
        if item['stem'] == 'harmony' and item['kind'] in ('pad', 'strings'):
            automation.append({'inst': index, 'param': 'gain', 't': grid,
                               'v': [round(1 + 0.1 * ((index + k * 3) % 5 - 2) / 2, 4) for k in range(len(grid))]})
    # The lead's echo opens on a phrase ending and closes a beat after it.
    lead = [item['id'] for item in instruments].index('lead')
    automation.append({'inst': lead, 'param': 'send:delay', 't': [0, 1.18, 1.22, 2.1, 2.6], 'v': [1, 1, 2.2, 2.2, 1]})
    return writer_manifest(13, 4, instruments, events, automation)


def files():
    return {name: json.dumps(value, indent=1, sort_keys=True) + '\n'
            for name, value in (('v1.json', first_engine()), ('v2.json', second_engine()), ('v2-layers.json', layers()),
                                ('v2-sections.json', sections()), ('v2-performance.json', performance()))}


def main():
    written = files()
    if sys.argv[1:] == ['--check']:
        stale = [name for name, text in written.items() if not (OUT / name).is_file() or (OUT / name).read_text(encoding='utf-8') != text]
        if stale:
            print('out of date: %s. Run python3 -I scripts/score-fixtures.py' % ', '.join(stale), file=sys.stderr)
            return 1
        return 0
    if sys.argv[1:]:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.mkdir(parents=True, exist_ok=True)
    for name, text in written.items():
        (OUT / name).write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
