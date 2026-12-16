"""Check a saved aggregate of up to 48 hours. No connection or device access.

Input uses Unix seconds for at, core and first, ten-minute slot numbers for
hot and slots, and 1/6/24/48 hour minute counts. view_start uses 100 Hz
boot ticks and uptime uses seconds. See tests/retention.py for a fixture.
"""
import argparse
import json
from pathlib import Path

if not __debug__:
    raise RuntimeError("Retention validation needs Python assertions")


def check(d,prior=None):
    for key in ('core','first','at','hot','minutes','bytes','allocated','heartbeatAge','uptime','view_start','breaks','gapFlags'):
        assert type(d[key]) is int and d[key]>=0,key
    slots=d['slots'];assert type(slots) is list and 0<len(slots)<=289
    assert all(type(q) is int and q>=0 for q in slots) and sorted(set(slots))==slots
    assert type(d['overlap']) is bool and d['first']<=d['core']
    assert len({v%289 for v in slots})==len(slots)
    assert slots[-1]<=d['hot']==d['core']//600
    assert d['overlap']==(slots[-1]==d['hot'])
    assert 0<=d['at']-d['core']<=25 and 0<d['minutes']<=2880
    assert len(d['counts'])==4 and d['counts'][-1]==d['minutes']
    last=span=0
    for n,h in zip(d['counts'],(1,6,24,48)):
        assert type(n) is int and 0<n and 0<=n-last<=60*h-span
        last,span=n,60*h
    assert 0<d['bytes']<=3*1024*1024 and d['allocated']>=d['bytes'] and 0<=d['heartbeatAge']<=16
    start=d['core']//60-2879
    bins=d['core']//60-d['first']//60+1
    assert d['minutes']<=bins<=2880
    detail=dict(disk=len(slots),missingWithinSpan=bins-d['minutes'],unusedLeading=d['first']//60-start,
        headroom=3145728-d['bytes'],minutesLeft=2880-d['minutes'],rotated=None,advanced=None,
        viewAgeSec=d['uptime']-d['view_start']//100)
    clean=d['minutes']==2880 and not any(d[k] for k in ['breaks','gapFlags'])
    if clean:
        # A complete 48h view needs every preceding ten-minute file in range.
        # Hot can shadow a partial disk flush, but cannot replace older data.
        assert set(range(start//10,d['hot'])).issubset(slots)
        assert d['counts']==[60,360,1440,2880]
    detail['coverage']='full' if clean else 'gaps' if bins>d['minutes'] or d['breaks'] or d['gapFlags'] else 'filling'
    detail['rolling']='pending'
    if prior is not None:
        checked=check(prior)
        assert prior['at']<d['at'] and prior['core']<d['core']
        before={s%289:s for s in prior['slots']}
        common=[(s,before[s%289]) for s in slots if s%289 in before]
        assert all(s>=old and (s-old)%289==0 for s,old in common)
        detail['rotated']=sum(s!=old for s,old in common)
        detail['advanced']=d['hot']-prior['hot']
        detail['sameView']=prior['view_start']==d['view_start'] and abs(d['uptime']-prior['uptime']-d['at']+prior['at'])<5
        if (clean and checked['coverage']=='full' and detail['rotated'] and detail['advanced']>0
                and detail['sameView'] and d['first']//60>prior['first']//60):
            detail['rolling']='observed'
    return detail


def load(path):
    with path.open("rb") as f:
        data = f.read(65537)
    if len(data) > 65536:
        raise ValueError("Expected one compact observation")
    parsed = json.loads(data)
    if type(parsed) is not dict or type(parsed.get("counts")) is not list:
        raise ValueError("Invalid observation")
    return parsed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", required=True, type=Path)
    parser.add_argument("--previous", type=Path)
    parser.add_argument("--require", choices=("full", "rolling"))
    opt = parser.parse_args()
    if opt.require == "rolling" and not opt.previous:
        parser.error("rolling needs a prior observation")
    try:
        result = check(load(opt.input), load(opt.previous) if opt.previous else None)
    except (AssertionError, TypeError, KeyError, ValueError, OSError):
        parser.error("Invalid, unreadable or incompatible observation")
    print(json.dumps(result, sort_keys=True))
    if ((opt.require == "full" and result["coverage"] != "full") or
            (opt.require == "rolling" and result["rolling"] != "observed")):
        return 3
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
