//! Limites e selecao de metadados. Nao acessa objetos ou propriedades do jogo.
pub const MAX_CLASSES: usize = 200_000;
pub const BATCH_SIZE: usize = 256;
pub const MAX_LISTED: usize = 20;

pub fn scan_limit(total: u32) -> usize {
    (total as usize).min(MAX_CLASSES)
}

pub fn is_roblox_image(path: &str) -> bool {
    matches!(path.rsplit('/').next(), Some("Roblox" | "RobloxLib"))
}

pub fn wanted_class(name: &str) -> bool {
    if name.starts_with("GAD") {
        return false;
    }
    name == "RBMainNavigationController"
        || [
            "GameView",
            "GameController",
            "GameSession",
            "DataModel",
            "RenderView",
            "RenderSurface",
            "SurfaceView",
            "MetalView",
            "RobloxView",
            "RobloxGame",
            "RBXGame",
            "RBGame",
            "RobloxRender",
            "RBXRender",
            "CameraController",
        ]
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

pub fn wanted_ivar(name: &str) -> bool {
    [
        "game", "Game", "model", "Model", "render", "Render", "camera", "Camera", "world", "World",
        "view", "View", "surface", "Surface",
    ]
    .iter()
    .any(|word| name.contains(word))
}

pub fn short_name(name: &str, bytes: usize) -> &str {
    let mut end = name.len().min(bytes);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name[..end]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_runtime_is_bounded_instead_of_silently_skipped() {
        assert_eq!(scan_limit(75_000), 75_000);
        assert_eq!(scan_limit(113_423), 113_423);
        assert_eq!(scan_limit(250_000), MAX_CLASSES);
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
        assert!(wanted_class("RBXGameViewController"));
        assert!(wanted_class("RBXRenderView"));
        assert!(!wanted_class("UILabel"));
        assert!(wanted_method("setGameView:"));
        assert!(!wanted_method("accountCredentials"));
    }
    #[test]
    fn reported_advertising_renderers_do_not_take_game_bridge_slots() {
        for name in [
            "GADMediationRewardedAdRenderer",
            "GADRenderingBundle",
            "GADAdRenderingMetadata",
            "GADRTBMediationRenderer",
            "GADInlineSingleNativeAdRenderer",
            "GADGameViewController",
            "GameKeyboardV2",
        ] {
            assert!(!wanted_class(name), "unexpected match: {name}");
        }
        assert!(wanted_class("RobloxMetalView"));
        assert!(wanted_class("RBXDataModelBridge"));
    }
    #[test]
    fn metadata_names_are_bounded_without_cutting_utf8() {
        assert_eq!(short_name("câmera", 2), "c");
        assert_eq!(short_name("câmera", 3), "câ");
        assert_eq!(short_name("CAMetalLayer", 128), "CAMetalLayer");
        assert!(wanted_ivar("_gameView"));
        assert!(!wanted_ivar("_credentials"));
    }
}
