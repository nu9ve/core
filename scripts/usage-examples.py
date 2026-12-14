#!/usr/bin/env python3
"""Writes data/usage-examples-v1.json, the examples of contracts/nu9ve-usage-v1.md.

Entries go as JSON *text*, so each language reads them with its own parser. The functions below are a reference
of the contract: what a valid entry is (§1 and §2), the money rules (§3) and where an entry is kept (§4). Writing
the file runs every example through them, so an example that contradicts the contract is never written. The
money is computed with fractions.Fraction, exact, and rounded once at the end.

    python3 -I scripts/usage-examples.py          rewrite the file
    python3 -I scripts/usage-examples.py --check  fail if the file is not what this script writes
"""

import json
import re
import sys
from decimal import Decimal
from fractions import Fraction
from pathlib import Path

sys.dont_write_bytecode = True
OUT = Path(__file__).resolve().parent.parent / 'data' / 'usage-examples-v1.json'
CONTRACT = 'nu9ve-usage/1'
MAX_BYTES = 4 * 1024

UUID = re.compile(r'[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}')
TASK_KEY = re.compile(r'[a-z0-9][a-z0-9:._-]{0,127}')
TIME = re.compile(r'([0-9]{4})-([0-9]{2})-([0-9]{2})T([0-9]{2}):([0-9]{2}):([0-9]{2})(\.[0-9]{1,9})?Z')
SPACE = re.compile(r'personal|[A-Za-z0-9][A-Za-z0-9_-]{0,127}')
PROFILE = re.compile(r'[a-z0-9][a-z0-9-]{0,31}')
APP = re.compile(r'[a-z][a-z0-9-]{0,31}')
TASK = re.compile(r'[a-z][a-z0-9_.-]{0,63}')
PROVIDER = re.compile(r'[a-z][a-z0-9-]{0,31}')
PROVIDER_CALL = re.compile(r'[\x21-\x7e]{1,128}')
MODEL = re.compile(r'[A-Za-z0-9~][A-Za-z0-9._:/~-]{0,127}')
CODE = re.compile(r'[a-z][a-z0-9_]{0,63}')
PROJECT_KEY = re.compile(r'[a-z0-9-]{1,64}')
CURRENCY = re.compile(r'[A-Z]{3}')
DECIMAL = re.compile(r'-?(0|[1-9][0-9]*)(\.([0-9]+))?')

PURPOSES = ('app.task', 'chat.response', 'summary', 'embedding', 'evaluation', 'agent.tool')
TRIGGERS = ('user', 'schedule', 'agent', 'retry', 'system')
ROUTES = ('byok', 'gateway')
EFFORTS = ('none', 'minimal', 'low', 'medium', 'high', 'xhigh')
FINISHES = ('stop', 'length', 'tool_calls', 'content_filter', 'error')
COST_STATUS = ('unpriced', 'estimated', 'provider_reported', 'invoice_reconciled', 'disputed')
OUTCOMES = ('ok', 'failed', 'cancelled', 'cache_hit')
TOKENS = ('input', 'output', 'reasoning', 'cache_read', 'cache_write')

# §3: the scales.
COST_SCALE = 12      # provider cost and per-token prices
BALANCE_SCALE = 6    # balance, charge and cost in the balance currency; usage quantities
RATE_SCALE = 8       # exchange rate
MAX_SCALE = 18
LIMIT = 10 ** 18     # every value and every result: |v| < 10^18


def load(text):
    def reject(constant):
        raise ValueError('not JSON: ' + constant)
    return json.loads(text, parse_constant=reject)


# ---------------------------------------------------------------------------------------------------- money (§3)

class MoneyError(Exception):
    def __init__(self, code):
        super().__init__(code)
        self.code = code


def parse(text, max_scale=MAX_SCALE):
    """§3.1: a decimal string, exact. Raises bad_decimal or out_of_range."""
    if not isinstance(text, str):
        raise MoneyError('bad_decimal')
    m = DECIMAL.fullmatch(text)
    if not m or len(m.group(3) or '') > max_scale:
        raise MoneyError('bad_decimal')
    value = Fraction(text)
    if value == 0 and text.startswith('-'):
        raise MoneyError('bad_decimal')
    if abs(value) >= LIMIT:
        raise MoneyError('out_of_range')
    return value


def scale_of(text):
    m = DECIMAL.fullmatch(text)
    return len(m.group(3) or '') if m else None


def round_to(value, scale, mode):
    """§3.2: half_away (half away from zero) or ceiling (toward +infinity), to `scale` decimals."""
    unit = 10 ** scale
    scaled = value * unit
    whole = scaled.numerator // scaled.denominator   # floor
    rest = scaled - whole
    if mode == 'ceiling':
        n = whole + (1 if rest > 0 else 0)
    elif mode == 'half_away':
        if value >= 0:
            n = whole + (1 if rest >= Fraction(1, 2) else 0)
        else:
            n = whole + (1 if rest > Fraction(1, 2) else 0)
    else:
        raise ValueError(mode)
    result = Fraction(n, unit)
    if abs(result) >= LIMIT:
        raise MoneyError('out_of_range')
    return result


def fmt(value, scale):
    """A value already at `scale` decimals, written with exactly that many."""
    n = value * 10 ** scale
    assert n.denominator == 1, (value, scale)
    n = n.numerator
    sign = '-' if n < 0 else ''
    digits = str(abs(n)).rjust(scale + 1, '0')
    if scale == 0:
        return sign + digits
    return sign + digits[:-scale] + '.' + digits[-scale:]


def provider_number(number):
    """§3.4: a cost the provider sends as a JSON number: its shortest decimal form, at 12 decimals."""
    if isinstance(number, bool) or not isinstance(number, (int, float)):
        raise MoneyError('bad_decimal')
    value = Fraction(Decimal(repr(float(number))))
    if value < 0:
        raise MoneyError('bad_decimal')
    if value >= LIMIT:
        raise MoneyError('out_of_range')
    return fmt(round_to(value, COST_SCALE, 'half_away'), COST_SCALE)


def money(case):
    """One operation of §3: the result text or the error code."""
    op = case['op']
    try:
        if op == 'provider_number':
            return {'result': provider_number(load(case['a']))}
        a = parse(case['a'])
        if op == 'parse':
            return {'result': fmt(a, scale_of(case['a']))}
        scale, mode = case['scale'], case['round']
        if not 0 <= scale <= MAX_SCALE:
            raise MoneyError('bad_scale')
        if op == 'rescale':
            exact = a
        else:
            b = parse(case['b'])
            if op == 'add':
                exact = a + b
            elif op == 'sub':
                exact = a - b
            elif op == 'mul':
                exact = a * b
            elif op == 'div':
                if b == 0:
                    raise MoneyError('division_by_zero')
                exact = a / b
            else:
                raise ValueError(op)
        return {'result': fmt(round_to(exact, scale, mode), scale)}
    except MoneyError as e:
        return {'error': e.code}


# ---------------------------------------------------------------------------------------------- the entry (§1, §2)

def valid_time(text):
    m = TIME.fullmatch(text) if isinstance(text, str) else None
    if not m:
        return False
    y, mo, d, h, mi, s = (int(m.group(i)) for i in range(1, 7))
    if not (1 <= mo <= 12 and h < 24 and mi < 60 and s < 60 and y >= 1970):
        return False
    leap = y % 4 == 0 and (y % 100 != 0 or y % 400 == 0)
    days = [31, 29 if leap else 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][mo - 1]
    return 1 <= d <= days


def is_int(v, low, high):
    return isinstance(v, int) and not isinstance(v, bool) and low <= v <= high


def text(pattern):
    return lambda v: isinstance(v, str) and pattern.fullmatch(v) is not None


def one_of(options):
    return lambda v: isinstance(v, str) and v in options


def nullable(check):
    return lambda v: v is None or check(v)


def amount(scale):
    def check(v):
        if not isinstance(v, str) or scale_of(v) != scale:
            return False
        try:
            return parse(v) >= 0
        except MoneyError:
            return False
    return check


def tokens(v):
    return (isinstance(v, dict) and sorted(v) == sorted(TOKENS)
            and all(is_int(v[k], 0, 10 ** 12) for k in TOKENS))


def cost(v):
    if not isinstance(v, dict) or sorted(v) != ['amount', 'currency', 'status']:
        return False
    if v['status'] not in COST_STATUS:
        return False
    if v['status'] == 'unpriced':
        return v['amount'] is None and v['currency'] is None
    return amount(COST_SCALE)(v['amount']) and text(CURRENCY)(v['currency'])


def charge(v):
    return (isinstance(v, dict) and sorted(v) == ['amount', 'currency']
            and amount(BALANCE_SCALE)(v['amount']) and text(CURRENCY)(v['currency']))


# §1, in this order. (field, required, check)
FIELDS = (
    ('contract', True, lambda v: v == CONTRACT),
    ('id', True, text(UUID)),
    ('call_id', True, text(UUID)),
    ('task_key', True, text(TASK_KEY)),
    ('attempt', True, lambda v: is_int(v, 1, 1000)),
    ('occurred_at', True, valid_time),
    ('device_id', True, text(UUID)),
    ('space', True, text(SPACE)),
    ('profile_id', True, nullable(text(PROFILE))),
    ('app', True, text(APP)),
    ('task', True, text(TASK)),
    ('purpose', True, one_of(PURPOSES)),
    ('trigger', True, one_of(TRIGGERS)),
    ('parent_call_id', True, nullable(text(UUID))),
    ('route', True, one_of(ROUTES)),
    ('provider', True, text(PROVIDER)),
    ('provider_call_id', True, nullable(text(PROVIDER_CALL))),
    ('model_requested', True, text(MODEL)),
    ('model_actual', True, nullable(text(MODEL))),
    ('reasoning_effort', True, nullable(one_of(EFFORTS))),
    ('generations', True, lambda v: is_int(v, 0, 1000)),
    ('finish', True, nullable(one_of(FINISHES))),
    ('latency_ms', True, lambda v: is_int(v, 0, 86_400_000)),
    ('tokens', True, tokens),
    ('cost', True, cost),
    ('charge', True, nullable(charge)),
    ('outcome', True, one_of(OUTCOMES)),
    ('error', False, nullable(text(CODE))),
    ('corrects', False, nullable(text(UUID))),
    ('project_key', False, text(PROJECT_KEY)),
)
KNOWN = {f for f, _, _ in FIELDS}


def entry_problem(raw):
    """§2: None for a valid entry (one line, without its newline), else the first problem."""
    if len(raw.encode('utf-8')) > MAX_BYTES:
        return 'too_large'
    try:
        entry = load(raw)
    except ValueError:
        return 'not_json'
    if not isinstance(entry, dict):
        return 'not_object'
    for key in sorted(entry):
        if key not in KNOWN:
            return 'unknown_field:' + key
    for field, required, check in FIELDS:
        if field not in entry:
            if required:
                return 'missing_field:' + field
            continue
        if not check(entry[field]):
            return 'bad_field:' + field
    if entry['route'] == 'byok' and entry['charge'] is not None:
        return 'charge_on_byok'
    if entry['outcome'] == 'cache_hit' and (
            entry['generations'] != 0 or entry['cost']['status'] == 'unpriced'
            or parse(entry['cost']['amount']) != 0):
        return 'cache_hit_cost'
    failed = entry['outcome'] == 'failed'
    if failed != (entry.get('error') is not None):
        return 'failed_without_error' if failed else 'error_without_failure'
    if entry.get('corrects') == entry['id']:
        return 'corrects_itself'
    return None


def ledger_path(folder, occurred_at):
    """§4: where an entry goes, under the usage folder: <folder>/<YYYY-MM>.jsonl, by its occurred_at in UTC."""
    if not valid_time(occurred_at):
        return None
    if not re.fullmatch(r'[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}(-[a-z][a-z0-9-]{0,31})?',
                        folder):
        return None
    return '%s/%s.jsonl' % (folder, occurred_at[:7])


def totals(lines):
    """§5: what a reader sums from a folder's lines. Invalid lines are counted and skipped; an entry that a later
    one corrects is not summed; unpriced entries are counted, never summed as zero."""
    entries, invalid = [], 0
    for raw in lines:
        if entry_problem(raw) is None:
            entries.append(load(raw))
        else:
            invalid += 1
    corrected = {e['corrects'] for e in entries if e.get('corrects')}
    out = {'calls': 0, 'invalid_lines': invalid, 'unpriced': 0,
           'tokens': {k: 0 for k in TOKENS}, 'cost': {}}
    sums = {}
    for e in entries:
        if e['id'] in corrected:
            continue
        out['calls'] += 1
        for k in TOKENS:
            out['tokens'][k] += e['tokens'][k]
        if e['cost']['status'] == 'unpriced':
            out['unpriced'] += 1
        else:
            c = e['cost']['currency']
            sums[c] = sums.get(c, Fraction(0)) + parse(e['cost']['amount'])
    out['cost'] = {c: fmt(v, COST_SCALE) for c, v in sorted(sums.items())}
    return out


# ------------------------------------------------------------------------------------------------------ examples

DEVICE = '6f0c2a1e-5b7d-4c3a-9e2f-1a2b3c4d5e6f'


def base(**changes):
    entry = {
        'contract': CONTRACT, 'id': '0b9e5d3c-1f2a-4b6c-8d7e-9f0a1b2c3d4e',
        'call_id': '6c1d8e2f-3a4b-4c5d-9e6f-7a8b9c0d1e2f', 'task_key': 'example-app:review:3f2a9c',
        'attempt': 1, 'occurred_at': '2026-12-08T18:00:03Z', 'device_id': DEVICE, 'space': 'personal',
        'profile_id': 'e64', 'app': 'example-app', 'task': 'semantic_review', 'purpose': 'app.task',
        'trigger': 'user', 'parent_call_id': None, 'route': 'byok', 'provider': 'openrouter',
        'provider_call_id': 'gen-1765216803-AbCdEfGhIjKlMnOp', 'model_requested': 'openai/gpt-5.6-terra',
        'model_actual': 'openai/gpt-5.6-terra', 'reasoning_effort': 'medium', 'generations': 1,
        'finish': 'stop', 'latency_ms': 8412,
        'tokens': {'input': 18234, 'output': 912, 'reasoning': 640, 'cache_read': 12000, 'cache_write': 0},
        'cost': {'status': 'provider_reported', 'amount': '0.041230000000', 'currency': 'USD'},
        'charge': None, 'outcome': 'ok'}
    for k, v in changes.items():
        if v is DROP:
            entry.pop(k, None)
        else:
            entry[k] = v
    return entry


DROP = object()


def line(entry):
    return json.dumps(entry, ensure_ascii=False, separators=(',', ':'))


VALID = [
    ('a call with its reported cost', base()),
    ('a failed call: the provider said no, nothing was priced', base(
        id='1c2d3e4f-5a6b-4c7d-8e9f-0a1b2c3d4e5f', provider_call_id=None, model_actual=None, generations=0,
        finish=None, latency_ms=312, tokens={k: 0 for k in TOKENS},
        cost={'status': 'unpriced', 'amount': None, 'currency': None}, outcome='failed', error='provider_balance')),
    ('a cache hit of the app: zero cost, no generation', base(
        id='2d3e4f5a-6b7c-4d8e-9f0a-1b2c3d4e5f6a', provider_call_id=None, model_actual=None, generations=0,
        finish=None, latency_ms=0, tokens={k: 0 for k in TOKENS},
        cost={'status': 'estimated', 'amount': '0.000000000000', 'currency': 'USD'}, outcome='cache_hit')),
    ('through the gateway, with its charge in the balance currency', base(
        id='3e4f5a6b-7c8d-4e9f-0a1b-2c3d4e5f6a7b', route='gateway', space='team-7f3a',
        charge={'amount': '1.009500', 'currency': 'MXN'})),
    ('a retry of the same task, by the schedule, with no profile and a parent call', base(
        id='4f5a6b7c-8d9e-4f0a-1b2c-3d4e5f6a7b8c', call_id='5a6b7c8d-9e0f-4a1b-2c3d-4e5f6a7b8c9d', attempt=2,
        trigger='retry', profile_id=None, parent_call_id='6c1d8e2f-3a4b-4c5d-9e6f-7a8b9c0d1e2f',
        purpose='summary', reasoning_effort=None, finish='length')),
    ('a correction of the first entry, with the cost from the invoice; local project_key', base(
        id='5b6c7d8e-9f0a-4b1c-2d3e-4f5a6b7c8d9e', corrects='0b9e5d3c-1f2a-4b6c-8d7e-9f0a1b2c3d4e',
        occurred_at='2027-01-03T09:12:00.250Z', project_key='p-2026-12',
        cost={'status': 'invoice_reconciled', 'amount': '0.041300000000', 'currency': 'USD'})),
]

INVALID = [
    ('{"contract":', 'not JSON'),
    ('[1,2]', 'not an object'),
    (line(base(prompt='Resume este video')), 'never the content'),
    (line(base(contract='nu9ve-usage/2')), 'another version'),
    (line(base(id='0B9E5D3C-1F2A-4B6C-8D7E-9F0A1B2C3D4E')), 'uppercase id'),
    (line(base(call_id=DROP)), 'no call_id'),
    (line(base(task_key='Example App: Mi video')), 'a title in the task key'),
    (line(base(attempt=0)), 'attempts start at 1'),
    (line(base(attempt=True)), 'a boolean is not a number'),
    (line(base(occurred_at='2026-02-30T00:00:00Z')), 'no such day'),
    (line(base(occurred_at='2026-12-08T18:00:03-06:00')), 'UTC only'),
    (line(base(space='')), 'empty space'),
    (line(base(app='Example')), 'app names are lowercase'),
    (line(base(purpose='chat')), 'unknown purpose'),
    (line(base(route='direct')), 'unknown route'),
    (line(base(reasoning_effort='max')), 'unknown effort'),
    (line(base(tokens={'input': 1, 'output': 2, 'reasoning': 0, 'cache_read': 0})), 'all five token counts'),
    (line(base(tokens={'input': -1, 'output': 2, 'reasoning': 0, 'cache_read': 0, 'cache_write': 0})),
     'no negative tokens'),
    (line(base(cost={'status': 'provider_reported', 'amount': 0.04123, 'currency': 'USD'})), 'never a float'),
    (line(base(cost={'status': 'provider_reported', 'amount': '0.04123', 'currency': 'USD'})),
     'cost has exactly 12 decimals'),
    (line(base(cost={'status': 'provider_reported', 'amount': '4.123e-2', 'currency': 'USD'})), 'no exponent'),
    (line(base(cost={'status': 'provider_reported', 'amount': '-0.041230000000', 'currency': 'USD'})),
     'cost is never negative'),
    (line(base(cost={'status': 'unpriced', 'amount': '0.000000000000', 'currency': 'USD'})),
     'unpriced is not zero'),
    (line(base(cost={'status': 'provider_reported', 'amount': None, 'currency': None})),
     'a priced cost has its amount'),
    (line(base(charge={'amount': '1.009500', 'currency': 'MXN'})), 'no charge on byok'),
    (line(base(route='gateway', charge={'amount': '1.0095', 'currency': 'MXN'})), 'charge has exactly 6 decimals'),
    (line(base(outcome='cache_hit')), 'a cache hit costs nothing'),
    (line(base(outcome='failed')), 'a failure says why'),
    (line(base(error='provider_timeout')), 'an error on a call that went well'),
    (line(base(corrects='0b9e5d3c-1f2a-4b6c-8d7e-9f0a1b2c3d4e')), 'it cannot correct itself'),
    (line(base(task_key='x' * 2000)), 'too long a task key'),
    ('{"contract":"nu9ve-usage/1","pad":"' + 'x' * MAX_BYTES + '"}', 'over 4 KiB'),
]

MONEY = [
    {'op': 'parse', 'a': '0.041230000000', 'why': 'a cost at 12 decimals'},
    {'op': 'parse', 'a': '17.12345678', 'why': 'an exchange rate at 8'},
    {'op': 'parse', 'a': '-3.5', 'why': 'a negative difference'},
    {'op': 'parse', 'a': '0', 'why': 'zero'},
    {'op': 'parse', 'a': '1e-7', 'why': 'no exponent'},
    {'op': 'parse', 'a': '+1.5', 'why': 'no plus sign'},
    {'op': 'parse', 'a': '01.5', 'why': 'no leading zeros'},
    {'op': 'parse', 'a': '1,5', 'why': 'the point is the separator'},
    {'op': 'parse', 'a': '.5', 'why': 'a digit before the point'},
    {'op': 'parse', 'a': '5.', 'why': 'a digit after the point'},
    {'op': 'parse', 'a': '-0', 'why': 'zero has no sign'},
    {'op': 'parse', 'a': '-0.000', 'why': 'zero has no sign'},
    {'op': 'parse', 'a': '0.1234567890123456789', 'why': 'at most 18 decimals'},
    {'op': 'parse', 'a': '1000000000000000000', 'why': 'below 10^18'},
    {'op': 'parse', 'a': '999999999999999999.999999999999999999', 'why': 'the largest value'},
    {'op': 'rescale', 'a': '0.0000005', 'scale': 6, 'round': 'half_away', 'why': 'a half goes up'},
    {'op': 'rescale', 'a': '-0.0000005', 'scale': 6, 'round': 'half_away', 'why': 'away from zero, also below'},
    {'op': 'rescale', 'a': '0.00000049', 'scale': 6, 'round': 'half_away', 'why': 'below half goes down'},
    {'op': 'rescale', 'a': '2.5', 'scale': 0, 'round': 'half_away', 'why': 'not to even'},
    {'op': 'rescale', 'a': '0.0000001', 'scale': 6, 'round': 'ceiling', 'why': 'any remainder goes up'},
    {'op': 'rescale', 'a': '-0.0000009', 'scale': 6, 'round': 'ceiling', 'why': 'toward +infinity'},
    {'op': 'rescale', 'a': '1.5', 'scale': 12, 'round': 'half_away', 'why': 'more decimals, exact'},
    {'op': 'rescale', 'a': '999999999999999999.9', 'scale': 0, 'round': 'half_away', 'why': 'the result too'},
    {'op': 'rescale', 'a': '1', 'scale': 19, 'round': 'half_away', 'why': 'at most 18 decimals'},
    {'op': 'mul', 'a': '0.041230000000', 'b': '17.12345678', 'scale': 6, 'round': 'half_away',
     'why': 'a cost in USD to MXN at the rate frozen in the call'},
    {'op': 'mul', 'a': '0.000002500000', 'b': '18234', 'scale': 12, 'round': 'half_away',
     'why': 'a price per token times the tokens'},
    {'op': 'mul', 'a': '-0.0000015', 'b': '1', 'scale': 6, 'round': 'half_away', 'why': 'sign kept'},
    {'op': 'mul', 'a': '999999999999.999999999999', 'b': '999999.99999999', 'scale': 6, 'round': 'half_away',
     'why': 'the exact product is wide, the result fits'},
    {'op': 'mul', 'a': '999999999999', 'b': '9999999', 'scale': 6, 'round': 'half_away', 'why': 'out of range'},
    {'op': 'div', 'a': '0.706000', 'b': '0.70', 'scale': 6, 'round': 'ceiling',
     'why': 'charge = ceiling(cost / (1 - margin)), never below the cost'},
    {'op': 'div', 'a': '1', 'b': '3', 'scale': 6, 'round': 'ceiling', 'why': 'a repeating quotient, ceiling'},
    {'op': 'div', 'a': '1', 'b': '3', 'scale': 6, 'round': 'half_away', 'why': 'and half away'},
    {'op': 'div', 'a': '2', 'b': '3', 'scale': 6, 'round': 'half_away', 'why': 'up'},
    {'op': 'div', 'a': '-2', 'b': '3', 'scale': 6, 'round': 'ceiling', 'why': 'ceiling of a negative'},
    {'op': 'div', 'a': '1', 'b': '0', 'scale': 6, 'round': 'ceiling', 'why': 'no division by zero'},
    {'op': 'div', 'a': '0.000000000001', 'b': '0.000000000003', 'scale': 18, 'round': 'half_away',
     'why': 'small over small'},
    {'op': 'add', 'a': '0.041230000000', 'b': '0.000000000001', 'scale': 12, 'round': 'half_away', 'why': 'sum'},
    {'op': 'sub', 'a': '1.000000', 'b': '1.0000005', 'scale': 6, 'round': 'half_away',
     'why': 'a difference, half away from zero'},
    {'op': 'provider_number', 'a': '0.04123', 'why': 'the number the provider sent, at 12 decimals'},
    {'op': 'provider_number', 'a': '1.2345e-7', 'why': 'with an exponent in JSON'},
    {'op': 'provider_number', 'a': '0.0000000000005', 'why': 'half away at the 12th decimal'},
    {'op': 'provider_number', 'a': '0.00000000000049', 'why': 'below half'},
    {'op': 'provider_number', 'a': '0', 'why': 'zero'},
    {'op': 'provider_number', 'a': '3', 'why': 'an integer'},
    {'op': 'provider_number', 'a': '-0.01', 'why': 'never negative'},
    {'op': 'provider_number', 'a': '"0.01"', 'why': 'a number, not a string'},
]

LEDGER = [
    {'folder': DEVICE, 'occurred_at': '2026-12-08T18:00:03Z'},
    {'folder': DEVICE, 'occurred_at': '2026-12-31T23:59:59.999Z'},
    {'folder': DEVICE + '-example-app', 'occurred_at': '2027-01-01T00:00:00Z'},
    {'folder': DEVICE + '-Example', 'occurred_at': '2027-01-01T00:00:00Z'},
    {'folder': '../' + DEVICE, 'occurred_at': '2027-01-01T00:00:00Z'},
    {'folder': DEVICE, 'occurred_at': '2027-01-01T00:00:00+01:00'},
]


def build():
    valid = []
    for why, entry in VALID:
        raw = line(entry)
        assert entry_problem(raw) is None, (why, entry_problem(raw))
        valid.append({'why': why, 'text': raw})
    invalid = []
    for raw, why in INVALID:
        problem = entry_problem(raw)
        assert problem is not None, why
        invalid.append({'why': why, 'text': raw, 'problem': problem})
    money_cases = []
    for case in MONEY:
        out = dict(case)
        out.update(money(case))
        money_cases.append(out)
    ledger = []
    for case in LEDGER:
        out = dict(case)
        out['path'] = ledger_path(case['folder'], case['occurred_at'])
        ledger.append(out)
    lines = [v['text'] for v in valid] + ['{"contract":"nu9ve-usage/1"}']
    doc = {
        'contract': 'contracts/nu9ve-usage-v1.md',
        'regenerate': 'python3 -I scripts/usage-examples.py',
        'note': ('valid and invalid: one line each, as text; problem is the first one of §2. money: result is the '
                 'text, error the code of §3. ledger: path under the usage folder, null when there is none (§4). '
                 'totals: what a reader sums from these lines (§5).'),
        'valid': valid,
        'invalid': invalid,
        'money': money_cases,
        'ledger': ledger,
        'totals': {'lines': lines, 'expected': totals(lines)},
    }
    return json.dumps(doc, ensure_ascii=False, indent=1) + '\n'


def main():
    text_out = build()
    if sys.argv[1:] == ['--check']:
        if not OUT.is_file() or OUT.read_text(encoding='utf-8') != text_out:
            print('%s is out of date: python3 -I scripts/usage-examples.py' % OUT, file=sys.stderr)
            return 1
        return 0
    if sys.argv[1:]:
        print(__doc__.strip(), file=sys.stderr)
        return 2
    OUT.write_text(text_out, encoding='utf-8')
    return 0


if __name__ == '__main__':
    sys.exit(main())
