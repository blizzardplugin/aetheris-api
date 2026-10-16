"""Compilação modular limitada. Nenhuma API/declaração desconhecida vira no-op."""
import copy
import json
import re
import yaml
from tree_sitter import Language, Parser
import tree_sitter_php
from .analyzer import Unsupported, metadata, children, text, field, args, literal, command_selector
from .source import StrictLoader

EVENTS = {'pocketmine\\event\\block\\BlockBreakEvent':2, 'pocketmine\\event\\block\\BlockPlaceEvent':3, 'pocketmine\\event\\player\\PlayerChatEvent':1, 'pocketmine\\event\\player\\PlayerMoveEvent':4}
OPS = {'+':'add','-':'sub','*':'mul','%':'rem_s','/':'div_s','==':'eq','===':'eq','!=':'ne','!==':'ne','<':'lt_s','>':'gt_s','<=':'le_s','>=':'ge_s'}


def fail(message,node=None):
    raise Unsupported('advanced_unsupported',message,node)


class Compiler:
    def __init__(self,files,manifest):
        clean=copy.deepcopy(manifest);self.policies={};self.dependencies=clean.pop('depend',[])
        if not isinstance(self.dependencies,list) or len(self.dependencies)>16 or any(not isinstance(n,str) or not re.fullmatch(r'[A-Za-z0-9_-]{1,64}',n) for n in self.dependencies) or len(set(self.dependencies))!=len(self.dependencies):fail('depend exige nomes exatos de até 16 plugins convertidos')
        permissions=clean.pop('permissions',{})
        if not isinstance(permissions,dict):fail('permissions deve ser mapa')
        for name,info in clean.get('commands',{}).items():
            permission=info.pop('permission',None);usage=info.pop('usage',None)
            if permission is not None:
                if permission not in permissions or not isinstance(permissions[permission],dict):fail('permissão de comando precisa de declaração explícita')
                record=permissions[permission]
                if set(record)-{'description','default'} or not (type(record.get('default')) is bool or record.get('default')=='op'):fail('default de permissão sem equivalente seguro')
                if not re.fullmatch(r'[A-Za-z0-9_.-]{1,120}',permission):fail('nó de permissão inválido')
                default='everyone' if record['default'] is True else 'denied' if record['default'] is False else 'operator'
            else:default='everyone'
            if usage is not None and (not isinstance(usage,str) or not 1<=len(usage.encode())<=256 or any(ord(c)<32 for c in usage)):fail('usage inválido')
            self.policies[name]={'permission':permission,'default':default,'usage':usage}
        used_permissions={p['permission'] for p in self.policies.values() if p['permission']}
        if set(permissions)!=used_permissions:fail('permissões não associadas a comandos exigem migração manual')
        self.program=metadata(clean);self.classes={};self.methods={};self.used=set();self.stack=[];self.globals={};self.constants={};self.literals={};self.next_literal=16384;self.events={};self.tasks=[];self.locals={};self.context='';self.kind=0;self.current_command=None;self.return_target=None;self.branch_depth=0;self.global_types={};self.event_options={};self.subscription_priorities={};self.need_world=False;self.need_name=False;self.need_dispatch=False
        self.config={}
        if 'resources/config.yml' in files:
            self.config=yaml.load(files['resources/config.yml'].decode(),Loader=StrictLoader)
            if not isinstance(self.config,dict) or any(not isinstance(k,str) or not isinstance(v,(str,int,bool)) for k,v in self.config.items()):fail('config defaults exige mapa de valores escalares')
        self.main=manifest['main']
        for path,source in sorted(files.items()):
            if not path.endswith('.php'):
                if path not in {'plugin.yml','resources/config.yml','LICENSE','NOTICE'} and not path.lower().endswith(('.md','.txt')):fail('recurso sem conversão: '+path)
                continue
            tree=Parser(Language(tree_sitter_php.language_php())).parse(source)
            if tree.root_node.has_error:fail('sintaxe PHP inválida: '+path,tree.root_node)
            namespace='';imports={}
            for node in children(tree.root_node):
                if node.type=='php_tag':continue
                if node.type=='namespace_definition' and node.child_by_field_name('body') is None:namespace=text(field(node,'name'));imports={};continue
                if node.type=='namespace_use_declaration':
                    for clause in children(node):
                        parts=children(clause)
                        if clause.type!='namespace_use_clause' or len(parts)!=1:fail('import agrupado/alias exige migração manual',node)
                        full=text(parts[0]).lstrip('\\');imports[full.split('\\')[-1]]=full
                    continue
                if node.type!='class_declaration':fail('efeito/declaração global sem equivalente',node)
                name='\\'.join(filter(None,(namespace,text(field(node,'name')))))
                if any(n.type in ('abstract_modifier','attribute_list') for n in children(node)):fail('classe abstract/atributos sem equivalente',node)
                if name in self.classes:fail('classe duplicada',node)
                resolve=lambda n,ns=namespace,im=dict(imports):n.lstrip('\\') if n.startswith('\\') else im.get(n,'\\'.join(filter(None,(ns,n))))
                bases=[resolve(text(n)) for b in children(node) if b.type=='base_clause' for n in children(b)]
                interfaces=[resolve(text(n)) for clause in children(node) if clause.type=='class_interface_clause' for n in children(clause)]
                self.classes[name]=(node,resolve,bases,path,interfaces)
                for member in children(field(node,'body')):
                    if member.type=='method_declaration':
                        key=(name,text(field(member,'name')))
                        if key in self.methods:fail('método duplicado',member)
                        if any(c.type in {'attribute_list','static_modifier','abstract_modifier'} for c in children(member)) and any(c.type in {'attribute_list','abstract_modifier'} for c in children(member)):fail('atributo/abstract não suportado',member)
                        self.methods[key]=member
                        prior=member.prev_named_sibling
                        doc=text(prior) if prior and prior.type=='comment' else ''
                        priority=re.search(r'@priority\s+(\w+)',doc)
                        values={'LOWEST':-100,'LOW':-50,'NORMAL':0,'HIGH':50,'HIGHEST':100}
                        if priority and priority[1] not in values:fail('prioridade de listener não convertida (MONITOR exige API somente leitura)',member)
                        ignore=re.search(r'@ignoreCancelled\s+(\w+)',doc)
                        if ignore and ignore[1].lower() not in ('true','false'):fail('ignoreCancelled inválido',member)
                        self.event_options[key]=(values[priority[1]] if priority else 0,bool(ignore and ignore[1].lower()=='true'))
                    elif member.type=='property_declaration' and name==self.main:
                        for prop in children(member):
                            if prop.type=='static_modifier':fail('propriedade estática sem equivalente',prop)
                            if prop.type in {'visibility_modifier','primitive_type'}:continue
                            if prop.type!='property_element':fail('propriedade não escalar',member)
                            default=field(prop,'default_value')
                            if default.type not in ('integer','boolean','string','encapsed_string','unary_op_expression'):fail('default de propriedade exige valor escalar constante',prop)
                            label=text(field(prop,'name'));value=self.value(default,{},name)
                            if value[0] in ('i','b'):
                                self.globals[label]=(len(self.globals),value[1]);self.global_types[label]=value[0]
                            elif value[0]=='s':self.constants[label]=value
                            else:fail('estado precisa ser inteiro ou texto constante',prop)
                    else:fail('membro de classe sem equivalente',member)
        if self.main not in self.classes or self.classes[self.main][2]!=['pocketmine\\plugin\\PluginBase']:fail('classe principal deve estender PluginBase')
        if len(self.methods)>128 or len(self.globals)>64:fail('projeto excede 128 métodos/64 variáveis de estado')

    def string(self,value):
        if not isinstance(value,str) or len(value.encode())>256 or any(ord(c)<32 for c in value):fail('texto excede limite de 256 bytes/controles')
        return ('s',value)
    def const(self,node):
        raw=text(node)
        if node.type=='integer':
            v=int(raw,8) if raw.isdigit() and len(raw)>1 and raw.startswith('0') else int(raw,0) if not raw.isdigit() else int(raw)
            if not -2147483648<=v<=2147483647:fail('inteiro fora de i32',node)
            return ('i',v)
        if node.type=='boolean':return ('b',int(raw.lower()=='true'))
        if node.type in {'string','encapsed_string'}:return self.string(literal(node))
        return None
    def iw(self,value):
        if value[0] in ('i','b'):return f'i32.const {value[1]}'
        if value[0] in ('w','wb'):return value[1]
        fail('expressão exige inteiro/bool')
    def value(self,node,env,owner):
        value=self.const(node)
        if value is not None:return value
        t=node.type
        if t=='parenthesized_expression':return self.value(children(node)[0],env,owner)
        if t=='variable_name':
            if text(node) not in env:fail('variável não inicializada: '+text(node),node)
            return env[text(node)]
        if t=='member_access_expression' and text(field(node,'object'))=='$this':
            if owner!=self.main:fail('estado de objeto auxiliar exige migração manual',node)
            key=text(field(node,'name'));key='$'+key
            if key in self.globals:return ('wb' if self.global_types[key]=='b' else 'w',f'global.get $g{self.globals[key][0]}')
            if key in self.constants:return self.constants[key]
            fail('propriedade desconhecida',node)
        if t=='subscript_expression':
            parts=children(node)
            if len(parts)!=2 or env.get(text(parts[0]))!=('args',):fail('somente argumentos de comando têm indexação dinâmica',node)
            index=self.const(parts[1])
            if not index or index[0]!='i' or not 0<=index[1]<8:fail('índice de argumento fora de 0..7',node)
            return ('arg',index[1])
        if t=='binary_expression':
            left=self.value(field(node,'left'),env,owner);right=self.value(field(node,'right'),env,owner);op=text(field(node,'operator'))
            if op=='.':return ('parts',self.parts(left)+self.parts(right))
            if op in ('&&','and','||','or'):
                a=self.iw(left);b=self.iw(right)
                return ('wb',f'{a} if (result i32) {b if op in ("&&","and") else "i32.const 1"} else {"i32.const 0" if op in ("&&","and") else b} end i32.eqz i32.eqz')
            category=lambda v:'bool' if v[0] in ('b','wb') else 'text' if v[0] in ('s','arg','parts','eventtext','playername') else 'integer'
            if op in ('===','!==') and category(left)!=category(right):return ('b',int(op=='!=='))
            if op in ('==','!=','<','>','<=','>=') and category(left)!=category(right) and 'bool' in (category(left),category(right)):
                if 'text' in (category(left),category(right)):fail('coerção bool/texto sem equivalente',node)
                return ('wb',self.iw(left)+' i32.eqz i32.eqz '+self.iw(right)+' i32.eqz i32.eqz i32.'+OPS[op])
            if op in ('==','!=') and (left[0] in ('s','arg','parts','eventtext','playername') or right[0] in ('s','arg','parts','eventtext','playername')):fail('comparação textual exige === ou !==; coerção PHP não é presumida',node)
            if op in ('===','!==') and left[0] in ('s','arg','parts','eventtext','playername'):
                a=self.sw(left,8192);b=self.sw(right,8448);return ('wb',f'{a} {b} call $equal'+(' i32.eqz' if op in ('!=','!==') else ''))
            if op=='/':fail('divisão PHP de ponto flutuante sem equivalente neste compilador inteiro',node)
            if op not in OPS:fail('operador não suportado: '+op,node)
            if op in ('+','-','*','%'):return ('w',f'{self.iw(left)} i64.extend_i32_s {self.iw(right)} i64.extend_i32_s i64.{OPS[op]} call $checked')
            return ('wb',f'{self.iw(left)} {self.iw(right)} i32.{OPS[op]}')
        if t=='unary_op_expression':
            parts=children(node);op=text(node)[:1]
            if op=='!':return ('wb',self.iw(self.value(parts[-1],env,owner))+' i32.eqz')
            if op=='-':return ('w','i64.const 0 '+self.iw(self.value(parts[-1],env,owner))+' i64.extend_i32_s i64.sub call $checked')
        if t=='function_call_expression':
            name=text(field(node,'function'));values=args(node)
            if name=='count' and len(values)==1 and env.get(text(values[0]))==('args',):return ('w','call $argc')
            if name=='isset' and len(values)==1:
                arg=self.value(values[0],env,owner)
                if arg[0]=='arg':return ('wb',f'call $argc i32.const {arg[1]} i32.gt_s')
            if name=='strtolower' and len(values)==1:
                value=self.value(values[0],env,owner)
                if value[0]=='s':return self.string(value[1].lower())
            fail('função sem equivalente: '+name,node)
        if t=='member_call_expression':
            obj=field(node,'object');method=text(field(node,'name'));av=args(node)
            if text(obj)=='$this' and (owner,method) in self.methods:return self.call_value((owner,method),av,env,owner)
            role=env.get(text(obj))
            if role==('command',) and method=='getName' and not av:return self.string(self.current_command)
            if role==('sender',) and method=='hasPermission' and len(av)==1:
                perm=self.value(av[0],env,owner)
                if perm!=('s',self.policies[self.current_command]['permission']):fail('hasPermission deve coincidir com a permissão do comando no descritor',node)
                return ('b',1)
            if role==('event',):
                if method=='isCancelled' and not av:return ('wb','call $cancelled')
                if method=='getMessage' and not av and self.kind==1:return ('eventtext',)
            if obj.type=='member_call_expression' and env.get(text(field(obj,'object')))==('event',) and text(field(obj,'name'))=='getPlayer' and not args(obj) and method=='getName' and not av:
                self.need_name=True;return ('playername',)
            if obj.type=='member_call_expression' and text(field(obj,'name'))=='getConfig' and text(field(obj,'object'))=='$this' and method=='get' and 1<=len(av)<=2:
                key=self.value(av[0],env,owner)
                if key[0]!='s':fail('chave de config precisa ser literal',node)
                if key[1] in self.config:
                    v=self.config[key[1]];return self.string(v) if isinstance(v,str) else ('b' if isinstance(v,bool) else 'i',int(v))
                if len(av)==2:return self.value(av[1],env,owner)
                fail('config sem valor/default',node)
            if obj.type=='member_call_expression' and env.get(text(field(obj,'object')))==('event',) and text(field(obj,'name'))=='getBlock' and not args(obj) and not av:
                if self.kind not in (2,3):fail('getBlock fora de evento de bloco',node)
                if method in ('getX','getY','getZ'):return ('w',f'i32.const {2048+4*("XYZ".index(method[-1]))} i32.load')
                if method=='getId':
                    if self.kind==3:return ('w','i32.const 2060 i32.load8_u')
                    self.need_world=True;return ('w','call $block_value i32.const 255 i32.and')
            fail('chamada de API sem equivalente: '+method,node)
        if t=='scoped_call_expression':
            resolve=self.classes[owner][1];target=resolve(text(field(node,'scope')));name=text(field(node,'name'))
            return self.call_value((target,name),args(node),env,owner)
        fail('expressão não suportada: '+t,node)
    def call_value(self,key,av,env,owner):
        if key not in self.methods:fail('método auxiliar desconhecido')
        method=self.methods[key];stmts=children(field(method,'body'))
        if len(stmts)!=1 or stmts[0].type!='return_statement' or len(children(stmts[0]))!=1:fail('helper de expressão deve retornar uma expressão sem efeitos',method)
        bindings=self.bind(key,[self.value(a,env,owner) for a in av]);self.enter(key)
        try:return self.value(children(stmts[0])[0],bindings,key[0])
        finally:self.stack.pop()
    def bind(self,key,values):
        params=children(field(self.methods[key],'parameters'))
        if len(params)!=len(values):fail('aridade do método auxiliar inválida',self.methods[key])
        if any(p.type!='simple_parameter' or p.child_by_field_name('default_value') is not None or any(c.type in ('reference_modifier','variadic_parameter') for c in children(p)) for p in params):fail('parâmetros com referência/default/variadic sem equivalente')
        if any(v[0] not in ('i','b','s','sender','command','args','event') for v in values):fail('helpers aceitam argumentos constantes ou contextos; valores dinâmicos precisam de migração explícita')
        return {text(field(p,'name')):v for p,v in zip(params,values)}
    def enter(self,key):
        if key in self.stack or len(self.stack)>=16:fail('recursão/profundidade de chamadas não suportada',self.methods[key])
        self.stack.append(key);self.used.add(key)
    def parts(self,value):return value[1] if value[0]=='parts' else [value]
    def address(self,value):
        if value not in self.literals:
            raw=value.encode();self.literals[value]=(self.next_literal,len(raw));self.next_literal+=len(raw)
            if self.next_literal>60000:fail('literais excedem memória de 64 KiB')
        return self.literals[value]
    def sw(self,value,buffer=8192):
        if value[0]=='s':
            p,n=self.address(value[1]);return f'i32.const {p} i32.const {n}'
        if value[0]=='arg':return f'i32.const {buffer} i32.const {value[1]} i32.const {buffer} i32.const 256 call $argread call $nonnegative'
        if value[0]=='eventtext':return 'i32.const 2048 global.get $eventlen'
        if value[0]=='playername':return f'i32.const {buffer} global.get $actor i32.const {buffer} i32.const 256 call $player_name call $required_len'
        if value[0] in ('i','w'):return f'i32.const 12288 {self.iw(value)} call $number'
        if value[0]=='b':return self.sw(('s','1' if value[1] else ''))
        if value[0]=='wb':return self.iw(value)+' if (result i32 i32) '+self.sw(('s','1'))+' else '+self.sw(('s',''))+' end'
        fail('concatenação aninhada não suportada em comparação')
    def message(self,value,operation="log"):
        return 'i32.const 0 global.set $used\n'+'\n'.join(self.sw(p)+' call $append' for p in self.parts(value))+f'\ni32.const 4096 global.get $used call ${operation} drop'
    def assignment(self,target,value,env):
        if target.type=='member_access_expression' and text(field(target,'object'))=='$this':
            name='$'+text(field(target,'name'))
            if name not in self.globals:fail('apenas propriedades inteiras declaradas podem mudar',target)
            if (self.global_types[name]=='b') != (value[0] in ('b','wb')):fail('mudança dinâmica de tipo de propriedade não convertida',target)
            return self.iw(value)+f' global.set $g{self.globals[name][0]}'
        if target.type=='variable_name':
            name=text(target)
            if name in env:
                old=env[name][0];new=value[0]
                category=lambda k:'bool' if k in ('b','wb') else 'text' if k=='s' else 'integer' if k in ('i','w') else k
                if category(old)!=category(new):fail('mudança dinâmica de tipo local não convertida',target)
            if value[0]=='s':
                if self.branch_depth:fail('atribuição textual em ramo exige migração manual',target)
                env[name]=value;return ''
            key=(tuple(self.stack),name)
            if key not in self.locals:self.locals[key]=len(self.locals)
            env[name]=('wb' if value[0] in ('b','wb') else 'w',f'local.get $v{self.locals[key]}')
            return self.iw(value)+f' local.set $v{self.locals[key]}'
        fail('destino de atribuição sem equivalente',target)
    def statement(self,node,env,owner):
        if node.type=='compound_statement':return '\n'.join(self.statement(n,env,owner) for n in children(node))
        if node.type=='return_statement':
            values=children(node)
            if self.context=='command' and self.stack[-1]==(self.main,'onCommand'):
                if len(values)!=1 or self.const(values[0])!=('b',1):
                    fail('retorno de onCommand exige true; uso automático do PocketMine exige migração manual',node)
            if values:
                value=self.value(values[0],env,owner)
                if value[0] in ('w','wb'):
                    return self.iw(value)+' drop '+('br '+self.return_target if self.return_target else 'return')
            return 'br '+self.return_target if self.return_target else 'return'
        if node.type=='if_statement':
            condition=self.iw(self.value(field(node,'condition'),env,owner))
            self.branch_depth+=1
            try:
                body=self.statement(field(node,'body'),dict(env),owner)
                alternative=node.child_by_field_name('alternative');other=''
                if alternative:
                    if alternative.type=='else_clause':other=self.statement(field(alternative,'body'),dict(env),owner)
                    else:fail('elseif deve ser expresso como else { if (...) }',alternative)
            finally:self.branch_depth-=1
            return condition+' if '+body+(' else '+other if alternative else '')+' end'
        if node.type!='expression_statement' or len(children(node))!=1:fail('instrução não suportada: '+node.type,node)
        n=children(node)[0]
        if n.type=='assignment_expression':return self.assignment(field(n,'left'),self.value(field(n,'right'),env,owner),env)
        if n.type=='update_expression':
            parts=children(n);target=parts[0];op='add' if '++' in text(n) else 'sub'
            return self.assignment(target,('w',self.iw(self.value(target,env,owner))+f' i64.extend_i32_s i64.const 1 i64.{op} call $checked'),env)
        if n.type=='member_call_expression':
            obj=field(n,'object');method=text(field(n,'name'));av=args(n);role=env.get(text(obj))
            if method=='dispatchCommand' and self.context=='command' and text(obj)=='$this->getServer()' and len(av)==2 and env.get(text(av[0]))==('sender',):
                self.need_dispatch=True;return self.message(self.value(av[1],env,owner),operation='dispatch')
            if role==('sender',) and method=='sendMessage' and len(av)==1:return self.message(self.value(av[0],env,owner))
            if role==('event',) and method=='setCancelled' and len(av)==1:return self.iw(self.value(av[0],env,owner))+' global.get $cancel i32.or global.set $cancel'
            if method=='info' and obj.type=='member_call_expression' and text(field(obj,'name'))=='getLogger' and not args(obj) and len(av)==1:
                parent=field(obj,'object')
                if text(parent)=='$this' or parent.type=='member_call_expression' and text(field(parent,'name'))=='getOwner':return self.message(self.value(av[0],env,owner))
            if method=='registerEvents' and self.context=='onEnable' and [text(a) for a in av]==['$this','$this'] and re.fullmatch(r'\$this->getServer\(\)->getPluginManager\(\)',text(obj)):
                return ' '.join(f'i32.const {k} i32.const {priority} call $subscribe i32.const 0 i32.lt_s if unreachable end' for k,priority in self.subscription_priorities.items())
            if method in ('scheduleRepeatingTask','scheduleDelayedTask','scheduleDelayedRepeatingTask') and self.context=='onEnable' and re.fullmatch(r'\$this->getServer\(\)->getScheduler\(\)',text(obj)):
                expected=3 if method=='scheduleDelayedRepeatingTask' else 2
                if len(av)!=expected:fail('aridade inválida de scheduler',n)
                new=av[0];values=[self.const(v) for v in av[1:]]
                if new.type!='object_creation_expression' or any(not v or v[0]!='i' or not 0<=v[1]<=72000 for v in values):fail('task exige construção e intervalo/delay constantes',n)
                delay=0 if method=='scheduleRepeatingTask' else values[0][1]
                period=values[-1][1] if method!='scheduleDelayedTask' else 0
                repeating=method!='scheduleDelayedTask'
                if repeating and period==0:fail('período deve ser positivo',n)
                names=[c for c in children(new) if c.type in ('name','qualified_name')];calls=[c for c in children(new) if c.type=='arguments']
                if len(names)!=1 or not calls or [text(c) for c in children(calls[0])]!=['$this']:fail('task deve receber somente $this (PluginTask)',n)
                target=self.classes[owner][1](text(names[0]));key=(target,'onRun')
                if target not in self.classes or self.classes[target][2]!=['pocketmine\\scheduler\\PluginTask'] or key not in self.methods:fail('task sem PluginTask/onRun equivalente',n)
                if any(t[0]==key for t in self.tasks) or len(self.tasks)>=16:fail('task duplicada/mais de 16 tasks',n)
                self.tasks.append((key,period,repeating,delay));index=len(self.tasks)-1
                return f'i32.const 1 global.set $active{index} i64.const {delay} global.set $due{index}'
            if obj.type=='member_call_expression' and text(field(obj,'name'))=='getOwner' and not args(obj) and (self.main,method) in self.methods:
                key=(self.main,method);bindings=self.bind(key,[self.value(a,env,owner) for a in av]);return self.method(key,bindings,inline=True)
            if text(obj)=='$this' and (owner,method) in self.methods:
                key=(owner,method);bindings=self.bind(key,[self.value(a,env,owner) for a in av]);return self.method(key,bindings,inline=True)
        fail('efeito sem equivalente: '+n.type,n)
    def method(self,key,env,inline=False):
        self.enter(key);prior=self.return_target
        label='$return'+str(len(self.used))+'_'+str(len(self.stack))
        self.return_target=label if inline else None
        try:
            result=self.statement(field(self.methods[key],'body'),env,key[0])
            return f'block {label} '+result+' end' if inline else result
        except Unsupported as exc:
            if exc.path=='plugin.yml':exc.path=self.classes[key[0]][3]
            raise
        finally:self.return_target=prior;self.stack.pop()
    def function(self,name,key,env):
        self.locals={};body=self.method(key,env)
        return '(func $'+name+' '+ ' '.join(f'(local $v{i} i32)' for i in self.locals.values())+' '+body+')'


def lower(files,manifest):
    c=Compiler(files,manifest);p=c.program;functions=[];registrations=[];commands=[]
    for key,method in c.methods.items():
        if key[0]!=c.main:continue
        params=children(field(method,'parameters'))
        if len(params)==1:
            typename=text(params[0].child_by_field_name('type'));full=c.classes[key[0]][1](typename)
            if full in EVENTS:
                kind=EVENTS[full];priority=c.event_options[key][0]
                if kind in c.subscription_priorities and c.subscription_priorities[kind]!=priority:fail('listeners do mesmo evento com prioridades distintas exigem módulos separados',method)
                c.subscription_priorities[kind]=priority
                c.events.setdefault(kind,[]).append((key,text(field(params[0],'name'))))
    if c.events and 'pocketmine\\event\\Listener' not in c.classes[c.main][4]:fail('listeners precisam implementar pocketmine\\event\\Listener')
    for i,(name,info) in enumerate(p.commands.items()):
        c.current_command=name;c.context='command';key=(c.main,'onCommand')
        if key not in c.methods:fail('comando sem onCommand')
        params=children(field(c.methods[key],'parameters'))
        if len(params)!=4:fail('onCommand exige quatro parâmetros simples',c.methods[key])
        env={text(field(params[0],'name')):('sender',),text(field(params[1],'name')):('command',),text(field(params[2],'name')):('s',name),text(field(params[3],'name')):('args',)}
        stmts=children(field(c.methods[key],'body'));body=None
        if len(stmts)==2 and stmts[1].type=='return_statement' and text(stmts[1]).strip()=='return false;' and stmts[0].type=='switch_statement' and command_selector(field(stmts[0],'condition'),text(field(params[1],'name'))):
            choices={}
            for case in children(field(stmts[0],'body')):
                if case.type!='case_statement':fail('switch com default/fallthrough sem equivalente',case)
                label=literal(field(case,'value'))
                if label in choices:fail('case repetido',case)
                choices[label]=[n for n in children(case) if n!=case.child_by_field_name('value')]
                if not choices[label] or choices[label][-1].type!='return_statement':fail('fallthrough não convertido',case)
            if set(choices)!=set(p.commands):fail('switch não cobre exatamente os comandos')
            c.locals={};c.enter(key)
            try:body='\n'.join(c.statement(n,env,c.main) for n in choices[name])
            finally:c.stack.pop()
            fn=f'(func $command{i} '+ ' '.join(f'(local $v{x} i32)' for x in c.locals.values())+' '+body+')'
        elif len(p.commands)==1:fn=c.function(f'command{i}',key,env)
        else:fail('múltiplos comandos exigem switch explícito',c.methods[key])
        functions.append(fn);ptr,size=c.address(name);registrations.append(f'i32.const {ptr} i32.const {size} call $register i32.const {i} i32.ne if unreachable end');commands.append(f'local.get $index i32.const {i} i32.eq if call $command{i} return end')
    for lifecycle in ['onLoad','onEnable','onDisable']:
        c.context=lifecycle;c.current_command=None;key=(c.main,lifecycle)
        if key in c.methods:
            if children(field(c.methods[key],'parameters')):fail('lifecycle deve ter zero parâmetros',c.methods[key])
            functions.append(c.function(lifecycle,key,{}))
        else:functions.append(f'(func ${lifecycle})')
    eventcalls=[]
    for kind,handlers in c.events.items():
        c.kind=kind;c.context='event';calls=[]
        for index,(key,param) in enumerate(handlers):
            name=f'event{kind}_{index}';functions.append(c.function(name,key,{param:('event',)}));call='call $'+name
            calls.append('call $cancelled global.get $cancel i32.or i32.eqz if '+call+' end' if c.event_options[key][1] else call)
        expected='global.get $eventlen i32.const 13 i32.ne if unreachable end' if kind==3 else 'global.get $eventlen i32.const 12 i32.ne if unreachable end' if kind in (2,4) else 'global.get $eventlen i32.const 256 i32.gt_s if unreachable end'
        eventcalls.append(f'local.get $kind i32.const {kind} i32.eq if {expected} '+ ' '.join(calls)+' end')
    taskcalls=[]
    for index,(key,period,repeating,delay) in enumerate(c.tasks):
        c.context='task';params=children(field(c.methods[key],'parameters'))
        if len(params)!=1:fail('onRun deve receber o tick',c.methods[key])
        functions.append(c.function(f'task{index}',key,{text(field(params[0],'name')):('w','global.get $tick i32.wrap_i64')}))
        reschedule=f'global.get $tick i64.const {period} i64.add global.set $due{index}' if repeating else f'i32.const 0 global.set $active{index}'
        taskcalls.append(f'''global.get $active{index} if
          global.get $tick global.get $due{index} i64.ge_u if {reschedule} call $task{index} end end''')
    unknown=set(c.methods)-c.used
    if unknown:fail('métodos sem caminho de execução convertido: '+', '.join(k[0]+'::'+k[1] for k in sorted(unknown)))
    permissions=[]
    for name,info in p.commands.items():
        policy=c.policies[name];node=policy['permission'];node='plugin.'+p.name+'.'+(node or name)
        record=f'[commands.{name}]\naliases = {json.dumps(info["aliases"])}\npermission = {json.dumps(node)}\ndefault = {json.dumps(policy["default"])}\n'
        if policy['usage']:record+='usage = '+json.dumps(policy['usage'])+'\n'
        permissions.append(record)
    p.advanced={'functions':functions,'registrations':registrations,'commands':commands,'eventcalls':eventcalls,'taskcalls':taskcalls,'compiler':c,'permissions':permissions,'report':{'php_files':sum(n.endswith('.php') for n in files),'classes':list(c.classes),'compiled_methods':len(c.used),'state_variables':len(c.globals),'event_kinds':sorted(c.events),'tasks':len(c.tasks),'config_defaults':sorted(c.config),'permission_mapping':{n:'plugin.'+p.name+'.'+(v['permission'] or n) for n,v in c.policies.items()},'delegates_native_commands':c.need_dispatch,'reads_world_snapshots':c.need_world,'reads_player_names':c.need_name,'state_persistence':'in-memory until plugin shutdown','configuration':'defaults embedded at conversion; regenerate to change','unsupported':'arbitrary PHP, filesystem/database/network/economy APIs, runtime config writes and general arrays/loops'}}
    return p


def emit(program):
    import wasmtime
    a=program.advanced;c=a['compiler'];q=lambda s:json.dumps(s,ensure_ascii=False)
    imports='''(import "aetheris" "register_command" (func $register (param i32 i32) (result i32)))
    (import "aetheris" "log" (func $log (param i32 i32) (result i32)))
    (import "aetheris" "command_arg_count" (func $argc (result i32)))
    (import "aetheris" "command_arg_read" (func $argread (param i32 i32 i32) (result i32)))
    (import "aetheris" "subscribe_event" (func $subscribe (param i32 i32) (result i32)))
    (import "aetheris" "subscribe_tick" (func $subscribe_tick (result i32)))
    (import "aetheris" "event_read" (func $eventread (param i32 i32) (result i32)))
    (import "aetheris" "event_cancelled" (func $cancelled (result i32)))'''
    runtime='''
    (memory (export "memory") 1 1)
    (global $used (mut i32) (i32.const 0))
    (global $eventlen (mut i32) (i32.const 0))
    (global $cancel (mut i32) (i32.const 0))
    (global $tick (mut i64) (i64.const 0))
    (func $checked (param $n i64) (result i32)
      local.get $n i64.const -2147483648 i64.lt_s local.get $n i64.const 2147483647 i64.gt_s i32.or if unreachable end local.get $n i32.wrap_i64)
    (func $nonnegative (param $n i32) (result i32) local.get $n i32.const 0 i32.lt_s if (result i32) i32.const 0 else local.get $n end)
    (func $append (param $p i32) (param $n i32)
      local.get $n i32.const 0 i32.lt_s global.get $used local.get $n i32.add i32.const 256 i32.gt_u i32.or if unreachable end
      global.get $used i32.const 4096 i32.add local.get $p local.get $n memory.copy
      global.get $used local.get $n i32.add global.set $used)
    (func $equal (param $a i32) (param $n i32) (param $b i32) (param $m i32) (result i32) (local $i i32)
      local.get $n local.get $m i32.ne if i32.const 0 return end
      block $done loop $next local.get $i local.get $n i32.ge_u br_if $done
        local.get $a local.get $i i32.add i32.load8_u local.get $b local.get $i i32.add i32.load8_u i32.ne if i32.const 0 return end
        local.get $i i32.const 1 i32.add local.set $i br $next end end i32.const 1)
    (func $number (param $n i32) (result i32) (local $value i64) (local $size i32) (local $i i32) (local $sign i32)
      local.get $n i64.extend_i32_s local.set $value
      local.get $n i32.const 0 i32.lt_s if i64.const 0 local.get $value i64.sub local.set $value i32.const 1 local.set $sign end
      loop $digit
        i32.const 12320 local.get $size i32.add local.get $value i64.const 10 i64.rem_u i32.wrap_i64 i32.const 48 i32.add i32.store8
        local.get $size i32.const 1 i32.add local.set $size
        local.get $value i64.const 10 i64.div_u local.tee $value i64.const 0 i64.ne br_if $digit end
      local.get $sign if i32.const 12288 i32.const 45 i32.store8 end
      block $done loop $copy local.get $i local.get $size i32.ge_u br_if $done
        i32.const 12288 local.get $sign i32.add local.get $i i32.add
        i32.const 12320 local.get $size i32.add local.get $i i32.sub i32.const 1 i32.sub i32.load8_u i32.store8
        local.get $i i32.const 1 i32.add local.set $i br $copy end end local.get $size local.get $sign i32.add)
    '''
    if c.need_world or c.need_name:
        imports+='(import "aetheris" "player_world" (func $player_world (param i64) (result i64)))'
    if c.need_world:
        imports+='(import "aetheris" "world_block" (func $world_block (param i64 i32 i32 i32) (result i32)))'
        runtime+='(func $block_value (result i32) (local $v i32) global.get $actor call $player_world i32.const 2048 i32.load i32.const 2052 i32.load i32.const 2056 i32.load call $world_block local.tee $v i32.const 0 i32.lt_s if unreachable end local.get $v)'
    if c.need_name:
        imports+='(import "aetheris" "player_name" (func $player_name (param i64 i32 i32) (result i32)))'
        runtime+='(func $required_len (param $n i32) (result i32) local.get $n i32.const 0 i32.lt_s if unreachable end local.get $n)'
    if c.need_dispatch:
        imports+='(import "aetheris" "dispatch_command" (func $dispatch (param i32 i32) (result i32)))'
    runtime+='(global $actor (mut i64) (i64.const 0))'
    state='\n'.join(f'(global $g{index} (mut i32) (i32.const {value}))' for index,value in c.globals.values())
    tasks='\n'.join(f'(global $active{i} (mut i32) (i32.const 0)) (global $due{i} (mut i64) (i64.const 0))' for i in range(len(c.tasks)))
    data='\n'.join('(data (i32.const '+str(ptr)+') "'+''.join(f'\\{b:02x}' for b in value.encode())+'")' for value,(ptr,n) in c.literals.items())
    setup='\n'.join(a['registrations'])
    if c.tasks:setup+='\ncall $subscribe_tick i32.const 0 i32.lt_s if unreachable end'
    stop=' '.join(f'i32.const 0 global.set $active{i}' for i in range(len(c.tasks)))
    wat='(module '+imports+runtime+state+tasks+data+'\n'+'\n'.join(a['functions'])+f'''
      (func (export "on_load") call $onLoad)
      (func (export "on_enable") {setup} call $onEnable)
      (func (export "on_command") (param $index i32) {' '.join(a['commands'])})
      (func (export "on_event") (param $kind i32) (param $actor i64) (result i32)
        i32.const 0 global.set $cancel local.get $actor global.set $actor
        i32.const 2048 i32.const 1024 call $eventread global.set $eventlen
        global.get $eventlen i32.const 0 i32.lt_s if unreachable end
        {' '.join(a['eventcalls'])} global.get $cancel)
      (func (export "on_tick") (param $now i64) local.get $now global.set $tick {' '.join(a['taskcalls'])})
      (func (export "on_disable") {stop} call $onDisable)
      (func (export "on_unload")) (func (export "on_error")))'''
    wasm=bytes(wasmtime.wat2wasm(wat));config=wasmtime.Config();config.consume_fuel=True;wasmtime.Module(wasmtime.Engine(config),wasm)
    manifest=f'''name = {q(program.name)}
version = {q(program.version)}
author = {q(program.author)}
description = {q(program.description)}
api_version = 1
runtime = "wasm"
dependencies = {json.dumps(c.dependencies)}
[permissions]
commands = true
events = true
players_read = {str(c.need_world or c.need_name).lower()}
world_read = {str(c.need_world).lower()}
server_commands = {str(c.need_dispatch).lower()}
[limits]
memory_mb = 2
execution_fuel = 200000
'''+ '\n'.join(a['permissions'])
    return {'plugin.toml':manifest.encode(),'plugin.wat':wat.encode(),'plugin.wasm':wasm}
