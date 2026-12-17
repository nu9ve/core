#!/usr/bin/env python3
"""Reference for nu9ve-sound-v1 §2, §3, §6 and §7: what a component signal plays, which voice a skin has, how the
settings are read and when the app stays quiet. It writes data/sound-examples-v1.json; Nu9veSound (Swift) must give
the same answers.

    python3 -I scripts/sound-examples.py           write the file
    python3 -I scripts/sound-examples.py --check   fail if the file is not what this script writes
"""

import json
import pathlib
import sys

OUT = pathlib.Path(__file__).resolve().parent.parent / 'data' / 'sound-examples-v1.json'

# §2: signal → (gesture, category, level). `level` scales the gesture: «select» is a lighter press.
SIGNALS = {
    'hover': ('hover', 'interface', 1.0),
    'press': ('select', 'interface', 1.0),
    'select': ('select', 'interface', 0.7),
    'step': ('nav', 'interface', 1.0),
    'tab': ('tab', 'interface', 1.0),
    'toggleOn': ('toggleOn', 'interface', 1.0),
    'toggleOff': ('toggleOff', 'interface', 1.0),
    'focus': ('focus', 'interface', 1.0),
    'expand': ('expand', 'interface', 1.0),
    'collapse': ('collapse', 'interface', 1.0),
    'popupOpen': ('popupOpen', 'interface', 1.0),
    'popupClose': ('popupClose', 'interface', 1.0),
    'link': ('enter', 'interface', 1.0),
    'brand': ('discovery', 'interface', 1.0),
    'spaceEntered': ('shift', 'interface', 1.0),
    'worldEntered': ('portal', 'interface', 1.0),
    'windowOpen': ('open', 'interface', 1.0),
    'windowZoom': ('expand', 'interface', 1.0),
    'windowRestore': ('collapse', 'interface', 1.0),
    'windowMinimize': ('collapse', 'interface', 1.0),
    'windowClose': ('close', 'interface', 1.0),
    'fullScreenEnter': ('enter', 'interface', 1.0),
    'fullScreenExit': ('back', 'interface', 1.0),
    'formSend': ('send', 'interface', 1.0),
    'formSignedIn': ('discovery', 'interface', 1.0),
    'formFailed': ('error', 'interface', 1.0),
    'formBlocked': ('warning', 'interface', 1.0),
    'undo': ('undo', 'interface', 1.0),
    'drop': ('drop', 'interface', 1.0),
    'jobSucceeded': ('success', 'alerts', 1.0),
    'jobFailed': ('error', 'alerts', 1.0),
    'attention': ('warning', 'alerts', 1.0),
    'arrived': ('discovery', 'alerts', 1.0),
    'milestone': ('achievement', 'alerts', 1.0),
    'startup': ('startup', 'alerts', 1.0),
}

# What still sounds with the app in the background (§6): the end of a long job.
BACKGROUND = {'jobSucceeded', 'jobFailed'}

# §3: skin → theme of the engine, light and dark. A skin without a voice is quiet until it gets one.
SKINS = {
    'glass': ('light', 'dark'),
    'classicMac': ('pixel', 'pixel'),
    'win9x': ('win99', 'win99'),
    'terminal': ('matrix', 'matrix'),
    'gothic': ('sangre', 'sangre'),
    'y2k': ('y2k', 'y2k'),
    'chrome': ('y2k', 'y2k'),
    'pixel': ('pixel', 'pixel'),
}

POLICIES = ('keep_playing', 'quiet_interface', 'quiet_all')
CATEGORIES = ('interface', 'alerts', 'notifications')
DEFAULTS = {'enabled': True, 'volume': 0.6, 'haptics': True,
            'mix': {'interface': 1.0, 'alerts': 1.0, 'notifications': 1.0}, 'while_recording': 'keep_playing',
            'quiet_while_playing': False}
CATEGORY_NAME_MAX = 32


def number(v):
    return isinstance(v, (int, float)) and not isinstance(v, bool) and v == v and abs(v) != float('inf')


def unit(v, default):
    return min(max(float(v), 0.0), 1.0) if number(v) else default


def category_ok(name):
    return (isinstance(name, str) and 0 < len(name) <= CATEGORY_NAME_MAX
            and all('a' <= c <= 'z' or '0' <= c <= '9' or c == '_' for c in name) and 'a' <= name[0] <= 'z')


def read_settings(text):
    """§7: the `sound` object of the Appearance record, read field by field. Whatever is missing or wrong takes its
    default; volumes are clamped to 0…1; a mix key that is not a category name is left out."""
    try:
        doc = json.loads(text)
    except ValueError:
        doc = None
    doc = doc if isinstance(doc, dict) else {}
    out = json.loads(json.dumps(DEFAULTS))
    if isinstance(doc.get('enabled'), bool):
        out['enabled'] = doc['enabled']
    out['volume'] = unit(doc.get('volume'), DEFAULTS['volume'])
    if isinstance(doc.get('haptics'), bool):
        out['haptics'] = doc['haptics']
    mix = doc.get('mix')
    if isinstance(mix, dict):
        for name, value in mix.items():
            if category_ok(name) and number(value):
                out['mix'][name] = unit(value, 1.0)
    if doc.get('while_recording') in POLICIES:
        out['while_recording'] = doc['while_recording']
    if isinstance(doc.get('quiet_while_playing'), bool):
        out['quiet_while_playing'] = doc['quiet_while_playing']
    return out


def decide(signal, settings, context):
    """§6 and §7: the gain a signal plays at, or why it is quiet. `signal` is a §2 signal or 'notification' (the
    theme sound of a system notice). `context`: active, system_effects, recording, playback, screen_reader."""
    if not settings['enabled']:
        return {'plays': False, 'reason': 'off'}
    if signal == 'notification':
        category, level, gesture = 'notifications', 1.0, None
    else:
        gesture, category, level = SIGNALS[signal]
    policy = settings['while_recording']
    if context['recording'] and (policy == 'quiet_all' or (policy == 'quiet_interface' and category == 'interface')):
        return {'plays': False, 'reason': 'recording'}
    if category != 'notifications':
        if not context['system_effects']:
            return {'plays': False, 'reason': 'system'}
        if context['playback'] and settings['quiet_while_playing']:
            return {'plays': False, 'reason': 'playback'}
        if not context['active'] and signal not in BACKGROUND:
            return {'plays': False, 'reason': 'background'}
        if context['screen_reader'] and gesture == 'hover':
            return {'plays': False, 'reason': 'screen_reader'}
    gain = settings['volume'] * settings['mix'].get(category, 1.0) * level
    if gain <= 0:
        return {'plays': False, 'reason': 'muted'}
    return {'plays': True, 'gain': gain}


CALM = {'active': True, 'system_effects': True, 'recording': False, 'playback': False, 'screen_reader': False}


def with_(base, **change):
    d = dict(base)
    d.update(change)
    return d


def build():
    signals = [{'signal': s, 'gesture': g, 'category': c, 'level': lv} for s, (g, c, lv) in SIGNALS.items()]
    skins = []
    for skin in ['glass', 'classicMac', 'win9x', 'terminal', 'gothic', 'y2k', 'chrome', 'pixel', 'dither', 'minimal']:
        for dark in (False, True):
            voice = SKINS.get(skin)
            skins.append({'skin': skin, 'dark': dark, 'theme': voice[1 if dark else 0] if voice else None})

    settings_cases = []
    for name, text in [
        ('nothing saved', '{}'),
        ('not JSON', '{"enabled":'),
        ('silenced', '{"enabled":false}'),
        ('a volume out of range is clamped', '{"volume":1.4}'),
        ('a volume that is not a number', '{"volume":"alto"}'),
        ('the mix with a category of the app', '{"mix":{"interface":0.5,"music":0.3}}'),
        ('a mix key that is not a name is left out', '{"mix":{"Música":0.3,"alerts":-1}}'),
        ('quiet while recording', '{"while_recording":"quiet_all"}'),
        ('an unknown policy', '{"while_recording":"sometimes"}'),
        ('everything', '{"enabled":true,"volume":0.8,"haptics":false,'
                       '"mix":{"interface":0.4,"alerts":0.9,"notifications":0},"while_recording":"quiet_interface",'
                       '"quiet_while_playing":true}'),
        ('quiet while the app plays', '{"quiet_while_playing":true}'),
        ('a playback option that is not a boolean', '{"quiet_while_playing":"yes"}'),
    ]:
        settings_cases.append({'name': name, 'text': text, 'settings': read_settings(text)})
    assert settings_cases[0]['settings'] == DEFAULTS
    assert settings_cases[6]['settings']['mix'] == {'interface': 1.0, 'alerts': 0.0, 'notifications': 1.0}

    on = DEFAULTS
    keep = on
    quiet_all = read_settings('{"while_recording":"quiet_all"}')
    quiet_playing = read_settings('{"quiet_while_playing":true}')
    interface_only = read_settings('{"while_recording":"quiet_interface"}')
    mixed = read_settings('{"volume":0.8,"mix":{"interface":0.5,"alerts":0.25,"notifications":0}}')
    decisions = []
    for name, signal, settings, context in [
        ('a press at the default volume', 'press', on, CALM),
        ('a select is lighter than a press', 'select', on, CALM),
        ('silenced', 'press', read_settings('{"enabled":false}'), CALM),
        ('while recording, it sounds by default', 'press', on, with_(CALM, recording=True)),
        ('while recording, a notification sounds by default', 'notification', on, with_(CALM, recording=True)),
        ('while recording, quiet all', 'press', quiet_all, with_(CALM, recording=True)),
        ('while recording, quiet all quiets a job result too', 'jobSucceeded', quiet_all, with_(CALM, recording=True)),
        ('while recording, quiet all quiets a notification', 'notification', quiet_all, with_(CALM, recording=True)),
        ('while recording, only the interface is quiet', 'press', interface_only, with_(CALM, recording=True)),
        ('while recording, a result still sounds', 'jobFailed', interface_only, with_(CALM, recording=True)),
        ('while recording, a notification still sounds', 'notification', interface_only, with_(CALM, recording=True)),
        ('the system turned interface effects off', 'press', keep, with_(CALM, system_effects=False)),
        ('a notification does not ask the interface setting', 'notification', on, with_(CALM, system_effects=False)),
        ('the app plays its own audio: it sounds by default', 'tab', on, with_(CALM, playback=True)),
        ('the app plays its own audio, quiet by choice', 'tab', quiet_playing, with_(CALM, playback=True)),
        ('quiet by choice, a result is quiet too', 'jobSucceeded', quiet_playing, with_(CALM, playback=True)),
        ('quiet by choice, a notification still sounds', 'notification', quiet_playing, with_(CALM, playback=True)),
        ('quiet by choice, nothing plays: it sounds', 'tab', quiet_playing, CALM),
        ('in the background', 'press', on, with_(CALM, active=False)),
        ('in the background, the end of a job', 'jobSucceeded', on, with_(CALM, active=False)),
        ('in the background, something arrived', 'arrived', on, with_(CALM, active=False)),
        ('VoiceOver: no hover', 'hover', on, with_(CALM, screen_reader=True)),
        ('VoiceOver: a press still sounds', 'press', on, with_(CALM, screen_reader=True)),
        ('the mix lowers the interface', 'press', mixed, CALM),
        ('the mix lowers results', 'jobSucceeded', mixed, CALM),
        ('a category at zero is muted', 'notification', mixed, CALM),
        ('the master at zero is muted', 'press', read_settings('{"volume":0}'), CALM),
    ]:
        decisions.append({'name': name, 'signal': signal, 'settings': settings, 'context': context,
                          'decision': decide(signal, settings, context)})
    by = {d['name']: d['decision'] for d in decisions}
    assert by['a press at the default volume'] == {'plays': True, 'gain': 0.6}
    assert by['while recording, it sounds by default']['plays']
    assert by['the app plays its own audio: it sounds by default']['plays']
    assert by['the app plays its own audio, quiet by choice'] == {'plays': False, 'reason': 'playback'}
    assert by['while recording, a notification still sounds']['plays']
    assert by['in the background, something arrived'] == {'plays': False, 'reason': 'background'}

    document = {
        'contract': 'contracts/nu9ve-sound-v1.md',
        'regenerate': 'python3 -I scripts/sound-examples.py',
        'note': 'signals: §2, each component signal with the gesture it plays, its mix category and its level. '
                'skins: §3, the engine theme of each skin in light and dark (null: no voice yet, quiet). '
                'settings: §7, the `sound` object read field by field. decisions: §6 and §7, the gain a signal '
                'plays at (volume × category × level) or why it is quiet; `notification` is the theme sound of a '
                'system notice.',
        'background': sorted(BACKGROUND),
        'signals': signals,
        'skins': skins,
        'settings': settings_cases,
        'decisions': decisions,
    }
    return json.dumps(document, ensure_ascii=False, indent=1) + '\n'


def main():
    text = build()
    if sys.argv[1:] == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text:
            print('%s is out of date: python3 -I scripts/sound-examples.py' % OUT, file=sys.stderr)
            return 1
        return 0
    OUT.write_text(text, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
