//! Native macOS integrations (`sips`, `afconvert`, `qlmanage`, Finder, Notification Center,
//! `launchd` `LaunchAgents`, Finder Quick Actions, Raycast Script Commands, Folder Actions, and
//! Apple Shortcuts).
//!
//! Pure generator helpers work on all platforms (including `wasm32`) so the web/desktop UI can
//! preview and download `.plist`, `.workflow`, `.sh`, and `.applescript` bundles anywhere.
//! System execution bridges are enabled automatically on `#[cfg(target_os = "macos")]`.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Snapshot of native macOS tool and automation availability on the host machine.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "JSON capability flags directly mirror individual macOS system binaries"
)]
pub struct MacOsCapabilities {
    /// `true` when compiled and running on macOS.
    pub is_macos: bool,
    /// Apple `ImageIO` `sips` binary available (HEIC, JP2, ICC profiles).
    pub has_sips: bool,
    /// Apple Core Audio `afconvert` binary available (M4A, AAC, FLAC, CAF).
    pub has_afconvert: bool,
    /// Apple `QuickLook` thumbnailer `qlmanage` available.
    pub has_qlmanage: bool,
    /// Apple `shortcuts` CLI available.
    pub has_shortcuts: bool,
    /// Apple `launchctl` daemon manager available.
    pub has_launchctl: bool,
    /// Native compiled Swift `export2-apple-ml` (Apple Vision + ANE Core ML) binary available.
    pub has_apple_ml: bool,
    /// Resolved path to `export2-apple-ml`, if found.
    pub apple_ml_path: Option<String>,
    /// User Finder Quick Actions directory (`~/Library/Services`).
    pub services_dir: Option<String>,
    /// User `launchd` directory (`~/Library/LaunchAgents`).
    pub launch_agents_dir: Option<String>,
}

/// Probe report returned by `export2-apple-ml probe`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(
    clippy::struct_excessive_bools,
    reason = "JSON capability payload directly mirrors Swift probe output"
)]
pub struct AppleMlProbe {
    /// CPU architecture (`arm64` on Apple Silicon).
    pub arch: String,
    /// macOS version string (e.g. `15.6.1`).
    pub os_version: String,
    /// `VNGenerateForegroundInstanceMaskRequest` available.
    pub vision_subject_cutout: bool,
    /// `VNRecognizeTextRequest` available.
    pub vision_ocr: bool,
    /// `VNGenerateAttentionBasedSaliencyImageRequest` available.
    pub vision_saliency: bool,
    /// `VNClassifyImageRequest` available.
    pub vision_classify: bool,
    /// `VNDetectDocumentSegmentationRequest` available.
    pub vision_deskew: bool,
    /// Apple Neural Engine Core ML execution available.
    pub coreml_ane: bool,
    /// Local Core ML model cache directory (`~/.config/export2/models`).
    pub models_dir: String,
    /// Cached `.mlmodelc` / `.mlpackage` models discovered on disk.
    pub cached_models: Vec<String>,
}

/// Single OCR text observation from Apple Vision.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisionOcrBlock {
    /// Recognized text line.
    pub text: String,
    /// Vision confidence score (`0.0..=1.0`).
    pub confidence: f32,
    /// Normalized bounding box `[x, y, width, height]`.
    pub bbox: Vec<f64>,
}

/// Structured OCR output from Apple Vision `VNRecognizeTextRequest`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisionOcrResult {
    /// Combined newline-delimited recognized text.
    pub text: String,
    /// Individual recognized text blocks with bounding boxes.
    pub blocks: Vec<VisionOcrBlock>,
    /// Execution time in milliseconds.
    pub elapsed_ms: u64,
}

/// Single semantic label returned by Apple Vision `VNClassifyImageRequest`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisionLabel {
    /// Semantic class identifier (e.g. `portrait`, `document`, `sky`).
    pub label: String,
    /// Classification confidence (`0.0..=1.0`).
    pub confidence: f32,
}

/// Structured classification output from Apple Vision.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisionClassifyResult {
    /// Top confidence semantic labels.
    pub labels: Vec<VisionLabel>,
    /// Execution time in milliseconds.
    pub elapsed_ms: u64,
}

/// Telemetry returned by Apple Neural Engine Core ML inference.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AneInferResult {
    /// Compiled model bundle filename.
    pub model: String,
    /// Requested compute units (`ane`, `all`, `gpu`, `cpu`).
    pub compute_units: String,
    /// Output image path.
    pub output_path: String,
    /// Output width in pixels.
    pub width: usize,
    /// Output height in pixels.
    pub height: usize,
    /// Inference duration in milliseconds.
    pub elapsed_ms: u64,
}

/// Probes native macOS capabilities on the current machine.
#[must_use]
pub fn probe_capabilities() -> MacOsCapabilities {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var("HOME").ok();
        let apple_ml = find_apple_ml_bin().map(|p| p.display().to_string());
        MacOsCapabilities {
            is_macos: true,
            has_sips: Path::new("/usr/bin/sips").exists(),
            has_afconvert: Path::new("/usr/bin/afconvert").exists(),
            has_qlmanage: Path::new("/usr/bin/qlmanage").exists(),
            has_shortcuts: Path::new("/usr/bin/shortcuts").exists(),
            has_launchctl: Path::new("/bin/launchctl").exists(),
            has_apple_ml: apple_ml.is_some(),
            apple_ml_path: apple_ml,
            services_dir: home.as_ref().map(|h| format!("{h}/Library/Services")),
            launch_agents_dir: home.as_ref().map(|h| format!("{h}/Library/LaunchAgents")),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        MacOsCapabilities {
            is_macos: false,
            has_sips: false,
            has_afconvert: false,
            has_qlmanage: false,
            has_shortcuts: false,
            has_launchctl: false,
            has_apple_ml: false,
            apple_ml_path: None,
            services_dir: None,
            launch_agents_dir: None,
        }
    }
}

/// Generates `(Info.plist, document.wflow)` XML for a macOS Finder Quick Action `.workflow`.
#[must_use]
pub fn generate_quick_action_files(name: &str, recipe_path: &str) -> (String, String) {
    let safe = xml_escape(&single_line(name));
    let info_plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>NSServices</key>
  <array>
    <dict>
      <key>NSMenuItem</key>
      <dict><key>default</key><string>{safe}</string></dict>
      <key>NSMessage</key><string>runWorkflowAsService</string>
      <key>NSSendFileTypes</key><array><string>public.item</string></array>
    </dict>
  </array>
</dict>
</plist>
"#
    );
    let recipe_sh = shell_single_quote(recipe_path);
    let script = xml_escape(&format!(
        "export PATH=\"/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin:$PATH\"\nfor f in \"$@\"; do\n  dir=$(dirname \"$f\")\n  export2 run {recipe_sh} \"$f\" -o \"$dir/exported\"\ndone\nosascript -e 'display notification \"Export complete\" with title \"Export2\"'\n"
    ));
    let doc_wflow = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>AMApplicationBuild</key><string>523</string>
  <key>actions</key>
  <array>
    <dict>
      <key>action</key>
      <dict>
        <key>ActionName</key><string>Run Shell Script</string>
        <key>ActionParameters</key>
        <dict>
          <key>COMMAND_STRING</key><string>{script}</string>
          <key>inputMethod</key><integer>1</integer>
          <key>shell</key><string>/bin/zsh</string>
        </dict>
      </dict>
    </dict>
  </array>
  <key>workflowMetaData</key>
  <dict>
    <key>serviceApplicationPath</key><string>/System/Library/CoreServices/Finder.app</string>
    <key>serviceInputTypeIdentifier</key><string>com.apple.Automator.fileSystemObject</string>
    <key>workflowTypeIdentifier</key><string>com.apple.Automator.servicesMenu</string>
  </dict>
</dict>
</plist>
"#
    );
    (info_plist, doc_wflow)
}

/// Generates a macOS `launchd` `LaunchAgent` `.plist` using `WatchPaths` for reboot-persistent
/// background folder automation.
#[must_use]
pub fn generate_launch_agent_plist(
    name: &str,
    recipe_path: &str,
    watch_dir: &str,
    output_dir: &str,
) -> String {
    let raw_slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let trimmed_slug = raw_slug.trim_matches('-');
    let slug = if trimmed_slug.is_empty() { "default" } else { trimmed_slug };
    let label = format!("dev.export2.watch.{slug}");
    let watch_x = xml_escape(watch_dir);
    let cmd_x = xml_escape(&format!(
        "export PATH=\"/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin:$PATH\"; export2 run {} {} -o {}",
        shell_single_quote(recipe_path),
        shell_single_quote(watch_dir),
        shell_single_quote(output_dir),
    ));
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{label}</string>
  <key>ProgramArguments</key>
  <array>
    <string>/bin/zsh</string>
    <string>-lc</string>
    <string>{cmd_x}</string>
  </array>
  <key>WatchPaths</key>
  <array>
    <string>{watch_x}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>StandardOutPath</key>
  <string>/tmp/{label}.out.log</string>
  <key>StandardErrorPath</key>
  <string>/tmp/{label}.err.log</string>
</dict>
</plist>
"#
    )
}

/// Generates an executable Raycast Script Command (`.sh`) wired to an Export2 recipe.
#[must_use]
pub fn generate_raycast_script(name: &str, recipe_path: &str, output_dir: &str) -> String {
    let title = single_line(name);
    let recipe_sh = shell_single_quote(recipe_path);
    let out_sh = shell_single_quote(output_dir);
    format!(
        r#"#!/bin/zsh

# Required parameters:
# @raycast.schemaVersion 1
# @raycast.title Export2: {title}
# @raycast.mode compact

# Optional parameters:
# @raycast.icon ⚡
# @raycast.packageName Export2
# @raycast.argument1 {{ "type": "text", "placeholder": "Input file or folder (default: Finder selection)", "optional": true }}

export PATH="/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin:$PATH"
TARGET="${{1:-}}"

if [[ -z "$TARGET" ]]; then
  TARGET=$(osascript -e 'tell application "Finder" to POSIX path of (selection as alias)' 2>/dev/null || true)
fi

if [[ -z "$TARGET" ]]; then
  echo "Select a file in Finder or pass a path"
  exit 1
fi

export2 run {recipe_sh} "$TARGET" -o {out_sh}
printf 'Exported %s -> %s\n' "$(basename "$TARGET")" {out_sh}
"#
    )
}

/// Generates a macOS Finder Folder Action `AppleScript` (`.applescript`).
#[must_use]
pub fn generate_folder_action_applescript(name: &str, recipe_path: &str, output_dir: &str) -> String {
    let safe_comment = single_line(name);
    let safe_name = applescript_escape(&safe_comment);
    let safe_recipe = applescript_escape(recipe_path);
    let safe_out = applescript_escape(output_dir);
    format!(
        r#"-- Export2 Finder Folder Action: {safe_comment}
-- Place in ~/Library/Scripts/Folder Action Scripts/ and attach via Folder Actions Setup.app

on adding folder items to this_folder after receiving added_items
  repeat with item_alias in added_items
    set posix_item to POSIX path of item_alias
    set cmd to "export PATH=/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin:$PATH; export2 run " & quoted form of "{safe_recipe}" & " " & quoted form of posix_item & " -o " & quoted form of "{safe_out}"
    do shell script cmd
  end repeat
  display notification "Processed " & (count of added_items) & " file(s)" with title "Export2: {safe_name}"
end adding folder items to
"#
    )
}

/// Generates an Apple Shortcuts "Run Shell Script" snippet that transforms files or clipboard.
#[must_use]
pub fn generate_shortcuts_snippet(name: &str, recipe_path: &str) -> String {
    let title = single_line(name);
    let recipe_sh = shell_single_quote(recipe_path);
    format!(
        r#"# Apple Shortcuts -> Add Action "Run Shell Script" (Shell: /bin/zsh, Pass Input: as arguments)
# Shortcut name: Export2: {title}
export PATH="/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin:$PATH"
for f in "$@"; do
  out_dir="$(dirname "$f")/exported"
  export2 run {recipe_sh} "$f" -o "$out_dir"
done
"#
    )
}

fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn single_line(input: &str) -> String {
    input.replace(['\r', '\n'], " ").trim().to_owned()
}

fn shell_single_quote(input: &str) -> String {
    format!("'{}'", input.replace('\'', "'\\''"))
}

fn applescript_escape(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\r', '\n'], " ")
}

// ---------------------------------------------------------------------------
// Native macOS Runtime Bridges (sips, afconvert, qlmanage, Finder, Clipboard)
// ---------------------------------------------------------------------------

/// Decodes an Apple-native raster format (`heic`, `jp2`, etc.) into PNG bytes using macOS `sips`.
#[cfg(target_os = "macos")]
pub fn sips_decode_to_png(bytes: &[u8], ext: &str) -> Result<Vec<u8>> {
    use std::process::Command;
    let stamp = unique_tmp_stem("sips_dec");
    let in_path = std::env::temp_dir().join(format!("{stamp}.{ext}"));
    let out_path = std::env::temp_dir().join(format!("{stamp}.png"));
    std::fs::write(&in_path, bytes).map_err(|e| Error::codec("sips", e.to_string()))?;
    let output = Command::new("/usr/bin/sips")
        .args(["-s", "format", "png"])
        .arg(&in_path)
        .arg("--out")
        .arg(&out_path)
        .output();
    let _ = std::fs::remove_file(&in_path);
    let out = output.map_err(|e| Error::codec("sips", e.to_string()))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&out_path);
        return Err(Error::codec(
            "sips",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    let png = std::fs::read(&out_path).map_err(|e| Error::codec("sips", e.to_string()))?;
    let _ = std::fs::remove_file(&out_path);
    Ok(png)
}

/// Stub on non-macOS targets (including `wasm32`).
#[cfg(not(target_os = "macos"))]
pub fn sips_decode_to_png(_bytes: &[u8], _ext: &str) -> Result<Vec<u8>> {
    Err(Error::codec(
        "sips",
        "native sips decoding requires macOS (using pure-Rust fallback)",
    ))
}

/// Encodes PNG bytes into an Apple-native raster format (`heic`, `jp2`) using macOS `sips`.
#[cfg(target_os = "macos")]
pub fn sips_encode_from_png(png: &[u8], target_format: &str) -> Result<Vec<u8>> {
    use std::process::Command;
    let stamp = unique_tmp_stem("sips_enc");
    let in_path = std::env::temp_dir().join(format!("{stamp}.png"));
    let out_path = std::env::temp_dir().join(format!("{stamp}.{target_format}"));
    std::fs::write(&in_path, png).map_err(|e| Error::codec("sips", e.to_string()))?;
    let sips_fmt = match target_format {
        "heic" | "heif" => "heic",
        "jp2" => "jp2",
        other => other,
    };
    let output = Command::new("/usr/bin/sips")
        .args(["-s", "format", sips_fmt])
        .arg(&in_path)
        .arg("--out")
        .arg(&out_path)
        .output();
    let _ = std::fs::remove_file(&in_path);
    let out = output.map_err(|e| Error::codec("sips", e.to_string()))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&out_path);
        return Err(Error::codec(
            "sips",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    let encoded = std::fs::read(&out_path).map_err(|e| Error::codec("sips", e.to_string()))?;
    let _ = std::fs::remove_file(&out_path);
    Ok(encoded)
}

/// Stub on non-macOS targets (including `wasm32`).
#[cfg(not(target_os = "macos"))]
pub fn sips_encode_from_png(_png: &[u8], _target_format: &str) -> Result<Vec<u8>> {
    Err(Error::codec(
        "sips",
        "native sips encoding requires macOS",
    ))
}

/// Decodes M4A/FLAC/CAF audio bytes into PCM WAV bytes using macOS `afconvert`.
#[cfg(target_os = "macos")]
pub fn afconvert_decode_to_wav(bytes: &[u8], ext: &str) -> Result<Vec<u8>> {
    use std::process::Command;
    let stamp = unique_tmp_stem("afconv_dec");
    let in_path = std::env::temp_dir().join(format!("{stamp}.{ext}"));
    let out_path = std::env::temp_dir().join(format!("{stamp}.wav"));
    std::fs::write(&in_path, bytes).map_err(|e| Error::codec("afconvert", e.to_string()))?;
    let output = Command::new("/usr/bin/afconvert")
        .args(["-f", "WAVE", "-d", "LEI16"])
        .arg(&in_path)
        .arg(&out_path)
        .output();
    let _ = std::fs::remove_file(&in_path);
    let out = output.map_err(|e| Error::codec("afconvert", e.to_string()))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&out_path);
        return Err(Error::codec(
            "afconvert",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    let wav = std::fs::read(&out_path).map_err(|e| Error::codec("afconvert", e.to_string()))?;
    let _ = std::fs::remove_file(&out_path);
    Ok(wav)
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn afconvert_decode_to_wav(_bytes: &[u8], _ext: &str) -> Result<Vec<u8>> {
    Err(Error::codec(
        "afconvert",
        "native afconvert decoding requires macOS",
    ))
}

/// Encodes PCM WAV bytes into M4A (AAC) or FLAC using macOS `afconvert`.
#[cfg(target_os = "macos")]
pub fn afconvert_encode_from_wav(wav: &[u8], target_ext: &str) -> Result<Vec<u8>> {
    use std::process::Command;
    let stamp = unique_tmp_stem("afconv_enc");
    let in_path = std::env::temp_dir().join(format!("{stamp}.wav"));
    let out_path = std::env::temp_dir().join(format!("{stamp}.{target_ext}"));
    std::fs::write(&in_path, wav).map_err(|e| Error::codec("afconvert", e.to_string()))?;
    let (file_fmt, data_fmt) = match target_ext {
        "m4a" => ("m4af", "aac"),
        "flac" => ("flac", "flac"),
        _ => ("caff", "BEI16"),
    };
    let output = Command::new("/usr/bin/afconvert")
        .args(["-f", file_fmt, "-d", data_fmt])
        .arg(&in_path)
        .arg(&out_path)
        .output();
    let _ = std::fs::remove_file(&in_path);
    let out = output.map_err(|e| Error::codec("afconvert", e.to_string()))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&out_path);
        return Err(Error::codec(
            "afconvert",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    let encoded =
        std::fs::read(&out_path).map_err(|e| Error::codec("afconvert", e.to_string()))?;
    let _ = std::fs::remove_file(&out_path);
    Ok(encoded)
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn afconvert_encode_from_wav(_wav: &[u8], _target_ext: &str) -> Result<Vec<u8>> {
    Err(Error::codec(
        "afconvert",
        "native afconvert encoding requires macOS",
    ))
}

/// Generates a macOS `QuickLook` PNG thumbnail for any local file using `qlmanage -t`.
#[cfg(target_os = "macos")]
pub fn quicklook_thumbnail_png(path: &Path, max_size: u32) -> Result<Vec<u8>> {
    use std::process::Command;
    let out_dir = std::env::temp_dir().join(unique_tmp_stem("qlthumb"));
    std::fs::create_dir_all(&out_dir).map_err(|e| Error::codec("qlmanage", e.to_string()))?;
    let size_str = max_size.clamp(64, 2048).to_string();
    let status = Command::new("/usr/bin/qlmanage")
        .args(["-t", "-s", &size_str, "-o"])
        .arg(&out_dir)
        .arg(path)
        .output()
        .map_err(|e| Error::codec("qlmanage", e.to_string()))?;
    if !status.status.success() {
        let _ = std::fs::remove_dir_all(&out_dir);
        return Err(Error::codec("qlmanage", "QuickLook thumbnail generation failed"));
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("asset");
    let expected = out_dir.join(format!("{file_name}.png"));
    let bytes = std::fs::read(&expected).map_err(|e| Error::codec("qlmanage", e.to_string()))?;
    let _ = std::fs::remove_dir_all(&out_dir);
    Ok(bytes)
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn quicklook_thumbnail_png(_path: &Path, _max_size: u32) -> Result<Vec<u8>> {
    Err(Error::codec("qlmanage", "QuickLook requires macOS"))
}

/// Reveals a file or directory in macOS Finder (`open -R`).
#[cfg(target_os = "macos")]
pub fn reveal_in_finder(path: &Path) -> Result<()> {
    let status = std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(path)
        .status()
        .map_err(|e| Error::codec("finder", e.to_string()))?;
    if !status.success() {
        return Err(Error::codec("finder", "failed to reveal path in Finder"));
    }
    Ok(())
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn reveal_in_finder(_path: &Path) -> Result<()> {
    Err(Error::codec("finder", "Finder reveal requires macOS"))
}

/// Sends a native macOS Notification Center alert via `osascript`.
#[cfg(target_os = "macos")]
pub fn send_notification(title: &str, body: &str) -> Result<()> {
    let esc_title = title.replace(['\\', '"'], "");
    let esc_body = body.replace(['\\', '"'], "");
    let script = format!("display notification \"{esc_body}\" with title \"{esc_title}\"");
    let status = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .status()
        .map_err(|e| Error::codec("notification", e.to_string()))?;
    if !status.success() {
        return Err(Error::codec("notification", "osascript notification failed"));
    }
    Ok(())
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn send_notification(_title: &str, _body: &str) -> Result<()> {
    Ok(())
}

/// Applies a macOS Finder tag (e.g. `"Exported"` or `"Blue"`) via `xattr`.
#[cfg(target_os = "macos")]
pub fn tag_finder_file(path: &Path, tag: &str) -> Result<()> {
    let esc = xml_escape(tag);
    let plist = format!(
        "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\"><plist version=\"1.0\"><array><string>{esc}</string></array></plist>"
    );
    let status = std::process::Command::new("/usr/bin/xattr")
        .args(["-w", "com.apple.metadata:_kMDItemUserTags", &plist])
        .arg(path)
        .status()
        .map_err(|e| Error::codec("xattr", e.to_string()))?;
    if !status.success() {
        return Err(Error::codec("xattr", "failed to set Finder tag"));
    }
    Ok(())
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn tag_finder_file(_path: &Path, _tag: &str) -> Result<()> {
    Ok(())
}

/// Reads an image from the macOS pasteboard as PNG bytes via `osascript`.
#[cfg(target_os = "macos")]
pub fn read_clipboard_png() -> Result<Vec<u8>> {
    let tmp = std::env::temp_dir().join(format!("{}.png", unique_tmp_stem("clip_in")));
    let script = format!(
        "set outPath to POSIX file \"{}\"\nset imgData to the clipboard as «class PNGf»\nset fRef to open for access outPath with write permission\nset eof fRef to 0\nwrite imgData to fRef\nclose access fRef",
        tmp.display()
    );
    let output = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| Error::codec("clipboard", e.to_string()))?;
    if !output.status.success() {
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::codec(
            "clipboard",
            "no PNG image found on macOS clipboard",
        ));
    }
    let bytes = std::fs::read(&tmp).map_err(|e| Error::codec("clipboard", e.to_string()))?;
    let _ = std::fs::remove_file(&tmp);
    Ok(bytes)
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn read_clipboard_png() -> Result<Vec<u8>> {
    Err(Error::codec("clipboard", "macOS clipboard bridge requires macOS"))
}

/// Copies PNG bytes or UTF-8 text to the macOS pasteboard.
#[cfg(target_os = "macos")]
pub fn write_clipboard(bytes: &[u8], is_text: bool) -> Result<()> {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    if is_text {
        let mut child = Command::new("/usr/bin/pbcopy")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| Error::codec("pbcopy", e.to_string()))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(bytes)
                .map_err(|e| Error::codec("pbcopy", e.to_string()))?;
        }
        let _ = child.wait();
        return Ok(());
    }
    let tmp = std::env::temp_dir().join(format!("{}.png", unique_tmp_stem("clip_out")));
    std::fs::write(&tmp, bytes).map_err(|e| Error::codec("clipboard", e.to_string()))?;
    let script = format!("set the clipboard to (read (POSIX file \"{}\") as «class PNGf»)", tmp.display());
    let output = Command::new("/usr/bin/osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| Error::codec("clipboard", e.to_string()))?;
    let _ = std::fs::remove_file(&tmp);
    if !output.status.success() {
        return Err(Error::codec("clipboard", "failed writing PNG to macOS clipboard"));
    }
    Ok(())
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn write_clipboard(_bytes: &[u8], _is_text: bool) -> Result<()> {
    Err(Error::codec("clipboard", "macOS clipboard bridge requires macOS"))
}

#[cfg(target_os = "macos")]
fn unique_tmp_stem(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("export2_{prefix}_{}_{n}", std::process::id())
}

// ---------------------------------------------------------------------------
// Apple Vision & Apple Neural Engine (ANE) Core ML Bridges
// ---------------------------------------------------------------------------

/// Locates the compiled Swift `export2-apple-ml` binary on macOS.
#[cfg(target_os = "macos")]
#[must_use]
pub fn find_apple_ml_bin() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    if let Ok(explicit) = std::env::var("EXPORT2_APPLE_ML_BIN") {
        let p = PathBuf::from(explicit);
        if p.exists() {
            return Some(p);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("export2-apple-ml"));
        if let Some(target_dir) = dir.parent() {
            candidates.push(target_dir.join("release/export2-apple-ml"));
            candidates.push(target_dir.join("debug/export2-apple-ml"));
        }
        if let Some(root) = dir.parent().and_then(Path::parent) {
            candidates.push(root.join("target/release/export2-apple-ml"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("target/release/export2-apple-ml"));
        candidates.push(cwd.join("../../target/release/export2-apple-ml"));
    }
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(PathBuf::from(home).join(".local/bin/export2-apple-ml"));
    }
    candidates.push(PathBuf::from("/opt/homebrew/bin/export2-apple-ml"));
    candidates.push(PathBuf::from("/usr/local/bin/export2-apple-ml"));
    candidates.into_iter().find(|p| p.exists())
}

/// Probes Apple Vision & ANE Core ML capabilities via `export2-apple-ml`.
#[cfg(target_os = "macos")]
pub fn apple_ml_probe() -> Result<AppleMlProbe> {
    let bin = find_apple_ml_bin()
        .ok_or_else(|| Error::codec("apple-ml", "export2-apple-ml helper not found"))?;
    let out = std::process::Command::new(bin)
        .arg("probe")
        .output()
        .map_err(|e| Error::codec("apple-ml", e.to_string()))?;
    if !out.status.success() {
        return Err(Error::codec(
            "apple-ml",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| Error::codec("apple-ml", e.to_string()))
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn apple_ml_probe() -> Result<AppleMlProbe> {
    Err(Error::codec("apple-ml", "Apple Vision / ANE requires macOS"))
}

/// Runs Apple Vision `VNGenerateForegroundInstanceMaskRequest` subject cutout on PNG bytes.
#[cfg(target_os = "macos")]
pub fn vision_cutout_png(png: &[u8]) -> Result<Vec<u8>> {
    run_apple_ml_image_op(png, &["cutout"])
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn vision_cutout_png(_png: &[u8]) -> Result<Vec<u8>> {
    Err(Error::codec("vision", "Apple Vision cutout requires macOS"))
}

/// Runs Apple Vision face + attention saliency smart crop on PNG bytes.
#[cfg(target_os = "macos")]
pub fn vision_smart_crop_png(png: &[u8], ratio_w: u32, ratio_h: u32, width: u32) -> Result<Vec<u8>> {
    let rw = ratio_w.to_string();
    let rh = ratio_h.to_string();
    let w = width.to_string();
    run_apple_ml_image_op_tail(png, "smart-crop", &[&rw, &rh, &w])
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn vision_smart_crop_png(_png: &[u8], _ratio_w: u32, _ratio_h: u32, _width: u32) -> Result<Vec<u8>> {
    Err(Error::codec("vision", "Apple Vision smart-crop requires macOS"))
}

/// Runs Apple Vision face & OCR text privacy blur redaction on PNG bytes.
#[cfg(target_os = "macos")]
pub fn vision_redact_png(png: &[u8], faces: bool, text: bool, blur_radius: f32) -> Result<Vec<u8>> {
    let rad = format!("{blur_radius:.1}");
    let mut tail: Vec<&str> = Vec::new();
    if faces {
        tail.push("--faces");
    }
    if text {
        tail.push("--text");
    }
    tail.push("--radius");
    tail.push(&rad);
    run_apple_ml_image_op_tail(png, "redact", &tail)
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn vision_redact_png(_png: &[u8], _faces: bool, _text: bool, _blur_radius: f32) -> Result<Vec<u8>> {
    Err(Error::codec("vision", "Apple Vision redact requires macOS"))
}

/// Runs Apple Vision `VNDetectDocumentSegmentationRequest` perspective deskew on PNG bytes.
#[cfg(target_os = "macos")]
pub fn vision_deskew_png(png: &[u8]) -> Result<Vec<u8>> {
    run_apple_ml_image_op(png, &["deskew"])
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn vision_deskew_png(_png: &[u8]) -> Result<Vec<u8>> {
    Err(Error::codec("vision", "Apple Vision deskew requires macOS"))
}

/// Runs Apple Vision `VNRecognizeTextRequest` OCR on PNG bytes.
#[cfg(target_os = "macos")]
pub fn vision_ocr_png(png: &[u8]) -> Result<VisionOcrResult> {
    let bin = find_apple_ml_bin()
        .ok_or_else(|| Error::codec("vision", "export2-apple-ml helper not found"))?;
    let in_path = std::env::temp_dir().join(format!("{}.png", unique_tmp_stem("ocr")));
    std::fs::write(&in_path, png).map_err(|e| Error::codec("vision", e.to_string()))?;
    let out = std::process::Command::new(bin)
        .arg("ocr")
        .arg(&in_path)
        .output();
    let _ = std::fs::remove_file(&in_path);
    let out = out.map_err(|e| Error::codec("vision", e.to_string()))?;
    if !out.status.success() {
        return Err(Error::codec(
            "vision",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| Error::codec("vision", e.to_string()))
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn vision_ocr_png(_png: &[u8]) -> Result<VisionOcrResult> {
    Err(Error::codec("vision", "Apple Vision OCR requires macOS"))
}

/// Runs Apple Vision `VNClassifyImageRequest` semantic classification on PNG bytes.
#[cfg(target_os = "macos")]
pub fn vision_classify_png(png: &[u8], top_n: usize) -> Result<VisionClassifyResult> {
    let bin = find_apple_ml_bin()
        .ok_or_else(|| Error::codec("vision", "export2-apple-ml helper not found"))?;
    let in_path = std::env::temp_dir().join(format!("{}.png", unique_tmp_stem("cls")));
    std::fs::write(&in_path, png).map_err(|e| Error::codec("vision", e.to_string()))?;
    let out = std::process::Command::new(bin)
        .arg("classify")
        .arg(&in_path)
        .arg(top_n.max(1).to_string())
        .output();
    let _ = std::fs::remove_file(&in_path);
    let out = out.map_err(|e| Error::codec("vision", e.to_string()))?;
    if !out.status.success() {
        return Err(Error::codec(
            "vision",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| Error::codec("vision", e.to_string()))
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn vision_classify_png(_png: &[u8], _top_n: usize) -> Result<VisionClassifyResult> {
    Err(Error::codec("vision", "Apple Vision classify requires macOS"))
}

/// Runs a Core ML `.mlpackage` / `.mlmodelc` model on the Apple Neural Engine (`ANE`).
#[cfg(target_os = "macos")]
pub fn ane_infer_png(model: &str, png: &[u8], compute: &str) -> Result<(Vec<u8>, AneInferResult)> {
    let bin = find_apple_ml_bin()
        .ok_or_else(|| Error::codec("coreml", "export2-apple-ml helper not found"))?;
    let stem = unique_tmp_stem("ane");
    let in_path = std::env::temp_dir().join(format!("{stem}_in.png"));
    let out_path = std::env::temp_dir().join(format!("{stem}_out.png"));
    std::fs::write(&in_path, png).map_err(|e| Error::codec("coreml", e.to_string()))?;
    let output = std::process::Command::new(bin)
        .arg("ane-infer")
        .arg(model)
        .arg(&in_path)
        .arg(&out_path)
        .arg(compute)
        .output();
    let _ = std::fs::remove_file(&in_path);
    let out = output.map_err(|e| Error::codec("coreml", e.to_string()))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&out_path);
        return Err(Error::codec(
            "coreml",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    let meta: AneInferResult =
        serde_json::from_slice(&out.stdout).map_err(|e| Error::codec("coreml", e.to_string()))?;
    let out_bytes = std::fs::read(&out_path).map_err(|e| Error::codec("coreml", e.to_string()))?;
    let _ = std::fs::remove_file(&out_path);
    Ok((out_bytes, meta))
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
pub fn ane_infer_png(_model: &str, _png: &[u8], _compute: &str) -> Result<(Vec<u8>, AneInferResult)> {
    Err(Error::codec("coreml", "Apple Neural Engine Core ML requires macOS"))
}

/// Hardware-accelerated zero-FFmpeg macOS `AVFoundation` / `VideoToolbox` transcode helper
/// via `export2-apple-ml video-transcode`.
#[cfg(target_os = "macos")]
#[expect(clippy::too_many_arguments, reason = "mirrors AVFoundation export session parameters")]
pub fn avfoundation_transcode_video(
    input_bytes: &[u8],
    source_ext: &str,
    target_ext: &str,
    codec: &str,
    start_secs: Option<f64>,
    duration_secs: Option<f64>,
    mute: bool,
    faststart: bool,
) -> Result<Vec<u8>> {
    let bin = find_apple_ml_bin()
        .ok_or_else(|| Error::codec("avfoundation", "export2-apple-ml helper not found"))?;
    let stem = unique_tmp_stem("avf");
    let in_path = std::env::temp_dir().join(format!("{stem}_in.{source_ext}"));
    let out_path = std::env::temp_dir().join(format!("{stem}_out.{target_ext}"));
    std::fs::write(&in_path, input_bytes).map_err(|e| Error::codec("avfoundation", e.to_string()))?;
    let mut cmd = std::process::Command::new(bin);
    cmd.arg("video-transcode")
        .arg(&in_path)
        .arg(&out_path)
        .args(["--codec", codec]);
    if let Some(s) = start_secs {
        cmd.args(["--start", &format!("{s:.3}")]);
    }
    if let Some(d) = duration_secs {
        cmd.args(["--duration", &format!("{d:.3}")]);
    }
    if mute {
        cmd.arg("--mute");
    }
    if faststart {
        cmd.arg("--faststart");
    }
    let output = cmd.output();
    let _ = std::fs::remove_file(&in_path);
    let out = output.map_err(|e| Error::codec("avfoundation", e.to_string()))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&out_path);
        return Err(Error::codec(
            "avfoundation",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    let result = std::fs::read(&out_path).map_err(|e| Error::codec("avfoundation", e.to_string()))?;
    let _ = std::fs::remove_file(&out_path);
    Ok(result)
}

/// Stub on non-macOS targets.
#[cfg(not(target_os = "macos"))]
#[expect(clippy::too_many_arguments, reason = "mirrors AVFoundation export session parameters")]
pub fn avfoundation_transcode_video(
    _input_bytes: &[u8],
    _source_ext: &str,
    _target_ext: &str,
    _codec: &str,
    _start_secs: Option<f64>,
    _duration_secs: Option<f64>,
    _mute: bool,
    _faststart: bool,
) -> Result<Vec<u8>> {
    Err(Error::codec(
        "avfoundation",
        "Apple AVFoundation video transcode requires macOS",
    ))
}

#[cfg(target_os = "macos")]
fn run_apple_ml_image_op(png: &[u8], cmd: &[&str]) -> Result<Vec<u8>> {
    run_apple_ml_image_op_tail(png, cmd[0], &cmd[1..])
}

#[cfg(target_os = "macos")]
fn run_apple_ml_image_op_tail(png: &[u8], subcmd: &str, tail: &[&str]) -> Result<Vec<u8>> {
    let bin = find_apple_ml_bin()
        .ok_or_else(|| Error::codec("apple-ml", "export2-apple-ml helper not found"))?;
    let stem = unique_tmp_stem(subcmd);
    let in_path = std::env::temp_dir().join(format!("{stem}_in.png"));
    let out_path = std::env::temp_dir().join(format!("{stem}_out.png"));
    std::fs::write(&in_path, png).map_err(|e| Error::codec("apple-ml", e.to_string()))?;
    let output = std::process::Command::new(bin)
        .arg(subcmd)
        .arg(&in_path)
        .arg(&out_path)
        .args(tail)
        .output();
    let _ = std::fs::remove_file(&in_path);
    let out = output.map_err(|e| Error::codec("apple-ml", e.to_string()))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&out_path);
        return Err(Error::codec(
            "apple-ml",
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    let result = std::fs::read(&out_path).map_err(|e| Error::codec("apple-ml", e.to_string()))?;
    let _ = std::fs::remove_file(&out_path);
    Ok(result)
}
