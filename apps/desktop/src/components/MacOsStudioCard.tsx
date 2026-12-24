import { useMemo, useState } from "react";
import { Badge, Button, Input, MorphButton } from "@export2/ui";
import { isTauriRuntime } from "../api";
import { CheckIcon, CopyIcon, ExportIcon, SparklesIcon } from "./Icons";

type MacTab = "vision-ane" | "quick-action" | "launch-agent" | "raycast" | "folder-action" | "shortcuts";

function slugify(name: string): string {
  return (
    name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-|-$/g, "") || "pipeline"
  );
}

function downloadTextFile(filename: string, content: string): void {
  const blob = new Blob([content], { type: "text/plain;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1500);
}

export function MacOsStudioCard({
  yamlText,
  watchDir,
  outputDir,
  onNotify,
}: {
  yamlText: string;
  watchDir: string;
  outputDir: string;
  onNotify: (text: string, tone?: "neutral" | "ok" | "error") => void;
}) {
  const [tab, setTab] = useState<MacTab>("vision-ane");
  const [name, setName] = useState("Studio Pipeline");
  const [copied, setCopied] = useState(false);
  const [installing, setInstalling] = useState(false);

  const slug = useMemo(() => slugify(name), [name]);
  const inDir = watchDir.trim() || "~/Desktop/Incoming";
  const outDir = outputDir.trim() || "~/Desktop/Exported";
  const recipePath = `~/.config/export2/recipes/${slug}.yaml`;

  const artifact = useMemo(() => {
    switch (tab) {
      case "vision-ane":
        return {
          filename: `export2-${slug}-apple-ml.sh`,
          badge: "Apple Vision + ANE",
          cliInstall: `export2 macos ane probe`,
          code: `# 1. Probe Apple Silicon Vision & Neural Engine (ANE) + cached .mlmodelc models\nexport2 macos ane probe\n\n# 2. Neural subject cutout (VNGenerateForegroundInstanceMaskRequest)\nexport2 macos vision cutout ./photo.heic -o ./cutout.png\n\n# 3. High-accuracy OCR extraction & face/text privacy redaction\nexport2 macos vision ocr ./receipt.png --json\nexport2 macos vision redact ./screenshot.png -o ./safe.png --faces --text\n\n# 4. Semantic classification + auto-apply top label as macOS Finder Spotlight tag\nexport2 macos vision classify ./photo.jpg --tag\n\n# 5. Run any .mlpackage / .mlmodelc directly on Apple Neural Engine (ANE)\nexport2 macos ane run ~/.config/export2/models/RealESRGAN.mlpackage ./lowres.png -o ./upscaled.png --compute ane\n`,
        };
      case "quick-action":
        return {
          filename: `install-${slug}-quick-action.sh`,
          badge: "Finder Services",
          cliInstall: `export2 macos install-quick-action "${recipePath}" --name "${name}"`,
          code: `# Right-click any file in Finder -> Quick Actions -> ${name}\nexport2 macos install-quick-action "${recipePath}" --name "${name}"\n\n# Or check native macOS sips / afconvert / qlmanage status\nexport2 macos status`,
        };
      case "launch-agent":
        return {
          filename: `dev.export2.watch.${slug}.plist`,
          badge: "launchd WatchPaths",
          cliInstall: `export2 macos install-launch-agent "${recipePath}" "${inDir}" -o "${outDir}" --name "${slug}"`,
          code: `<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n<plist version="1.0">\n<dict>\n  <key>Label</key>\n  <string>dev.export2.watch.${slug}</string>\n  <key>ProgramArguments</key>\n  <array>\n    <string>/bin/zsh</string>\n    <string>-lc</string>\n    <string>export PATH="/opt/homebrew/bin:/usr/local/bin:$HOME/.cargo/bin:$PATH"; export2 run "${recipePath}" "${inDir}" -o "${outDir}"</string>\n  </array>\n  <key>WatchPaths</key>\n  <array>\n    <string>${inDir}</string>\n  </array>\n  <key>RunAtLoad</key>\n  <true/>\n</dict>\n</plist>\n`,
        };
      case "raycast":
        return {
          filename: `export2-${slug}.sh`,
          badge: "Raycast Script",
          cliInstall: `export2 macos raycast-script "${recipePath}" --name "${name}" -o "${outDir}"`,
          code: `#!/bin/zsh\n# @raycast.schemaVersion 1\n# @raycast.title Export2: ${name}\n# @raycast.mode compact\n# @raycast.icon ⚡\n# @raycast.packageName Export2\n# @raycast.argument1 { "type": "text", "placeholder": "Path (default: Finder selection)", "optional": true }\n\nTARGET="\${1:-}"\nif [[ -z "$TARGET" ]]; then\n  TARGET=$(osascript -e 'tell application "Finder" to POSIX path of (selection as alias)' 2>/dev/null || true)\nfi\nexport2 run "${recipePath}" "$TARGET" -o "${outDir}"\necho "Exported $(basename "$TARGET") -> ${outDir}"\n`,
        };
      case "folder-action":
        return {
          filename: `Export2 - ${name}.applescript`,
          badge: "Folder Action",
          cliInstall: `export2 macos folder-action "${recipePath}" --name "${name}" -o "${outDir}"`,
          code: `-- Place in ~/Library/Scripts/Folder Action Scripts/\non adding folder items to this_folder after receiving added_items\n  repeat with item_alias in added_items\n    set posix_item to POSIX path of item_alias\n    do shell script "export2 run " & quoted form of "${recipePath}" & " " & quoted form of posix_item & " -o " & quoted form of "${outDir}"\n  end repeat\n  display notification "Processed " & (count of added_items) & " file(s)" with title "Export2: ${name}"\nend adding folder items to\n`,
        };
      case "shortcuts":
        return {
          filename: `export2-${slug}-shortcuts.sh`,
          badge: "Shortcuts + Clipboard",
          cliInstall: `export2 macos clipboard --format webp --notify`,
          code: `# 1. Convert macOS clipboard image in place + Notification Center alert\nexport2 macos clipboard --format webp --width 1024 --notify\n\n# 2. Render macOS QuickLook PNG preview for any file (Keynote, Pages, HEIC, USDZ)\nexport2 macos quicklook ./deck.key -o ./preview.png --size 1024\n\n# 3. Apply Finder tag + reveal in Finder\nexport2 macos tag ./exported/hero.heic "Exported" --reveal\n`,
        };
    }
  }, [tab, slug, name, recipePath, inDir, outDir]);

  const handleNativeInstall = async () => {
    if (!isTauriRuntime()) {
      downloadTextFile(artifact.filename, artifact.code);
      onNotify(`Downloaded ${artifact.filename}`, "ok");
      return;
    }
    setInstalling(true);
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      if (tab === "quick-action") {
        const dest = await invoke<string>("macos_install_quick_action", { name, yaml: yamlText });
        onNotify(`Installed Quick Action: ${dest}`, "ok");
      } else if (tab === "launch-agent") {
        const dest = await invoke<string>("macos_install_launch_agent", {
          name,
          yaml: yamlText,
          watchDir: inDir,
          outputDir: outDir,
        });
        onNotify(`Installed LaunchAgent: ${dest}`, "ok");
      } else if (tab === "raycast") {
        const dest = await invoke<string>("macos_install_raycast_script", {
          name,
          yaml: yamlText,
          outputDir: outDir,
        });
        onNotify(`Installed Raycast Script: ${dest}`, "ok");
      } else {
        downloadTextFile(artifact.filename, artifact.code);
        onNotify(`Downloaded ${artifact.filename}`, "ok");
      }
    } catch (err) {
      onNotify(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setInstalling(false);
    }
  };

  return (
    <div className="ds-card">
      <div className="ds-demo-title">
        <span style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
          <SparklesIcon size={13} style={{ color: "var(--e2-accent)" }} />
          macOS Integrations
          <Badge tone="accent">{artifact.badge}</Badge>
        </span>
        <div style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
          <Input
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Action name…"
            style={{ width: 150, height: 26, fontSize: 12 }}
          />
          <MorphButton
            size="sm"
            active={copied}
            idleContent={
              <>
                <CopyIcon size={12} /> Copy
              </>
            }
            activeContent={
              <>
                <CheckIcon size={12} /> Copied
              </>
            }
            onClick={() => {
              void navigator.clipboard.writeText(artifact.code);
              setCopied(true);
              window.setTimeout(() => setCopied(false), 1400);
            }}
          />
          <Button size="sm" variant="primary" disabled={installing} onClick={() => void handleNativeInstall()}>
            <ExportIcon size={12} />
            {isTauriRuntime() && (tab === "quick-action" || tab === "launch-agent" || tab === "raycast")
              ? installing
                ? "Installing…"
                : "Install on macOS"
              : `Download ${artifact.filename.split(".").pop()?.toUpperCase()}`}
          </Button>
        </div>
      </div>

      <div className="fmatrix-cats" role="tablist" aria-label="macOS integration type">
        {(
          [
            ["vision-ane", "Vision & ANE ML"],
            ["quick-action", "Finder Quick Action"],
            ["launch-agent", "LaunchAgent (launchd)"],
            ["raycast", "Raycast Script"],
            ["folder-action", "Folder Action"],
            ["shortcuts", "Shortcuts & Clipboard"],
          ] as [MacTab, string][]
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={tab === id}
            className={`rule-tab-chip ${tab === id ? "active" : ""}`}
            onClick={() => setTab(id)}
          >
            {label}
          </button>
        ))}
      </div>

      <pre className="code-box mono" style={{ maxHeight: 220 }}>
        {artifact.code}
      </pre>
    </div>
  );
}
