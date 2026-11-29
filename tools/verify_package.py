#!/usr/bin/env python3
"""Check shipped data and manifests with Python stdlib (NOT a Rust build)."""
import json, struct, tomllib
from pathlib import Path
import xml.etree.ElementTree as ET
root=Path(__file__).resolve().parents[1]
workspace=tomllib.loads((root/'Cargo.toml').read_text())
for crate in workspace['workspace']['members']:
    manifest=tomllib.loads((root/crate/'Cargo.toml').read_text())
    assert manifest['package']['name']==Path(crate).name
    assert any((root/crate/'src'/x).is_file() for x in ('lib.rs','main.rs'))
for f in (root/'examples').glob('*.redge'):
    p=json.loads(f.read_text()); assert p['schema']==1 and p['range']>0
    assert len({n['name'] for n in p['nodes']})==len(p['nodes'])
    assert all(len(n['position'])==3 for n in p['nodes'])
events=[json.loads(x) for x in (root/'examples/events.jsonl').read_text().splitlines()]
assert all(a['time']<=b['time'] for a,b in zip(events,events[1:]))
assert len({e['packet'] for e in events if e['kind']=='tx'})==36
assert len([e for e in events if e['kind']=='rx'])==27
pcap=(root/'examples/sample.pcap').read_bytes(); assert pcap[:4]==b'\xd4\xc3\xb2\xa1'; offset=24; count=0
while offset<len(pcap):
    _,_,cap,orig=struct.unpack_from('<IIII',pcap,offset); assert cap<=orig and offset+16+cap<=len(pcap); offset+=16+cap;count+=1
assert count==4 and offset==len(pcap)
for f in (root/'assets').glob('*.svg'): ET.parse(f)
print('PASS: workspace manifests, project fixtures, event fixture, PCAP and SVG XML. Rust compilation NOT performed.')
