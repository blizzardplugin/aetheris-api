//! Contrato real de manifesto/registro, sem executar comandos administrativos da engine.
use aetheris_plugin_api::{
    Manifest,
    command_manifest::CommandDeclaration,
    commands::{CommandRegistry, PermissionDefault},
};
use aetheris_plugin_wasm::PluginManager;
const TOML: &str = include_str!("../../../plugins/permission-example/plugin.toml");
const WASM: &[u8] = include_bytes!("../../../plugins/permission-example/plugin.wat");
#[test]
fn toml_policies_and_aliases_are_exported_to_the_host_registry() {
    let omitted: Manifest =
        toml::from_str(&TOML.replacen("default = \"operator\"\n", "", 1)).unwrap();
    assert_eq!(
        omitted.commands["securehello"].default,
        PermissionDefault::Operator
    );
    let metadata: Manifest = toml::from_str(TOML).unwrap();
    let mut plugins = PluginManager::new().unwrap();
    plugins.install(metadata, WASM).unwrap();
    let specs = plugins.command_specs().unwrap();
    let mut registry = CommandRegistry::default();
    for spec in specs {
        registry.register(spec).unwrap();
    }
    let secure = registry.resolve("securehi").unwrap();
    assert_eq!(secure.name, "securehello");
    assert_eq!(secure.default, PermissionDefault::Operator);
    assert_eq!(secure.permission, "plugin.permission-example.greet");
    assert_eq!(
        registry.resolve("publichi").unwrap().default,
        PermissionDefault::Everyone
    );
    assert_eq!(
        registry.resolve("consolehi").unwrap().default,
        PermissionDefault::Console
    );
    assert!(
        plugins.plugin_infos()[0]
            .permissions
            .iter()
            .any(|p| p.contains("plugin.permission-example.greet"))
    );
}
#[test]
fn a_declaration_without_a_registered_callback_is_rejected() {
    let mut metadata: Manifest = toml::from_str(TOML).unwrap();
    metadata
        .commands
        .insert("missing".into(), CommandDeclaration::default());
    let mut plugins = PluginManager::new().unwrap();
    assert!(plugins.install(metadata, WASM).is_err());
    assert_eq!(plugins.active_count(), 0);
}
#[test]
fn unknown_fields_and_policy_typos_fail_closed() {
    for (from, to) in [
        ("default = \"operator\"", "default = \"administrator\""),
        ("aliases =", "aliasse ="),
    ] {
        assert!(toml::from_str::<Manifest>(&TOML.replacen(from, to, 1)).is_err());
    }
    let mut metadata: Manifest = toml::from_str(TOML).unwrap();
    metadata.commands.get_mut("securehello").unwrap().permission =
        Some("aetheris.command.op".into());
    let mut plugins = PluginManager::new().unwrap();
    assert!(plugins.install(metadata, WASM).is_err());
    assert_eq!(plugins.active_count(), 0);
}
