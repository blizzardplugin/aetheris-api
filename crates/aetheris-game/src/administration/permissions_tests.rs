//! Autorização antes do callback; não altera inventário nem armazenamento de jogadores.
use super::*;
use aetheris_auth::IdentityAuthority;

#[test]
fn plugin_policies_apply_to_aliases_grants_trust_and_console_before_callback() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::load(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../config/server.toml"
    )))
    .unwrap();
    config.world.path = dir.path().join("world");
    let (_network, side) = aetheris_network::bridge::bridge();
    let mut game = Game::new(config, side, Metrics::new().unwrap()).unwrap();
    let mut plugins = PluginManager::new().unwrap();
    plugins
        .install(
            toml::from_str(include_str!(
                "../../../../plugins/permission-example/plugin.toml"
            ))
            .unwrap(),
            include_bytes!("../../../../plugins/permission-example/plugin.wat"),
        )
        .unwrap();
    game.install_plugins(plugins).unwrap();
    let id = ConnectionId(901);
    let mut player = Player::new(0, 1, Instant::now(), &game.config.gameplay);
    player.phase = Phase::Spawned;
    player.identity = Some(Identity {
        uuid: uuid::Uuid::parse_str("00112233-4455-4677-8899-aabbccddeeff").unwrap(),
        name: "PermissionUser".into(),
        authority: IdentityAuthority::Trusted,
        client_id: 0,
        skin_id: "Standard_Custom".into(),
        skin: vec![0; 8192],
    });
    game.players.insert(id, player);
    let call = |game: &mut Game, sender, name: &str| {
        game.execute_command(sender, Invocation::parse(name).unwrap())
    };
    assert!(call(&mut game, Some(id), "securehi").is_err());
    assert!(game.plugins.as_ref().unwrap().profile().is_empty());
    assert_eq!(
        call(&mut game, Some(id), "publichi").unwrap(),
        vec!["public-ok"]
    );
    game.admin.state.grants.insert(
        "permissionuser".into(),
        BTreeSet::from(["plugin.permission-example.greet".into()]),
    );
    assert_eq!(
        call(&mut game, Some(id), "securehi").unwrap(),
        vec!["permission-ok"]
    );
    game.players
        .get_mut(&id)
        .unwrap()
        .identity
        .as_mut()
        .unwrap()
        .authority = IdentityAuthority::SelfSigned;
    game.admin.state.operators.insert("permissionuser".into());
    assert!(call(&mut game, Some(id), "securehello").is_err());
    game.players
        .get_mut(&id)
        .unwrap()
        .identity
        .as_mut()
        .unwrap()
        .authority = IdentityAuthority::Trusted;
    assert!(call(&mut game, Some(id), "consolehi").is_err());
    assert_eq!(
        call(&mut game, None, "consolehi").unwrap(),
        vec!["console-ok"]
    );
    game.shutdown().unwrap();
}
