//! Limites e selecao de metadados. Nao acessa objetos ou propriedades do jogo.
pub const MAX_CLASSES: usize = 100_000;
pub const BATCH_SIZE: usize = 256;
pub const MAX_LISTED: usize = 20;

pub fn scan_limit(total: u32) -> usize {
    (total as usize).min(MAX_CLASSES)
}

pub fn is_roblox_image(path: &str) -> bool {
    matches!(path.rsplit('/').next(), Some("Roblox" | "RobloxLib"))
}

pub fn wanted_class(name: &str) -> bool {
    ["Game", "DataModel", "Render", "Camera", "Navigation"]
        .iter()
        .any(|word| name.contains(word))
}

pub fn wanted_method(name: &str) -> bool {
    [
        "game", "Game", "render", "Render", "Model", "camera", "Camera", "view", "View",
    ]
    .iter()
    .any(|word| name.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_runtime_is_bounded_instead_of_silently_skipped() {
        assert_eq!(scan_limit(75_000), 75_000);
        assert_eq!(scan_limit(150_000), MAX_CLASSES);
        assert_eq!(scan_limit(0), 0);
    }
    #[test]
    fn resigning_and_renaming_app_directory_does_not_hide_roblox_classes() {
        assert!(is_roblox_image("/private/app/Renamed.app/Roblox"));
        assert!(is_roblox_image(
            "/private/app/Renamed.app/Frameworks/RobloxLib.framework/RobloxLib"
        ));
        assert!(!is_roblox_image(
            "/private/app/Roblox.app/Frameworks/Persona2.framework/Persona2"
        ));
        assert!(!is_roblox_image("/private/app/RobloxLibFake"));
    }
    #[test]
    fn selects_observed_navigation_and_game_bridges_without_querying_properties() {
        assert!(wanted_class("RBMainNavigationController"));
        assert!(wanted_class("GameKeyboardV2"));
        assert!(wanted_class("RBXRenderView"));
        assert!(!wanted_class("UILabel"));
        assert!(wanted_method("setGameView:"));
        assert!(!wanted_method("accountCredentials"));
    }
}
