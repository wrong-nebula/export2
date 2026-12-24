//! Ecosystem & OS scaffolding helpers (`ci-init`, `completions`, `quick-action`).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// Writes a GitHub Actions asset-linting + visual-diff workflow and optional Git pre-commit hook.
pub(crate) fn write_ci_scaffold(root: &Path, with_pre_commit: bool) -> Result<Vec<PathBuf>> {
    let mut created = Vec::new();
    let wf_dir = root.join(".github").join("workflows");
    fs::create_dir_all(&wf_dir)
        .with_context(|| format!("creating {}", wf_dir.display()))?;
    let wf_path = wf_dir.join("export2-assets.yml");
    let wf_content = r"name: Export² Asset Budget & Visual Diff

on:
  pull_request:
    paths:
      - 'assets/**'
      - 'public/**'
      - 'export2*.yaml'

jobs:
  asset-check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: Check creative asset budgets
        run: |
          export2 check ./assets \
            --forbid-hidden-layers \
            --max-width 2048 \
            --max-bytes 524288
";
    fs::write(&wf_path, wf_content)
        .with_context(|| format!("writing {}", wf_path.display()))?;
    created.push(wf_path);

    if with_pre_commit {
        let hook_dir = root.join(".git").join("hooks");
        fs::create_dir_all(&hook_dir)
            .with_context(|| format!("creating {}", hook_dir.display()))?;
        let hook_path = hook_dir.join("pre-commit");
        let hook_content = "#!/bin/sh\nset -e\nif command -v export2 >/dev/null 2>&1; then\n  export2 check ./assets --forbid-hidden-layers --max-width 2048\nfi\n";
        fs::write(&hook_path, hook_content)
            .with_context(|| format!("writing {}", hook_path.display()))?;
        created.push(hook_path);
    }

    Ok(created)
}

/// Prints shell completion scripts for `zsh`, `bash`, or `fish`.
pub(crate) fn completion_script(shell: &str) -> Result<&'static str> {
    match shell.trim().to_ascii_lowercase().as_str() {
        "zsh" => Ok(r"#compdef export2
_export2() {
  local -a commands
  commands=(
    'inspect:Inspect asset dimensions, layers, colors, animations, or 3D materials'
    'convert:Transform and convert a single file with inline flags'
    'run:Execute a YAML/JSON recipe across a file or directory'
    'make:Compile a plain-English goal into a deterministic Export² YAML recipe'
    'check:Lint assets against size, dimension, hidden-layer, animation, or triangle budgets'
    'diff:Perceptual and structural diff between two assets with optional PNG heatmap'
    'atlas:Pack multiple assets into a sprite atlas + JSON manifest'
    'contact-sheet:Render mixed assets into a studio contact sheet grid'
    'gif:Assemble multiple frames into a looping animated GIF'
    'bundle:Package assets and SHA-256 build receipt into a .zip archive'
    'video:Convert MP4/MOV/WebM clips via auto-detected ffmpeg'
    'watch:Watch a folder and run a recipe on new or modified files'
    'watch-all:Run multiple watched-folder rules concurrently'
    'mcp:Start the Export² stdio MCP server for AI agents'
    'ci-init:Scaffold GitHub Actions asset check workflow and pre-commit hook'
    'quick-action:Generate a macOS Finder Quick Action .workflow for a recipe'
    'completions:Print shell completion script (zsh, bash, fish)'
    'init:Write a starter multi-format Export² YAML recipe'
  )
  _describe 'command' commands
}
compdef _export2 export2
"),
        "bash" => Ok(r#"_export2_completions() {
  local cur="${COMP_WORDS[COMP_CWORD]}"
  if [[ ${COMP_CWORD} -eq 1 ]]; then
    COMPREPLY=( $(compgen -W "inspect convert run make check diff atlas contact-sheet gif bundle video watch watch-all mcp ci-init quick-action completions init" -- "${cur}") )
  fi
}
complete -F _export2_completions export2
"#),
        "fish" => Ok(r#"complete -c export2 -f
for cmd in inspect convert run make check diff atlas contact-sheet gif bundle video watch watch-all mcp ci-init quick-action completions init
    complete -c export2 -n "__fish_use_subcommand" -a "$cmd"
end
"#),
        other => bail!("unsupported shell `{other}` (use zsh, bash, or fish)"),
    }
}

/// Generates a macOS Finder Quick Action `.workflow` bundle executing `export2 run` on selected files.
pub(crate) fn write_macos_quick_action(
    recipe_path: &Path,
    name: &str,
    out_dir: &Path,
) -> Result<PathBuf> {
    let abs_recipe = fs::canonicalize(recipe_path).unwrap_or_else(|_| recipe_path.to_path_buf());
    let safe_name = name.replace(['/', ':'], "-");
    let bundle_dir = out_dir.join(format!("{safe_name}.workflow"));
    let contents = bundle_dir.join("Contents");
    fs::create_dir_all(&contents)
        .with_context(|| format!("creating {}", contents.display()))?;

    let info_plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>NSServices</key>
  <array>
    <dict>
      <key>NSMenuItem</key>
      <dict><key>default</key><string>{safe_name}</string></dict>
      <key>NSMessage</key><string>runWorkflowAsService</string>
      <key>NSSendFileTypes</key><array><string>public.item</string></array>
    </dict>
  </array>
</dict>
</plist>
"#
    );

    let recipe_str = abs_recipe.display();
    let script = format!(
        "for f in \"$@\"; do\n  dir=$(dirname \"$f\")\n  export2 run \"{recipe_str}\" \"$f\" -o \"$dir/exported\"\ndone\n"
    );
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

    fs::write(contents.join("Info.plist"), info_plist)?;
    fs::write(contents.join("document.wflow"), doc_wflow)?;
    Ok(bundle_dir)
}

/// Writes a macOS `launchd` `LaunchAgent` `.plist` for reboot-persistent `WatchPaths` automation.
pub(crate) fn write_macos_launch_agent(
    recipe_path: &Path,
    name: &str,
    watch_dir: &Path,
    output_dir: &Path,
    agents_dir: &Path,
) -> Result<PathBuf> {
    let abs_recipe = fs::canonicalize(recipe_path).unwrap_or_else(|_| recipe_path.to_path_buf());
    let abs_watch = fs::canonicalize(watch_dir).unwrap_or_else(|_| watch_dir.to_path_buf());
    let abs_out = fs::canonicalize(output_dir).unwrap_or_else(|_| output_dir.to_path_buf());
    fs::create_dir_all(agents_dir)
        .with_context(|| format!("creating {}", agents_dir.display()))?;
    let slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let file_name = format!("dev.export2.watch.{}.plist", slug.trim_matches('-'));
    let dest = agents_dir.join(file_name);
    let plist = export2_core::generate_launch_agent_plist(
        name,
        &abs_recipe.display().to_string(),
        &abs_watch.display().to_string(),
        &abs_out.display().to_string(),
    );
    fs::write(&dest, plist).with_context(|| format!("writing {}", dest.display()))?;
    Ok(dest)
}

/// Writes a Raycast Script Command `.sh` wired to an Export² recipe.
pub(crate) fn write_macos_raycast_script(
    recipe_path: &Path,
    name: &str,
    output_dir: &Path,
    scripts_dir: &Path,
) -> Result<PathBuf> {
    let abs_recipe = fs::canonicalize(recipe_path).unwrap_or_else(|_| recipe_path.to_path_buf());
    fs::create_dir_all(scripts_dir)
        .with_context(|| format!("creating {}", scripts_dir.display()))?;
    let slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let dest = scripts_dir.join(format!("export2-{}.sh", slug.trim_matches('-')));
    let script = export2_core::generate_raycast_script(
        name,
        &abs_recipe.display().to_string(),
        &output_dir.display().to_string(),
    );
    fs::write(&dest, script).with_context(|| format!("writing {}", dest.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mut perms = fs::metadata(&dest)?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&dest, perms)?;
    }
    Ok(dest)
}

/// Writes a macOS Finder Folder Action `.applescript`.
pub(crate) fn write_macos_folder_action(
    recipe_path: &Path,
    name: &str,
    output_dir: &Path,
    scripts_dir: &Path,
) -> Result<PathBuf> {
    let abs_recipe = fs::canonicalize(recipe_path).unwrap_or_else(|_| recipe_path.to_path_buf());
    fs::create_dir_all(scripts_dir)
        .with_context(|| format!("creating {}", scripts_dir.display()))?;
    let safe_name = name.replace(['/', ':'], "-");
    let dest = scripts_dir.join(format!("Export2 - {safe_name}.applescript"));
    let src = export2_core::generate_folder_action_applescript(
        name,
        &abs_recipe.display().to_string(),
        &output_dir.display().to_string(),
    );
    fs::write(&dest, src).with_context(|| format!("writing {}", dest.display()))?;
    Ok(dest)
}
