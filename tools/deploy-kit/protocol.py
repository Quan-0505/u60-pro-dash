"""Project Rust wire limits into the browser adapter without build dependencies."""
from pathlib import Path
import re

CORE = Path(__file__).resolve().parents[2] / 'core-protocol'


def check(write=False):
    limits = (CORE / 'src/policy.rs').read_text(encoding='utf-8')
    fields = re.findall(r'^pub const ([A-Z0-9_]+): (?:u8|u64|f64) = (-?[0-9]+(?:\.[0-9]+)?);$', limits, re.M)
    if not fields or len(fields) != limits.count('pub const ') or len(dict(fields)) != len(fields):
        raise ValueError('Unsupported core-protocol wire limit')
    target = CORE / 'browser.js'
    src = target.read_text(encoding='utf-8')
    start, end = '  // @policy\n', '  // @end-policy\n'
    if src.count(start) != 1 or src.count(end) != 1 or src.index(start) >= src.index(end):
        raise ValueError('Missing browser policy markers')
    body = ''.join(f'    {key}: {value},\n' for key, value in fields)
    expected = (src[:src.index(start)] + start + '  const policy = Object.freeze({\n' +
                body + '  });\n' + src[src.index(end):])
    if src != expected:
        if not write:
            raise ValueError('Browser policy differs from core-protocol. Run xtask generate.')
        target.write_text(expected, encoding='utf-8', newline='\n')
