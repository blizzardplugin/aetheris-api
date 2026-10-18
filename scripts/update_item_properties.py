#!/usr/bin/env python3
"""Mantém o tipo no_std autossuficiente do SDK idêntico ao tipo público do engine."""
import argparse
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--check',action='store_true');args=p.parse_args()
root=Path(__file__).resolve().parents[1]
for source,target in [('lib.rs','item_properties.rs'),('block_names.rs','block_names.rs'),('opaque_nbt.rs','opaque_nbt.rs')]:
    # O helper de saúde pertence ao engine; não altera o registro de propriedades guest.
    text=(root/'crates/aetheris-items/src'/source).read_text().replace('#![no_std]\n','').replace('pub mod health;\n','')
    path=root/'sdk/rust/src'/target
    if args.check:
        if not path.is_file() or path.read_text()!=text:raise SystemExit(f'SDK desatualizado: {path.relative_to(root)}')
    else:path.write_text(text)
