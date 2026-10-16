#!/usr/bin/env python3
"""Testes Linux/Docker: baseline, criação de animais e estações pela rede real.

Usa somente diretórios temporários dos testes e mantém o USER da imagem.
Rede host evita um proxy extra nesta validação; não é preset de implantação.
"""
import argparse
import json
import secrets
import subprocess
import tempfile
from pathlib import Path
import animals_smoke
import survival_systems_smoke
from docker_smoke import scenario
from smoke import ROOT

class Runner:
    def __init__(self, image):
        self.image=image
        self.names=[]

    def start(self, _binary, config, path, output):
        path=path.resolve()
        if path.parent != Path(tempfile.gettempdir()).resolve() or not path.name.startswith(('aetheris-animals-','aetheris-survival-systems-')):
            raise ValueError('o runner aceita somente fixtures temporárias conhecidas')
        (path/'server.toml').write_text(config)
        # A imagem continua com UID 1000; somente esta fixture descartável permite escrita.
        path.chmod(0o777)
        name='aetheris-survival-test-'+secrets.token_hex(6)
        self.names.append(name)
        command=['docker','run','--rm','--name',name,'--network','host','--memory','512m','--cpus','2',
                 '--mount',f'type=bind,source={ROOT},target={ROOT},readonly',
                 '--mount',f'type=bind,source={path},target={path}',
                 self.image,'--config',str(path/'server.toml'),'--no-console']
        return subprocess.Popen(command,stdout=output,stderr=output)

    def cleanup(self):
        if self.names:
            subprocess.run(['docker','rm','--force',*self.names],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,check=False)

def run(image):
    image_id=subprocess.check_output(['docker','inspect','--format','{{.Id}}',image],text=True).strip()
    results=[scenario(image,False)]
    runner=Runner(image)
    try:
        for module in [animals_smoke,survival_systems_smoke]:
            previous=module.start
            module.start=runner.start
            try:
                result=module.run(Path('/unused'))
                results.append({'suite':module.__name__,**result})
            finally:
                module.start=previous
    finally:
        runner.cleanup()
    return {'result':'PASS','image':image_id,'memory_limit_bytes':512*1024*1024,'cpu_limit':2,
            'scenarios':results,'original_iphone':'NOT VERIFIED','hosting_density':'NOT MEASURED'}

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--image',default='aetheris-enterprise:animals-enchanting')
    print(json.dumps(run(parser.parse_args().image),ensure_ascii=False,indent=2))
