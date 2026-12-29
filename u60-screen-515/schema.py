#!/usr/bin/env python3
"""Emit the identical C and Rust ABI. No architecture-dependent types or pointers."""
from pathlib import Path
import re
root = Path(__file__).resolve().parent
c,rs = [],[]
rinit=[]
size=0
for line in (root/'frame.schema').read_text().splitlines():
    if line.startswith('#') or not line: continue
    typ,*fields=line.split()
    match=re.fullmatch(r'(i32|str)(?:\[(\d+)\])?',typ)
    count=int(match[2] or 1)
    assert count%4==0 or (count==1 and match[1]=='i32')
    ct,rt,width=('int32_t','i32',4) if match[1]=='i32' else ('char','u8',1)
    for field in fields:
        size+=width*count
        array=f'[{count}]' if count>1 else ''
        c.append(f'    {ct} {field}{array};')
        typ=f'[{rt};{count}]' if array else rt
        rs.append(f'    pub {field}: {typ},')
        val=f'[0;{count}]' if array else '0'
        rinit.append(f'            {field}: {val},')
(root/'native/frame.h').write_text('#pragma once\n#include <stdint.h>\ntypedef struct {\n'+'\n'.join(c)+
    '\n} Frame;\n_Static_assert(sizeof(Frame)=='+str(size)+',"frame ABI");\n')
(root/'rust/frame.rs').write_text('#[derive(Clone, PartialEq)]\n#[repr(C)]\npub struct Frame {\n'+'\n'.join(rs)+
    '\n}\nimpl Default for Frame {\n    fn default() -> Self { Self {\n'+'\n'.join(rinit)+
    '\n    }}\n}\nconst _: [();'+str(size)+'] = [(); std::mem::size_of::<Frame>()];\n')