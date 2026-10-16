import copy,struct,tempfile,tomllib,unittest
from pathlib import Path
import wasmtime
from aetheris_php.source import read_project
from aetheris_php.analyzer import analyze
from aetheris_php.emitter import emit
from test_phar import pack
EXAMPLE=Path(__file__).resolve().parents[1]/'examples/GuardBR'
class AdvancedTests(unittest.TestCase):
    def setUp(self):self.files,self.manifest=read_project(EXAMPLE)
    def test_multiclass_state_args_config_events_and_scheduler_execute(self):
        report,program=analyze(self.files,self.manifest,advanced=True)
        self.assertIsNotNone(program,report);artifacts=emit(program)
        self.assertEqual(artifacts,emit(program));metadata=tomllib.loads(artifacts['plugin.toml'].decode())
        self.assertEqual(metadata['commands']['guardbr']['permission'],'plugin.GuardBR.guardbr.use')
        self.assertEqual(metadata['commands']['guardbr']['aliases'],['gbr'])
        self.assertTrue(metadata['permissions']['players_read'])
        self.assertTrue(metadata['permissions']['world_read'])
        engine=wasmtime.Engine();store=wasmtime.Store(engine);linker=wasmtime.Linker(engine)
        output=[];commands=[];events=[];arguments=[];payload=b'';already_cancelled=[0];delegated=[]
        def read(c,p,n):return bytes(c.get('memory').read(c,p,p+n)).decode()
        def log(c,p,n):output.append(read(c,p,n));return 0
        def register(c,p,n):commands.append(read(c,p,n));return len(commands)-1
        def argread(c,i,p,n):
            if i>=len(arguments):return -1
            data=arguments[i].encode()
            if len(data)>n:return -1
            c.get('memory').write(c,data,p);return len(data)
        def eventread(c,p,n):c.get('memory').write(c,payload,p);return len(payload)
        i32=wasmtime.ValType.i32();i64=wasmtime.ValType.i64()
        def playername(c,h,p,n):
            value="Cidadão".encode();c.get("memory").write(c,value,p);return len(value)
        for name,ps,result,fn,caller in [
            ('player_world',[i64],i64,lambda h:77,False),('world_block',[i64,i32,i32,i32],i32,lambda w,x,y,z:1 if (w,x,y,z)==(77,1,4,1) else -1,False),('player_name',[i64,i32,i32],i32,playername,True),('dispatch_command',[i32,i32],i32,lambda c,p,n:delegated.append(read(c,p,n)) or 0,True),('register_command',[i32,i32],i32,register,True),('log',[i32,i32],i32,log,True),
            ('command_arg_count',[],i32,lambda:len(arguments),False),('command_arg_read',[i32,i32,i32],i32,argread,True),
            ('subscribe_event',[i32,i32],i32,lambda k,p:events.append((k,p)) or 0,False),
            ('subscribe_tick',[],i32,lambda:0,False),('event_read',[i32,i32],i32,eventread,True),('event_cancelled',[],i32,lambda:already_cancelled[0],False)]:
            linker.define_func('aetheris',name,wasmtime.FuncType(ps,[result]),fn,access_caller=caller)
        plugin=linker.instantiate(store,wasmtime.Module(engine,artifacts['plugin.wasm'])).exports(store)
        plugin['on_load'](store);plugin['on_enable'](store);self.assertEqual(set(events),{(1,0),(2,0),(3,50)});self.assertEqual(commands,['guardbr'])
        arguments[:]=['Brasil'];plugin['on_command'](store,0);self.assertIn('Olá, Brasil #1',output);self.assertEqual(delegated,['status'])
        plugin['on_tick'](store,100);self.assertIn('Pulso 2',output);before=list(output);plugin['on_tick'](store,119);self.assertEqual(output,before)
        plugin['on_tick'](store,120);self.assertIn('Pulso 3',output)
        plugin['on_command'](store,0);self.assertIn('Olá, Brasil #4',output)
        payload=struct.pack('<iiiB',1,4,1,7);self.assertEqual(plugin['on_event'](store,3,1),1)
        already_cancelled[0]=1;self.assertEqual(plugin['on_event'](store,3,1),0);already_cancelled[0]=0
        payload=struct.pack('<iiiB',1,4,1,1);self.assertEqual(plugin['on_event'](store,3,1),0)
        payload=struct.pack('<iii',1,4,1);self.assertEqual(plugin['on_event'](store,2,1),1);self.assertIn('Quebra Cidadão',output)
        payload=b'bloquear';self.assertEqual(plugin['on_event'](store,1,1),1)
        payload=b'permitir';self.assertEqual(plugin['on_event'](store,1,1),0)
        plugin['on_disable'](store);before=list(output);plugin['on_tick'](store,200);self.assertEqual(output,before)
    def test_phar_complex_has_same_compilation_as_source_directory(self):
        with tempfile.TemporaryDirectory() as folder:
            p=Path(folder)/'GuardBR.phar';p.write_bytes(pack(self.files,0x1000));files,manifest=read_project(p)
            a,pa=analyze(files,manifest,advanced=True);b,pb=analyze(self.files,self.manifest,advanced=True)
            self.assertIsNotNone(pa,a);self.assertIsNotNone(pb,b);self.assertEqual(emit(pa),emit(pb))
    def test_unimplemented_runtime_io_recursion_and_uncovered_methods_block(self):
        original=self.files['src/Complex/GuardBR.php']
        for old,new in [('"GuardBR ativo"','file_get_contents("secret")'),('$this->visits++;','$this->pulse();'),('public function pulse()','public function ignored()')]:
            with self.subTest(new=new):
                files=dict(self.files);files['src/Complex/GuardBR.php']=original.replace(old.encode(),new.encode());report,program=analyze(files,self.manifest,advanced=True);self.assertIsNone(program,report)

    def test_semantic_cases_without_faithful_lowering_are_blocked(self):
        source=self.files['src/Complex/GuardBR.php']
        for replacement,reason in [
            ('$text="a"; if (count($args)>0) { $text="b"; }','atribuição textual'),
            ('$x=3/2;','divisão PHP'),
            ('$this->visits=false;','tipo de propriedade'),
            ('return false;','retorno de onCommand'),
        ]:
            with self.subTest(reason=reason):
                files=dict(self.files);files['src/Complex/GuardBR.php']=source.replace(b'$this->visits++;',replacement.encode(),1)
                report,program=analyze(files,self.manifest,advanced=True);self.assertIsNone(program);self.assertIn(reason,report['diagnostics'][0]['message'])
