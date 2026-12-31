"""Synthetic retention and CLI checks. No device, saved samples or remote host."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile

if not __debug__:
    raise RuntimeError("Tests need Python assertions")
observer = Path(__file__).resolve().parents[1]/"observer"
sys.path.insert(0, str(observer))
from retention import check


def sample(slot):
    core=slot*600+590
    return dict(core=core,at=core+1,first=core-2879*60-50,hot=slot,slots=list(range(slot-289,slot)),
        minutes=2880,overlap=False,counts=[60,360,1440,2880],bytes=622001,allocated=1183744,
        heartbeatAge=2,uptime=core-100,view_start=30000,breaks=0,gapFlags=0)
a,b=sample(610),sample(611)
assert check(a)['coverage']=='full' and check(a)['rolling']=='pending'
r=check(b,a)
assert r['rolling']=='observed' and r['rotated']==1 and r['advanced']==1
for v in [dict(gapFlags=1),dict(breaks=1),dict(view_start=5000),dict(uptime=50),
          dict(counts=[60,360,1440,2879],minutes=2879)]:
    assert check({**b,**v},a)['rolling']=='pending'
for v in [dict(heartbeatAge=20),dict(bytes=3145729),dict(at=b['core']+28),dict(allocated=1),
          dict(counts=[61,360,1440,2880]),dict(overlap=True),dict(slots=[1,290]),dict(minutes=2881),
          dict(counts=[60,357,1440,2880]),dict(counts=[60,59,1440,2880]),dict(slots=b['slots'][3:]),
          dict(heartbeatAge=False),dict(at=b['core']-1),dict(bytes=-1),dict(first=b['core']+1)]:
    try:check({**b,**v},a)
    except AssertionError:continue
    raise AssertionError('invalid data accepted '+str(list(v)))
assert check({**b,'slots':b['slots'][1:]+[611],'overlap':True})['coverage']=='full'
# Advancing the minute without recycling a file does not demonstrate rollover.
same={**a,'core':a['core']-65,'at':a['at']-65,'uptime':a['uptime']-65,'first':a['first']-60}
assert check(a,same)['rolling']=='pending'


def run(now, code, *options):
    current.write_text(json.dumps(now), encoding="utf-8")
    result = subprocess.run([sys.executable, "-I", "-B", str(observer/"retention.py"),
                             "--input", str(current), *options],
                            capture_output=True, timeout=10)
    assert result.returncode == code, (result.returncode, code)
    if code in (0, 3):
        assert json.loads(result.stdout)["coverage"] in ("gaps", "full", "filling")


with tempfile.TemporaryDirectory() as tmp:
    current, prior = (Path(tmp)/n for n in ("current.json", "prior.json"))
    prior.write_text(json.dumps(a), encoding="utf-8")
    proof = ["--previous", str(prior), "--require", "rolling"]
    run(a, 0, "--require", "full")
    run(b, 0, *proof)
    run(b, 2, "--require", "rolling")
    run({**b, "view_start": 15000}, 3, *proof)
    run({**b, "gapFlags": 1}, 3, "--require", "full")
    run({**b, "counts": None}, 2)
    run({**b, "slots": [1, 290]}, 2)
    run({**b, "extra": "x" * 65536}, 2)
print("PASS retention, rotation, overlap, sparse coverage, boot and clock changes, limits and CLI")
