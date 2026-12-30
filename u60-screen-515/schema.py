#!/usr/bin/env python3
"""Generate and check the RGB565 frame ABI consumed by both compilers."""
import argparse
import hashlib
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent
VERSION = 1


def generate(source):
    fields, names, size = [], set(), 0
    c, rust, initial = [], [], []
    for line_no, line in enumerate(source.splitlines(), 1):
        words = line.partition('#')[0].split()
        if not words:
            continue
        match = re.fullmatch(r'(i32|str)(?:\[(\d+)\])?', words[0])
        if not match or len(words) < 2:
            raise ValueError(f'frame.schema line {line_no}: invalid declaration')
        kind, length = match.groups()
        count = int(length or 1)
        if count < 1 or count > 65536 or (kind == 'str' and count % 4):
            raise ValueError(f'frame.schema line {line_no}: invalid array length')
        ct, rt, width = ('int32_t', 'i32', 4) if kind == 'i32' else ('char', 'u8', 1)
        for name in words[1:]:
            if not re.fullmatch('[a-z][a-z0-9_]*', name) or name in names:
                raise ValueError(f'frame.schema line {line_no}: invalid or repeated field {name}')
            names.add(name)
            fields.append([name, kind, count, size])
            size += width * count
            array = f'[{count}]' if count > 1 else ''
            c.append(f'    {ct} {name}{array};')
            rust_type = f'[{rt};{count}]' if array else rt
            rust.append(f'    pub {name}: {rust_type},')
            zero = f'[0;{count}]' if array else '0'
            initial.append(f'            {name}: {zero},')
    if not fields:
        raise ValueError('empty frame')
    layout = {'version': VERSION, 'alignment': 4, 'size': size, 'fields': fields}
    fingerprint = hashlib.sha256(json.dumps(layout, separators=(',', ':')).encode()).hexdigest()
    layout['sha256'] = fingerprint
    suffix = f'v{VERSION}_{fingerprint}'
    header = ['#pragma once', '#include <stddef.h>', '#include <stdint.h>',
              f'#define U60_FRAME_ABI {VERSION}', f'#define U60_FRAME_SHA256 "{fingerprint}"',
              f'#define u60_render u60_render_{suffix}',
              f'#define u60_render_rgb565 u60_render_rgb565_{suffix}',
              'typedef struct {', *c, '} Frame;',
              f'_Static_assert(sizeof(Frame)=={size},"frame ABI");',
              '_Static_assert(_Alignof(Frame)==4,"frame alignment");']
    bindings = ['#[derive(Clone, PartialEq)]', '#[repr(C)]', 'pub struct Frame {', *rust, '}',
                'impl Default for Frame {', '    fn default() -> Self { Self {', *initial, '    }}', '}',
                f'const _: [();{size}] = [(); std::mem::size_of::<Frame>()];',
                'const _: [();4] = [(); std::mem::align_of::<Frame>()];']
    for name, _, _, offset in fields:
        header.append(f'_Static_assert(offsetof(Frame,{name})=={offset},"frame.{name}");')
        bindings.append(f'const _: [();{offset}] = [(); std::mem::offset_of!(Frame, {name})];')
    header += ['int u60_render(const Frame *,size_t,uint8_t *,size_t);',
               'int u60_render_rgb565(const Frame *,size_t,uint16_t *,size_t);']
    bindings += ['#[cfg(all(target_arch="aarch64",feature="device"))]', 'unsafe extern "C" {',
                 f'    #[link_name = "u60_render_{suffix}"]',
                 '    fn u60_render(input:*const Frame,size:usize,pixels:*mut u8,bytes:usize)->i32;',
                 f'    #[link_name = "u60_render_rgb565_{suffix}"]',
                 '    fn u60_render_rgb565(input:*const Frame,size:usize,pixels:*mut u16,count:usize)->i32;',
                 '}']
    return {'native/frame.h': '\n'.join(header) + '\n', 'src/frame.rs': '\n'.join(bindings) + '\n',
            'frame-v1.json': json.dumps(layout, separators=(',', ':')) + '\n'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    outputs = generate((ROOT / 'frame.schema').read_text(encoding='utf-8'))
    stale = []
    for name, content in outputs.items():
        path = ROOT / name
        if not path.is_file() or path.read_text(encoding='utf-8') != content:
            stale.append(name)
            if not args.check:
                path.write_bytes(content.encode())
    if stale and args.check:
        raise SystemExit('Stale frame bindings: ' + ', '.join(stale))
    meta = json.loads(outputs['frame-v1.json'])
    print(f"Frame ABI v{VERSION}: {len(meta['fields'])} fields, {meta['size']} bytes, {meta['sha256']}")
