import { useEffect, useState } from "react";
import { Badge, Button } from "@export2/ui";
import { previewPipeline } from "../api";
import type { FanoutBranch, Format, Operation, QueuedAsset } from "../types";
import { CloseIcon, ExportIcon, SparklesIcon } from "./Icons";

interface MatrixRow {
  key: string;
  assetName: string;
  branchLabel: string;
  sourceFormat: Format;
  targetFormat: Format;
  inputBytes: number;
  outputBytes: number | null;
  elapsedMs: number | null;
  engine: string;
  status: "pending" | "ok" | "error";
  error?: string;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function BatchMatrixModal({
  open,
  onClose,
  assets,
  ops,
  targetFormat,
  quality,
  fanoutBranches,
  onDownloadZip,
}: {
  open: boolean;
  onClose: () => void;
  assets: QueuedAsset[];
  ops: Operation[];
  targetFormat: Format;
  quality: number;
  fanoutBranches: FanoutBranch[];
  onDownloadZip: () => void;
}) {
  const [rows, setRows] = useState<MatrixRow[]>([]);
  const [running, setRunning] = useState(false);

  useEffect(() => {
    if (!open) return;
    const branches: { label: string; format: Format; quality: number; width?: number | null }[] = [
      { label: "Primary", format: targetFormat, quality },
      ...fanoutBranches.map((b) => ({
        label: b.label,
        format: b.format,
        quality: b.quality ?? quality,
        width: b.width,
      })),
    ];

    const initial: MatrixRow[] = [];
    for (const asset of assets) {
      for (const b of branches) {
        const effTarget = asset.inspection.export_targets.includes(b.format)
          ? b.format
          : (asset.inspection.export_targets[0] ?? asset.inspection.format);
        initial.push({
          key: `${asset.id}::${b.label}`,
          assetName: asset.name,
          branchLabel: b.label,
          sourceFormat: asset.inspection.format,
          targetFormat: effTarget,
          inputBytes: asset.inspection.byte_size,
          outputBytes: null,
          elapsedMs: null,
          engine: "pending",
          status: "pending",
        });
      }
    }
    setRows(initial);

    let cancelled = false;
    setRunning(true);
    void (async () => {
      for (const asset of assets) {
        for (const b of branches) {
          if (cancelled) return;
          const rowKey = `${asset.id}::${b.label}`;
          const effTarget = asset.inspection.export_targets.includes(b.format)
            ? b.format
            : (asset.inspection.export_targets[0] ?? asset.inspection.format);
          const branchOps: Operation[] = b.width
            ? [...ops, { op: "resize", width: b.width, height: null, mode: "fit" }]
            : ops;
          try {
            const res = await previewPipeline({
              bytesBase64: asset.bytesBase64,
              filePath: asset.filePath,
              fileName: asset.name,
              ops: branchOps,
              targetFormat: effTarget,
              quality: b.quality,
            });
            if (cancelled) return;
            setRows((prev) =>
              prev.map((r) =>
                r.key === rowKey
                  ? {
                      ...r,
                      outputBytes: res.after.byte_size,
                      elapsedMs: res.elapsedMs,
                      engine: res.engineUsed ?? "export2-wasm",
                      status: "ok",
                    }
                  : r,
              ),
            );
          } catch (err) {
            if (cancelled) return;
            setRows((prev) =>
              prev.map((r) =>
                r.key === rowKey
                  ? {
                      ...r,
                      status: "error",
                      engine: "error",
                      error: err instanceof Error ? err.message : String(err),
                    }
                  : r,
              ),
            );
          }
        }
      }
      if (!cancelled) setRunning(false);
    })();

    return () => {
      cancelled = true;
    };
  }, [open, assets, ops, targetFormat, quality, fanoutBranches]);

  if (!open) return null;

  const totalIn = rows.reduce((s, r) => s + r.inputBytes, 0);
  const totalOut = rows.reduce((s, r) => s + (r.outputBytes ?? 0), 0);
  const doneCount = rows.filter((r) => r.status === "ok").length;
  const totalDelta =
    totalIn > 0 && doneCount > 0 ? Math.round(((totalOut - totalIn) / totalIn) * 100) : 0;

  return (
    <div
      className="cmdk-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Live Batch Matrix Dry-Run"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="fmatrix-panel" style={{ maxWidth: 880 }}>
        <div className="fmatrix-head">
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <SparklesIcon size={15} style={{ color: "var(--e2-accent)" }} />
            <span style={{ fontWeight: 650, fontSize: 14 }}>Batch Matrix Preview</span>
            <Badge tone="accent">
              {doneCount}/{rows.length} outputs
            </Badge>
            {doneCount > 0 && (
              <Badge tone={totalDelta <= 0 ? "ok" : "neutral"}>
                {formatBytes(totalIn)} {"->"} {formatBytes(totalOut)} ({totalDelta > 0 ? `+${totalDelta}` : totalDelta}%)
              </Badge>
            )}
          </div>
          <div style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
            <Button
              size="sm"
              variant="primary"
              disabled={running || rows.length === 0}
              onClick={() => {
                onDownloadZip();
                onClose();
              }}
            >
              <ExportIcon size={12} /> Download ZIP Bundle
            </Button>
            <Button variant="ghost" size="icon" aria-label="Close batch matrix" onClick={onClose}>
              <CloseIcon size={14} />
            </Button>
          </div>
        </div>

        <div className="bmatrix-wrap">
          {rows.length === 0 ? (
            <div style={{ padding: 28, textAlign: "center", color: "var(--e2-ink-muted)", fontSize: 12.5 }}>
              Add 1 or more assets to preview the live batch output matrix.
            </div>
          ) : (
            <table className="bmatrix-table">
              <thead>
                <tr>
                  <th>Asset</th>
                  <th>Branch</th>
                  <th>Route</th>
                  <th style={{ textAlign: "right" }}>Before</th>
                  <th style={{ textAlign: "right" }}>After</th>
                  <th style={{ textAlign: "right" }}>Delta</th>
                  <th style={{ textAlign: "right" }}>Time</th>
                  <th>Engine</th>
                </tr>
              </thead>
              <tbody>
                {rows.map((r) => {
                  const pct =
                    r.outputBytes != null && r.inputBytes > 0
                      ? Math.round(((r.outputBytes - r.inputBytes) / r.inputBytes) * 100)
                      : null;
                  return (
                    <tr key={r.key}>
                      <td className="mono" style={{ fontWeight: 550 }}>
                        {r.assetName}
                      </td>
                      <td>
                        <Badge tone={r.branchLabel === "Primary" ? "accent" : "neutral"}>
                          {r.branchLabel}
                        </Badge>
                      </td>
                      <td className="mono" style={{ fontSize: 11 }}>
                        {r.sourceFormat.toUpperCase()} {"->"} {r.targetFormat.toUpperCase()}
                      </td>
                      <td className="mono num" style={{ textAlign: "right", color: "var(--e2-ink-muted)" }}>
                        {formatBytes(r.inputBytes)}
                      </td>
                      <td className="mono num" style={{ textAlign: "right", fontWeight: 600 }}>
                        {r.outputBytes != null ? formatBytes(r.outputBytes) : "…"}
                      </td>
                      <td className="mono num" style={{ textAlign: "right" }}>
                        {pct != null ? (
                          <span style={{ color: pct <= 0 ? "var(--e2-ok)" : "var(--e2-ink-secondary)" }}>
                            {pct > 0 ? `+${pct}%` : `${pct}%`}
                          </span>
                        ) : (
                          "…"
                        )}
                      </td>
                      <td className="mono num" style={{ textAlign: "right", color: "var(--e2-ink-muted)" }}>
                        {r.elapsedMs != null ? `${r.elapsedMs}ms` : "…"}
                      </td>
                      <td>
                        <Badge tone={r.status === "ok" ? "ok" : r.status === "error" ? "danger" : "neutral"}>
                          {r.status === "error" ? "err" : r.engine}
                        </Badge>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
        </div>
      </div>
    </div>
  );
}
