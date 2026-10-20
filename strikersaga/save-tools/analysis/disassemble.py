"""Annotate this verified App build; register tracking is linear, not a decompiler."""
import argparse
import hashlib
import json
import pathlib
from capstone import Cs, CS_ARCH_ARM64, CS_MODE_LITTLE_ENDIAN
from capstone.arm64 import ARM64_OP_REG, ARM64_OP_IMM, ARM64_OP_MEM

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--app', type=pathlib.Path, required=True)
parser.add_argument('--metadata-dir', type=pathlib.Path, required=True)
parser.add_argument('patterns', nargs='+', help='Substrings of function/library names')
args = parser.parse_args()
binary = args.app.read_bytes()
if hashlib.sha256(binary).hexdigest() != 'e0b43de7bbfd0ba505ec43a8cd2a13802d477d2cabe368e6975f18af889d3638':
    parser.error('App SHA-256 differs from the analyzed build; derive its layout again')
base=args.metadata_dir
functions=[json.loads(l) for l in (base/'functions.jsonl').open()]
pool={r['offset']:r['value'] for l in (base/'pool.jsonl').open() for r in [json.loads(l)]}
byaddr={f['offset']:f for f in functions}
md=Cs(CS_ARCH_ARM64,CS_MODE_LITTLE_ENDIAN);md.detail=True

def disassemble(f):
    lines=[f"\n// {f['name']} {f['library']} @ {hex(f['offset'])} size {f['size']}"]
    origins={'x27':0}
    for ins in md.disasm(binary[f['offset']:f['offset']+f['size']],f['offset']):
        ops=ins.operands;comments=[];next_origin=None
        if ins.mnemonic in ('add','sub') and len(ops)>=3 and ops[1].type==ARM64_OP_REG and ops[2].type==ARM64_OP_IMM:
            src=ins.reg_name(ops[1].reg)
            if src in origins:
                offset=ops[2].imm << ops[2].shift.value
                next_origin=origins[src]+(offset if ins.mnemonic=='add' else -offset)
        if ins.mnemonic=='mov' and len(ops)==2 and ops[1].type==ARM64_OP_REG:
            next_origin=origins.get(ins.reg_name(ops[1].reg))
        for o in ops:
            if o.type==ARM64_OP_MEM:
                reg=ins.reg_name(o.mem.base)
                if reg in origins:
                    offset=origins[reg]+o.mem.disp
                    if offset-1 in pool:
                        value=json.dumps(pool[offset-1],ensure_ascii=False)
                        comments.append(f'PP+{hex(offset)} '+value[:1200])
        if ins.mnemonic in ('bl','b') and ops and ops[0].type==ARM64_OP_IMM:
            target=byaddr.get(ops[0].imm)
            if target:comments.append(target['name'])
        lines.append(f'{ins.address:08x}  {ins.mnemonic:<8} {ins.op_str:<38}'+(' // '+' | '.join(comments) if comments else ''))
        try:_,writes=ins.regs_access()
        except Exception:writes=[]
        for regid in writes:
            name=ins.reg_name(regid)
            if name!='x27':origins.pop(name,None)
        if next_origin is not None and ops and ops[0].type==ARM64_OP_REG:
            origins[ins.reg_name(ops[0].reg)]=next_origin
    return '\n'.join(lines)

for f in functions:
    if any(x.lower() in (f['name']+' '+f['library']).lower() for x in args.patterns):
        print(disassemble(f))
