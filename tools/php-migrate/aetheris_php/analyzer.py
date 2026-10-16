"""Lowering conservador da AST PHP para uma IR de comandos literais do ABI WASM v1."""
from dataclasses import dataclass, field
import re
from tree_sitter import Language, Parser
import tree_sitter_php
from .source import fingerprints

NAME = re.compile(r"[A-Za-z0-9_-]{1,64}\Z")
COMMAND = re.compile(r"[a-z_]{1,32}\Z")
KNOWN_IMPORTS = {"pocketmine\\plugin\\PluginBase", "pocketmine\\command\\Command", "pocketmine\\command\\CommandSender"}
ALLOWED_METADATA = {"name", "main", "version", "api", "author", "authors", "description", "commands"}


class Unsupported(ValueError):
    def __init__(self, code, message, node=None, path="plugin.yml"):
        self.code, self.message, self.node, self.path = code, message, node, path


@dataclass
class Program:
    name: str = ""
    version: str = ""
    author: str = ""
    description: str = ""
    commands: dict = field(default_factory=dict)
    lifecycle: dict = field(default_factory=dict)


def children(node):
    return [child for child in node.named_children if child.type != "comment"]


def text(node):
    return node.text.decode("utf-8") if node is not None else ""


def field(node, name):
    value = node.child_by_field_name(name)
    if value is None:
        raise Unsupported("unsupported_ast", "estrutura PHP sem campo esperado", node)
    return value


def reject(code, message, node=None):
    raise Unsupported(code, message, node)


def literal(node):
    if node.type not in ("string", "encapsed_string") or any(c.type not in ("string_content", "escape_sequence") for c in node.named_children):
        reject("dynamic_expression", "expressão dinâmica/interpolada requer migração manual", node)
    raw = text(node)
    if len(raw) < 2 or raw[0] not in "\"'" or raw[-1] != raw[0]:
        reject("string_literal", "literal PHP não suportado", node)
    quote = raw[0]
    source = raw[1:-1]
    result = ""
    i = 0
    while i < len(source):
        char = source[i]
        if char == "\\" and i + 1 < len(source):
            nxt = source[i + 1]
            if quote == "'":
                result += nxt if nxt in "'\\" else "\\" + nxt
            elif nxt in {'"', '\\', '$'}:
                result += nxt
            else:
                reject("string_escape", "escape PHP não suportado neste subconjunto", node)
            i += 2
        else:
            result += char
            i += 1
    if not result or len(result.encode()) > 256 or any(ord(c) < 32 or ord(c) == 127 for c in result):
        reject("message_bounds", "mensagem fora do limite de 1..256 bytes/sem controles", node)
    return result


def args(call):
    values = children(field(call, "arguments"))
    if any(n.type != "argument" or len(children(n)) != 1 for n in values):
        reject("arguments", "argumentos nomeados/unpack não são suportados", call)
    return [children(n)[0] for n in values]


def is_member(node, variable, method):
    return (node.type == "member_call_expression" and text(node.child_by_field_name("object")) == variable
            and text(node.child_by_field_name("name")) == method)


def logger_message(statement):
    if statement.type != "expression_statement" or len(children(statement)) != 1:
        reject("lifecycle_statement", "lifecycle aceita apenas Logger::info com literal", statement)
    call = children(statement)[0]
    if call.type != "member_call_expression" or text(field(call, "name")) != "info":
        reject("lifecycle_call", "efeito de lifecycle sem equivalente implementado", call)
    owner = field(call, "object")
    if not is_member(owner, "$this", "getLogger") or args(owner) or len(args(call)) != 1:
        reject("lifecycle_call", "somente $this->getLogger()->info(literal) é suportado", call)
    return literal(args(call)[0])


def true_return(node, expected):
    return node.type == "return_statement" and len(children(node)) == 1 and text(children(node)[0]) == expected


def response(statements, sender):
    if not statements or not true_return(statements[-1], "true"):
        reject("command_return", "cada comando convertido deve terminar com return true", statements[-1] if statements else None)
    messages = []
    for node in statements[:-1]:
        if node.type != "expression_statement" or len(children(node)) != 1:
            reject("command_statement", "controle de fluxo/estado requer migração manual", node)
        call = children(node)[0]
        if not is_member(call, sender, "sendMessage") or len(args(call)) != 1:
            reject("command_call", "comando aceita apenas sendMessage(literal) ao sender", call)
        messages.append(literal(args(call)[0]))
    if not 1 <= len(messages) <= 4:
        reject("command_messages", "comando deve emitir 1..4 mensagens literais", statements[-1])
    return messages


def command_selector(condition, command):
    parts = children(condition)
    node = parts[0] if condition.type == "parenthesized_expression" and len(parts) == 1 else condition
    if node.type == "function_call_expression" and text(field(node, "function")) == "strtolower" and len(args(node)) == 1:
        node = args(node)[0]
    return is_member(node, command, "getName") and not args(node)


def on_command(method, program, resolve):
    params = children(field(method, "parameters"))
    if len(params) != 4 or any(n.type != "simple_parameter" for n in params):
        reject("command_signature", "onCommand deve ter quatro parâmetros simples", method)
    for index, kind in [(0, "pocketmine\\command\\CommandSender"), (1, "pocketmine\\command\\Command")]:
        type_node = params[index].child_by_field_name("type")
        if type_node is None or resolve(text(type_node)) != kind:
            reject("command_signature", "tipo do sender/command não corresponde à API PocketMine", params[index])
    for node in params:
        allowed = {"name", "type"}
        if any(node.field_name_for_child(i) not in allowed for i, child in enumerate(node.children) if child.is_named):
            reject("command_signature", "parâmetro com default/referência não suportado", node)
    sender = text(field(params[0], "name"))
    command = text(field(params[1], "name"))
    statements = children(field(method, "body"))
    declared = program.commands
    if len(statements) == 2 and statements[0].type == "switch_statement" and true_return(statements[1], "false"):
        switch = statements[0]
        if not command_selector(field(switch, "condition"), command):
            reject("command_selector", "switch deve usar getName() ou strtolower(getName())", switch)
        branches = {}
        for case in children(field(switch, "body")):
            if case.type != "case_statement":
                reject("switch_default", "default/fallthrough não tem conversão comprovada", case)
            name = literal(field(case, "value"))
            if name not in declared or name in branches:
                reject("command_coverage", "case desconhecido/duplicado em relação ao plugin.yml", case)
            branches[name] = response([n for n in children(case) if n != case.child_by_field_name("value")], sender)
        if set(branches) != set(declared):
            reject("command_coverage", "todo comando declarado deve ter comportamento convertido", switch)
        for name, messages in branches.items():
            declared[name]["messages"] = messages
    elif len(declared) == 1:
        next(iter(declared.values()))["messages"] = response(statements, sender)
    else:
        reject("command_control_flow", "múltiplos comandos exigem switch explícito e return false final", method)


def metadata(manifest):
    program = Program()
    for key in manifest:
        if key not in ALLOWED_METADATA:
            reject("manifest_feature", f"campo plugin.yml sem conversão implementada: {str(key)[:64]}")
    for key in ("name", "main", "version", "api"):
        if key not in manifest:
            reject("manifest_required", f"campo obrigatório ausente: {key}")
    program.name = manifest["name"]
    if not isinstance(program.name, str) or not NAME.fullmatch(program.name):
        reject("plugin_name", "nome deve usar 1..64 caracteres ASCII alfanuméricos/_/-")
    program.version = str(manifest["version"])
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+(?:[-+][A-Za-z0-9.-]+)?", program.version):
        reject("plugin_version", "versão deve ser semver explícita")
    apis = manifest["api"]
    if apis != "2.0.0" and apis != ["2.0.0"]:
        reject("pocketmine_api", "somente plugin API PocketMine 2.0.0 é alvo desta etapa")
    author = manifest.get("author")
    authors = manifest.get("authors")
    if author is not None and authors is not None:
        reject("author", "author e authors simultâneos não suportados")
    if authors is not None:
        if not isinstance(authors, list) or not authors or any(not isinstance(a, str) for a in authors):
            reject("author", "authors deve ser uma lista não vazia de textos")
        author = ", ".join(authors)
    program.author = author or "Autor não informado"
    program.description = manifest.get("description") or "Plugin migrado do PocketMine API 2.0.0"
    for value, limit in ((program.author, 128), (program.description, 256)):
        if not isinstance(value, str) or not 1 <= len(value.encode()) <= limit or any(ord(c) < 32 for c in value):
            reject("metadata_text", "author/description fora dos limites")
    main = manifest["main"]
    if not isinstance(main, str) or not re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*(?:\\[A-Za-z_][A-Za-z0-9_]*)*", main):
        reject("main_class", "classe principal inválida")
    commands = manifest.get("commands", {})
    if not isinstance(commands, dict):
        reject("commands", "commands deve ser mapa")
    used = set()
    for name, options in commands.items():
        if not isinstance(name, str) or not COMMAND.fullmatch(name) or not isinstance(options, dict):
            reject("command_name", "nome/declaração de comando inválido")
        if any(k not in {"description", "aliases"} for k in options):
            reject("command_metadata", "permissões/usage/custom metadata exigem migração manual")
        aliases = options.get("aliases", [])
        if isinstance(aliases, str):
            aliases = [aliases]
        if not isinstance(aliases, list) or len(aliases) > 8:
            reject("command_aliases", "aliases deve ter até oito nomes")
        for command in [name] + aliases:
            if not isinstance(command, str) or not COMMAND.fullmatch(command) or command in used or command in {"stop", "status"}:
                reject("command_collision", "comandos/aliases duplicados ou inválidos")
            used.add(command)
        description = options.get("description", "")
        if not isinstance(description, str) or len(description.encode()) > 256 or any(ord(c) < 32 for c in description):
            reject("command_metadata", "descrição de comando inválida")
        program.commands[name] = {"aliases": aliases, "source_description": description}
    if len(used) > 16:
        reject("command_limit", "runtime permite até 16 registros por plugin")
    return program


def lower(files, manifest):
    program = metadata(manifest)
    main = manifest["main"]
    php_files = [name for name in files if name.lower().endswith(".php")]
    main_path = "src/" + main.replace("\\", "/") + ".php"
    if php_files != [main_path]:
        reject("php_source_scope", "esta etapa exige exatamente o arquivo da classe principal em src/namespace/Classe.php")
    for name in files:
        if name not in ("plugin.yml", main_path) and not name.lower().endswith((".md", ".txt")) and name not in ("LICENSE", "NOTICE"):
            reject("resource", "recursos adicionais não são migrados automaticamente")
    source = files[main_path]
    source.decode("utf-8")
    tree = Parser(Language(tree_sitter_php.language_php())).parse(source)
    if tree.root_node.has_error:
        pending = [tree.root_node]
        while pending:
            node = pending.pop()
            if node.type == "ERROR" or node.is_missing:
                reject("php_syntax", "PHP contém erro de sintaxe; conversão recusada", node)
            pending.extend(reversed(node.children))
        reject("php_syntax", "PHP contém erro de sintaxe; conversão recusada", tree.root_node)
    # Semantic lowering visits every top-level declaration and every class member.
    namespace = ""
    imports = {}
    klass = None
    for node in children(tree.root_node):
        if node.type == "php_tag" and text(node) == "<?php":
            continue
        if node.type == "namespace_definition" and klass is None and not namespace and node.child_by_field_name("body") is None:
            namespace = text(field(node, "name"))
        elif node.type == "namespace_use_declaration" and klass is None:
            clauses = children(node)
            if len(clauses) != 1 or clauses[0].type != "namespace_use_clause" or len(children(clauses[0])) != 1:
                reject("php_import", "imports agrupados/aliases não suportados", node)
            target = text(children(clauses[0])[0]).lstrip("\\")
            alias = target.split("\\")[-1]
            if target not in KNOWN_IMPORTS or alias in imports:
                reject("php_import", "import sem equivalente neste subconjunto", node)
            imports[alias] = target
        elif node.type == "class_declaration" and klass is None:
            klass = node
        else:
            reject("top_level", "declaração/efeito global não suportado", node)
    if klass is None or "\\".join(filter(None, (namespace, text(field(klass, "name"))))) != main:
        reject("main_class", "classe/namespace não corresponde ao plugin.yml", klass)
    bases = [n for n in children(klass) if n.type == "base_clause"]
    resolve = lambda name: name.lstrip("\\") if name.startswith("\\") else imports.get(name, namespace + "\\" + name)
    if len(bases) != 1 or len(children(bases[0])) != 1 or resolve(text(children(bases[0])[0])) != "pocketmine\\plugin\\PluginBase":
        reject("plugin_base", "classe deve estender PluginBase da API PocketMine", klass)
    if any(n.type not in {"name", "base_clause", "declaration_list"} for n in children(klass)):
        reject("class_modifier", "modificador/interface/atributo da classe não suportado", klass)
    found = set()
    for method in children(field(klass, "body")):
        if method.type != "method_declaration":
            reject("class_state", "propriedades/constantes/traits exigem migração manual", method)
        name = text(field(method, "name"))
        if name in found or name not in {"onLoad", "onEnable", "onDisable", "onCommand"}:
            reject("method", "método adicional/construtor sem conversão implementada", method)
        found.add(name)
        if any(n.type not in {"name", "visibility_modifier", "formal_parameters", "compound_statement"} for n in children(method)):
            reject("method_modifier", "modificador/tipo de retorno/atributo não suportado", method)
        visibility = [text(n) for n in children(method) if n.type == "visibility_modifier"]
        if visibility and visibility != ["public"]:
            reject("method_visibility", "lifecycle deve ser público", method)
        if name == "onCommand":
            if not program.commands:
                reject("command_coverage", "onCommand sem comandos declarados", method)
            on_command(method, program, resolve)
        else:
            if children(field(method, "parameters")):
                reject("lifecycle_signature", "lifecycle deve ter zero parâmetros", method)
            statements = children(field(method, "body"))
            if len(statements) > 4:
                reject("lifecycle_limit", "lifecycle excede quatro mensagens", method)
            program.lifecycle[name] = [logger_message(n) for n in statements]
    if program.commands and "onCommand" not in found:
        reject("command_coverage", "comandos declarados sem implementação onCommand", klass)
    return program


def inventory(files):
    """Inventaria projetos bloqueados também; nomes encontrados não provam equivalência."""
    result = {"php_files": [], "classes": [], "imports": [], "method_calls": [],
              "manual_api_references": [], "syntax_errors": []}
    categories = {
        "inventory": {"getInventory", "addItem", "removeItem", "setItem", "getItem", "clearAll"},
        "world": {"getLevel", "getWorld", "getDefaultLevel", "teleport", "loadLevel", "getBlock", "setBlock"},
        "events": {"registerEvents", "registerEvent", "setCancelled"},
        "scheduler": {"getScheduler", "scheduleRepeatingTask", "scheduleDelayedTask"},
        "configuration": {"getConfig", "saveConfig", "saveDefaultConfig", "getDataFolder"},
    }
    parser = Parser(Language(tree_sitter_php.language_php()))
    visited = 0
    for path, source in sorted(files.items()):
        if not path.lower().endswith(".php"):
            continue
        result["php_files"].append(path)
        source.decode("utf-8")
        tree = parser.parse(source)
        if tree.root_node.has_error:
            result["syntax_errors"].append(path)
        pending = [tree.root_node]
        while pending:
            node = pending.pop()
            visited += 1
            if visited > 200_000:
                reject("ast_limit", "AST do projeto excede 200000 nós; reduza o escopo")
            if node.type == "class_declaration":
                result["classes"].append({"path": path, "name": text(node.child_by_field_name("name")), "line": node.start_point.row + 1})
            if node.type == "namespace_use_declaration":
                result["imports"].append({"path": path, "declaration": text(node)[:512], "line": node.start_point.row + 1})
            if node.type in {"member_call_expression", "scoped_call_expression"}:
                name = text(node.child_by_field_name("name"))
                record = {"path": path, "method": name[:128], "line": node.start_point.row + 1}
                result["method_calls"].append(record)
                for category, names in categories.items():
                    if name in names:
                        result["manual_api_references"].append({**record, "area": category})
            pending.extend(reversed(node.named_children))
    return result


def analyze(files, manifest, advanced=False):
    report = {"schema_version": 1, "target": "aetheris-wasm-abi-v1", "source_api": "PocketMine 2.0.0",
              "status": "blocked", "diagnostics": [], "source_sha256": fingerprints(files),
              "scope": "literal command messages and lifecycle Logger::info; no PHP execution"}
    try:
        report["inventory"] = inventory(files)
        if advanced:
            from .advanced import lower as advanced_lower
            try:
                program = advanced_lower(files, manifest)
            except (KeyError, TypeError, AttributeError, IndexError, OverflowError) as exc:
                raise Unsupported("invalid_advanced_input", "AST/metadados fora do contrato avançado") from exc
        else:
            program = lower(files, manifest)
    except Unsupported as error:
        node = error.node
        report["diagnostics"].append({"severity": "error", "code": error.code,
            "message": error.message, "path": error.path if error.path != "plugin.yml" else (next((p for p in files if p.lower().endswith('.php')), "plugin.yml") if node else "plugin.yml"),
            "line": node.start_point.row + 1 if node else 1, "column": node.start_point.column + 1 if node else 1})
        return report, None
    report.update(status="convertible", plugin=program.name, commands=program.commands,
                  lifecycle=program.lifecycle, warnings=["Conflitos com comandos instalados são verificados pelo host no carregamento.", "Descrições por comando são preservadas neste relatório; o ABI base não as expõe ao help do host."])
    if advanced:
        report["scope"] = "bounded modular PHP: state, arguments, conditions, config defaults, cancellable events and tick tasks"
        report["advanced"] = program.advanced["report"]
    return report, program
