import copy
import hashlib
import json
from pathlib import Path
import shutil
import tempfile
import tomllib
import unittest
from unittest.mock import patch
import wasmtime
import yaml
from aetheris_php.batch import convert_installation
from aetheris_php.source import InputError, read_project
from test_phar import pack

EXAMPLES = Path(__file__).resolve().parents[1]/'examples'

class BatchTests(unittest.TestCase):
    def test_directory_phar_and_data_are_discovered_without_a_name_list(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder)/'plugins';root.mkdir()
            shutil.copytree(EXAMPLES/'HelloBR',root/'development-plugin')
            files,_=read_project(EXAMPLES/'GuardBR')
            (root/'unrelated-name.phar').write_bytes(pack(files,0x1000))
            (root/'GuardBR').mkdir();(root/'GuardBR/config.yml').write_text('protected: 13\n')
            (root/'GuardBR/data.bin').write_bytes(bytes(range(256)))
            before={p.relative_to(root).as_posix():p.read_bytes() for p in root.rglob('*') if p.is_file()}
            output=Path(folder)/'converted'
            report,status=convert_installation(root,output)
            self.assertEqual(status,0,report)
            self.assertEqual(report['summary'],{'discovered':2,'converted':2,'blocked':0})
            self.assertTrue(report['installation_ready'])
            self.assertFalse(report['php_executed']);self.assertFalse(report['source_modified'])
            config=tomllib.loads((output/'server-plugins.toml').read_text())
            self.assertEqual(len(config['plugins']),2)
            for plugin in config['plugins']:
                wasmtime.Module(wasmtime.Engine(),Path(plugin['module']).read_bytes())
                self.assertTrue(Path(plugin['manifest']).is_file())
            for path,data in before.items():
                self.assertEqual((root/path).read_bytes(),data)
                self.assertEqual((output/'originals'/path).read_bytes(),data)
                self.assertEqual(report['originals_sha256'][path],hashlib.sha256(data).hexdigest())
            guard=next(p for p in report['plugins'] if p['name']=='GuardBR')
            self.assertEqual(guard['configuration_source'],'GuardBR/config.yml')
            self.assertTrue(report['world_data_import_ready'])
            self.assertEqual((output/'data/GuardBR/data.bin').read_bytes(),bytes(range(256)))
            self.assertEqual(set(report['exported_data']),{'GuardBR/config.yml','GuardBR/data.bin'})
            from aetheris_php.analyzer import analyze
            from aetheris_php.emitter import emit
            default_files,default_manifest=read_project(EXAMPLES/'GuardBR')
            _,default=analyze(default_files,default_manifest,advanced=True)
            self.assertNotEqual(emit(default)['plugin.wasm'],(output/guard['output']/'plugin.wasm').read_bytes())
    def test_incompatible_plugin_blocks_dependents_but_independent_module_is_real(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder)/'plugins';root.mkdir()
            shutil.copytree(EXAMPLES/'HelloBR',root/'HelloBR')
            files,manifest=read_project(EXAMPLES/'GuardBR')
            # Global PHP effects must never be run by the batch converter.
            marker=Path(folder)/'executed'
            source=files['src/Complex/GuardBR.php'].replace(b'namespace Complex;',f'namespace Complex; file_put_contents("{marker}","bad");'.encode())
            files['src/Complex/GuardBR.php']=source
            (root/'bad.phar').write_bytes(pack(files,0))
            dependent=copy.deepcopy(manifest);dependent['name']='Dependent';dependent['depend']=['GuardBR'];dependent['commands']['unique']=dependent['commands'].pop('guardbr');dependent['commands']['unique']['aliases']=[]
            files,_=read_project(EXAMPLES/'GuardBR');files['plugin.yml']=yaml.safe_dump(dependent).encode()
            (root/'dependent.phar').write_bytes(pack(files,0))
            out=Path(folder)/'out';report,status=convert_installation(root,out)
            self.assertEqual(status,2);self.assertEqual(report['summary']['converted'],1)
            self.assertFalse(marker.exists())
            dep=next(r for r in report['plugins'] if r.get('name')=='Dependent')
            self.assertEqual(dep['status'],'blocked')
            self.assertEqual(dep['diagnostics'][-1]['code'],'dependency_unavailable_or_cycle')
            self.assertNotIn('output',dep)
            self.assertEqual(len(tomllib.loads((out/'server-plugins.toml').read_text())['plugins']),1)
    def test_command_conflicts_do_not_emit_an_installable_partial_plugin(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder)/'plugins';root.mkdir()
            for index in range(2):
                files,manifest=read_project(EXAMPLES/'HelloBR');manifest['name']=f'Hello{index}';files['plugin.yml']=yaml.safe_dump(manifest).encode()
                (root/f'{index}.phar').write_bytes(pack(files,0))
            report,status=convert_installation(root,Path(folder)/'out')
            self.assertEqual(status,2);self.assertEqual(report['summary']['converted'],0)
            self.assertTrue(all(any(d['code']=='command_conflict' for d in r['diagnostics']) for r in report['plugins']))
            self.assertFalse((Path(folder)/'out/plugins').exists())
    def test_corrupt_phar_does_not_hide_other_results_or_create_stub(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder)/'plugins';root.mkdir();shutil.copytree(EXAMPLES/'HelloBR',root/'valid')
            (root/'broken.phar').write_bytes(b'not a phar')
            report,status=convert_installation(root,Path(folder)/'out')
            self.assertEqual(status,2);self.assertEqual(report['summary']['converted'],1)
            self.assertEqual(report['summary']['blocked'],1)
            blocked=next(r for r in report['plugins'] if r['status']!='converted')
            self.assertNotIn('output',blocked)
    def test_existing_inside_source_and_symlink_destinations_are_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder)/'plugins';root.mkdir();shutil.copytree(EXAMPLES/'HelloBR',root/'valid')
            exists=Path(folder)/'exists';exists.mkdir();marker=exists/'keep';marker.write_bytes(b'keep')
            for out in (root/'out',root,exists):
                with self.assertRaises(InputError):convert_installation(root,out)
            self.assertEqual(marker.read_bytes(),b'keep')
            (root/'link').symlink_to(exists,target_is_directory=True)
            with self.assertRaises(InputError):convert_installation(root,Path(folder)/'out')
    def test_source_changes_abort_before_output_is_published(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder)/'plugins';root.mkdir();shutil.copytree(EXAMPLES/'HelloBR',root/'valid')
            from aetheris_php import batch
            original=batch._inventory;count=[0]
            def changed(path):
                result=original(path);count[0]+=1
                if count[0]==2:result['changed']=(1,1)
                return result
            out=Path(folder)/'out'
            with patch.object(batch,'_inventory',changed):
                with self.assertRaises(InputError):convert_installation(root,out)
            self.assertFalse(out.exists())
    def test_native_command_collision_is_reported_before_generating_activation_config(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder)/'plugins';root.mkdir()
            files,manifest=read_project(EXAMPLES/'GuardBR')
            manifest['commands']['help']=manifest['commands'].pop('guardbr');manifest['commands']['help']['aliases']=[]
            files['plugin.yml']=yaml.safe_dump(manifest).encode();(root/'GuardBR.phar').write_bytes(pack(files,0))
            report,status=convert_installation(root,Path(folder)/'out')
            self.assertEqual(status,2);self.assertEqual(report['summary']['converted'],0)
            self.assertTrue(any(d['code']=='native_command_conflict' for d in report['plugins'][0]['diagnostics']))
            self.assertFalse(report['installation_ready'])
    def test_invalid_manifest_name_cannot_break_json_reporting_for_other_plugins(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder)/'plugins';root.mkdir();shutil.copytree(EXAMPLES/'HelloBR',root/'valid')
            files,manifest=read_project(EXAMPLES/'GuardBR');manifest['name']=b'invalid YAML binary name';files['plugin.yml']=yaml.safe_dump(manifest).encode()
            (root/'invalid.phar').write_bytes(pack(files,0))
            report,status=convert_installation(root,Path(folder)/'out');self.assertEqual(status,2)
            self.assertEqual(report['summary']['converted'],1);json.dumps(report)
    def test_more_than_sixteen_converted_modules_are_not_activated_as_a_partial_installation(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder)/'plugins';root.mkdir()
            for index in range(17):
                manifest={'name':f'Compat{index}','main':'Example\\Simple','version':'1.0.0','api':'2.0.0'}
                files={'plugin.yml':yaml.safe_dump(manifest).encode(),'src/Example/Simple.php':b'<?php namespace Example; use pocketmine\\plugin\\PluginBase; class Simple extends PluginBase { public function onEnable() { $this->getLogger()->info("ready"); } }'}
                (root/f'{index:02}.phar').write_bytes(pack(files,0))
            out=Path(folder)/'out';report,status=convert_installation(root,out)
            self.assertEqual(status,2);self.assertEqual(report['summary']['converted'],17,report)
            self.assertFalse(report['installation_ready']);self.assertEqual((out/'server-plugins.toml').read_text(),'')
            self.assertEqual(report['installation_diagnostics'][0]['code'],'wasm_capacity')
