const PLUGIN: &str = "../streamdeck/dist/com.nimloft.afterclip.streamDeckPlugin";
/// Nimloft publishes Afterclip, and the exe's CompanyName comes from `bundle.publisher`.
/// tauri.conf.json keeps that at "Afterclip" because the installer also uses it as the registry key
/// (Software\Afterclip\Afterclip) where an update finds the installed copy, and changing that key would
/// break updates. So only this build step sees "Nimloft", and installer-hooks.nsh shows it in Settings > Apps.
const PUBLISHER: &str = "Nimloft";

fn main() {
    println!("cargo:rerun-if-changed={PLUGIN}");
    // Tauri merges TAURI_CONFIG into tauri.conf.json, so anything the CLI put there is kept.
    let mut config: serde_json::Value = std::env::var("TAURI_CONFIG")
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    // Tests and debug builds don't need the packed Stream Deck plugin, which `npm run plugin` makes.
    // Release builds still stop without it, so an installer never ships without the plugin.
    let debug = std::env::var("PROFILE").is_ok_and(|profile| profile == "debug");
    if debug && !std::path::Path::new(PLUGIN).is_file() {
        if std::env::var_os("TAURI_CONFIG").is_some() {
            println!("cargo:warning=The Stream Deck plugin isn't packed. Run npm run plugin first.");
        } else {
            println!("cargo:warning=Building without the Stream Deck plugin, which isn't packed. Run npm run plugin to include it.");
            config["bundle"]["resources"] = serde_json::json!({ PLUGIN: null });
        }
    }
    if !config["bundle"].is_object() {
        config["bundle"] = serde_json::json!({});
    }
    config["bundle"]["publisher"] = PUBLISHER.into();
    std::env::set_var("TAURI_CONFIG", config.to_string());
    tauri_build::build()
}
