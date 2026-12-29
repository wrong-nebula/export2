import { useEffect, useMemo, useState } from "react";
import { Badge, Button, Input } from "@export2/ui";
import { auditAssets } from "../api";
import type { AssetPolicy, AuditReport, QueuedAsset } from "../types";
import { CheckIcon, PlusIcon, SparklesIcon } from "./Icons";

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function AuditView({
  assets,
  onLoadAllSamples,
  onApplyFixedAssets,
  onNotify,
}: {
  assets: QueuedAsset[];
  onLoadAllSamples: () => Promise<void>;
  onApplyFixedAssets: (updates: { name: string; fixedBase64: string }[]) => Promise<void>;
  onNotify: (text: string, tone?: "neutral" | "ok" | "error") => void;
}) {
  const [maxKb, setMaxKb] = useState<string>("50");
  const [maxWidth, setMaxWidth] = useState<string>("1024");
  const [maxHeight, setMaxHeight] = useState<string>("1024");
  const [forbidHidden, setForbidHidden] = useState<boolean>(true);
  const [forbidAnim, setForbidAnim] = useState<boolean>(false);
  const [maxTris, setMaxTris] = useState<string>("50000");
  const [maxPages, setMaxPages] = useState<string>("");
  const [maxRows, setMaxRows] = useState<string>("");
  const [forbidAuthor, setForbidAuthor] = useState<boolean>(true);
  const [forbidPii, setForbidPii] = useState<boolean>(true);
  const [forbidMissingLoc, setForbidMissingLoc] = useState<boolean>(true);
  const [forbidPlaceholderErr, setForbidPlaceholderErr] = useState<boolean>(true);
  const [forbidSecrets, setForbidSecrets] = useState<boolean>(true);
  const [maxVertices, setMaxVertices] = useState<string>("");
  const [maxCoordDecimals, setMaxCoordDecimals] = useState<string>("");
  const [forbidInvalidCoords, setForbidInvalidCoords] = useState<boolean>(true);
  const [minBioQuality, setMinBioQuality] = useState<string>("");
  const [maxAmbiguousPct, setMaxAmbiguousPct] = useState<string>("");
  const [forbidWaterHetatm, setForbidWaterHetatm] = useState<boolean>(true);
  const [maxCadEntities, setMaxCadEntities] = useState<string>("");
  const [maxCadWidthMm, setMaxCadWidthMm] = useState<string>("");
  const [minCadFeatureMm, setMinCadFeatureMm] = useState<string>("");
  const [forbidHipaaPhi, setForbidHipaaPhi] = useState<boolean>(true);
  const [forbidMedAbnormal, setForbidMedAbnormal] = useState<boolean>(false);
  const [forbidDicomPrivate, setForbidDicomPrivate] = useState<boolean>(true);
  const [forbidGameHidden, setForbidGameHidden] = useState<boolean>(true);
  const [forbidGameMissingRefs, setForbidGameMissingRefs] = useState<boolean>(true);
  const [maxGameFrames, setMaxGameFrames] = useState<string>("");
  const [forbidTelemErrors, setForbidTelemErrors] = useState<boolean>(true);
  const [forbidTelemGpsPii, setForbidTelemGpsPii] = useState<boolean>(true);
  const [forbidRobotInvalidJoints, setForbidRobotInvalidJoints] = useState<boolean>(true);

  const [busy, setBusy] = useState(false);
  const [fixing, setFixing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [report, setReport] = useState<AuditReport | null>(null);

  const eligible = useMemo(
    () => assets.filter((a) => Boolean(a.bytesBase64)),
    [assets],
  );

  const policy: AssetPolicy = useMemo(
    () => ({
      max_bytes: Number(maxKb) > 0 ? Math.round(Number(maxKb) * 1024) : null,
      max_width: Number(maxWidth) > 0 ? Number(maxWidth) : null,
      max_height: Number(maxHeight) > 0 ? Number(maxHeight) : null,
      forbid_hidden_layers: forbidHidden,
      forbid_animations: forbidAnim,
      max_triangles: Number(maxTris) > 0 ? Number(maxTris) : null,
      max_pages: Number(maxPages) > 0 ? Number(maxPages) : null,
      forbid_author_metadata: forbidAuthor,
      max_rows: Number(maxRows) > 0 ? Number(maxRows) : null,
      forbid_pii: forbidPii,
      forbid_missing_translations: forbidMissingLoc,
      forbid_placeholder_mismatches: forbidPlaceholderErr,
      forbid_secrets: forbidSecrets,
      max_vertices: Number(maxVertices) > 0 ? Number(maxVertices) : null,
      forbid_invalid_coords: forbidInvalidCoords,
      max_coord_decimals: Number(maxCoordDecimals) > 0 ? Number(maxCoordDecimals) : null,
      min_bio_quality: Number(minBioQuality) > 0 ? Number(minBioQuality) : null,
      max_ambiguous_pct: Number(maxAmbiguousPct) > 0 ? Number(maxAmbiguousPct) : null,
      forbid_water_hetatm: forbidWaterHetatm,
      max_cad_entities: Number(maxCadEntities) > 0 ? Number(maxCadEntities) : null,
      max_cad_width_mm: Number(maxCadWidthMm) > 0 ? Number(maxCadWidthMm) : null,
      min_cad_feature_mm: Number(minCadFeatureMm) > 0 ? Number(minCadFeatureMm) : null,
      forbid_hipaa_phi: forbidHipaaPhi,
      forbid_med_abnormal: forbidMedAbnormal,
      forbid_dicom_private_tags: forbidDicomPrivate,
      forbid_game_hidden_layers: forbidGameHidden,
      forbid_game_missing_refs: forbidGameMissingRefs,
      max_game_frames: Number(maxGameFrames) > 0 ? Number(maxGameFrames) : null,
      forbid_telem_errors: forbidTelemErrors,
      forbid_telem_gps_pii: forbidTelemGpsPii,
      forbid_robot_invalid_joints: forbidRobotInvalidJoints,
    }),
    [
      maxKb,
      maxWidth,
      maxHeight,
      forbidHidden,
      forbidAnim,
      maxTris,
      maxPages,
      maxRows,
      forbidAuthor,
      forbidPii,
      forbidMissingLoc,
      forbidPlaceholderErr,
      forbidSecrets,
      maxVertices,
      forbidInvalidCoords,
      maxCoordDecimals,
      minBioQuality,
      maxAmbiguousPct,
      forbidWaterHetatm,
      maxCadEntities,
      maxCadWidthMm,
      minCadFeatureMm,
      forbidHipaaPhi,
      forbidMedAbnormal,
      forbidDicomPrivate,
      forbidGameHidden,
      forbidGameMissingRefs,
      maxGameFrames,
      forbidTelemErrors,
      forbidTelemGpsPii,
      forbidRobotInvalidJoints,
    ],
  );

  useEffect(() => {
    if (eligible.length === 0) {
      setReport(null);
      return;
    }
    let cancelled = false;
    setBusy(true);
    setError(null);
    void auditAssets({
      items: eligible.map((a) => ({ name: a.name, bytesBase64: a.bytesBase64! })),
      policy,
      fix: false,
    })
      .then((res) => {
        if (!cancelled) setReport(res);
      })
      .catch((err: unknown) => {
        if (!cancelled) setError(err instanceof Error ? err.message : String(err));
      })
      .finally(() => {
        if (!cancelled) setBusy(false);
      });
    return () => {
      cancelled = true;
    };
  }, [eligible, policy]);

  const totalViolations = useMemo(
    () =>
      report
        ? report.results.reduce((acc, r) => acc + r.violations.length, 0)
        : 0,
    [report],
  );

  const fixableCount = useMemo(
    () =>
      report
        ? report.results.filter((r) => r.violations.some((v) => v.fixable)).length
        : 0,
    [report],
  );

  const handleAutoFixAll = async () => {
    if (eligible.length === 0 || fixing) return;
    setFixing(true);
    setError(null);
    try {
      const fixedReport = await auditAssets({
        items: eligible.map((a) => ({ name: a.name, bytesBase64: a.bytesBase64! })),
        policy,
        fix: true,
      });
      setReport(fixedReport);
      const updates = fixedReport.results
        .filter((r) => r.fixed && r.fixedBase64)
        .map((r) => ({ name: r.name, fixedBase64: r.fixedBase64! }));
      if (updates.length > 0) {
        await onApplyFixedAssets(updates);
        onNotify(`Auto-fixed ${updates.length} asset(s) in place`, "ok");
      } else {
        onNotify("No fixable violations found");
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setError(msg);
      onNotify(msg, "error");
    } finally {
      setFixing(false);
    }
  };

  return (
    <main className="single-page">
      <div className="ds-hero">
        <div className="ds-hero-copy">
          <div className="ds-hero-title-row">
            <h1 className="page-title">Asset Audit</h1>
            <Badge tone="accent">export2 check --fix</Badge>
          </div>
        </div>

        <div style={{ display: "inline-flex", gap: 6, alignItems: "center" }}>
          <Button size="sm" onClick={() => void onLoadAllSamples()}>
            <PlusIcon size={12} /> Load 4 Fixtures
          </Button>
          <Button
            variant="primary"
            disabled={fixing || fixableCount === 0}
            onClick={() => void handleAutoFixAll()}
          >
            <SparklesIcon size={13} />
            {fixing ? "Fixing…" : `Auto-Fix All (${fixableCount})`}
          </Button>
        </div>
      </div>

      {error && <div className="error-banner">{error}</div>}

      {/* Policy budget controls */}
      <div className="ds-card">
        <div className="ds-demo-title">
          <span>Budget Policy Rules</span>
          {report && (
            <Badge tone={totalViolations === 0 ? "ok" : "danger"}>
              {totalViolations === 0
                ? `All ${report.checkedFiles} Clean`
                : `${totalViolations} Violation(s) across ${report.checkedFiles - report.passedFiles} file(s)`}
            </Badge>
          )}
        </div>

        <div className="audit-policy-grid">
          <label className="op-mini-field">
            <span>Max Size (KB)</span>
            <Input
              type="number"
              numeric
              value={maxKb}
              placeholder="No limit"
              onChange={(e) => setMaxKb(e.target.value)}
            />
          </label>
          <label className="op-mini-field">
            <span>Max Width (px)</span>
            <Input
              type="number"
              numeric
              value={maxWidth}
              placeholder="No limit"
              onChange={(e) => setMaxWidth(e.target.value)}
            />
          </label>
          <label className="op-mini-field">
            <span>Max Height (px)</span>
            <Input
              type="number"
              numeric
              value={maxHeight}
              placeholder="No limit"
              onChange={(e) => setMaxHeight(e.target.value)}
            />
          </label>
          <label className="op-mini-field">
            <span>Max 3D Triangles</span>
            <Input
              type="number"
              numeric
              value={maxTris}
              placeholder="No limit"
              onChange={(e) => setMaxTris(e.target.value)}
            />
          </label>
          <label className="op-mini-field">
            <span>Max Doc Pages</span>
            <Input
              type="number"
              numeric
              value={maxPages}
              placeholder="No limit"
              onChange={(e) => setMaxPages(e.target.value)}
            />
          </label>
          <label className="op-mini-field">
            <span>Max Data Rows</span>
            <Input
              type="number"
              numeric
              value={maxRows}
              placeholder="No limit"
              onChange={(e) => setMaxRows(e.target.value)}
            />
          </label>
          <label className="op-mini-field">
            <span>Max Geo Vertices</span>
            <Input
              type="number"
              numeric
              value={maxVertices}
              placeholder="No limit"
              onChange={(e) => setMaxVertices(e.target.value)}
            />
          </label>
          <label className="op-mini-field">
            <span>Max Geo Decimals</span>
            <Input
              type="number"
              numeric
              value={maxCoordDecimals}
              placeholder="e.g. 6"
              onChange={(e) => setMaxCoordDecimals(e.target.value)}
            />
          </label>
          <label className="op-mini-field">
            <span>Min Bio Quality</span>
            <Input
              type="number"
              numeric
              value={minBioQuality}
              placeholder="e.g. 20"
              onChange={(e) => setMinBioQuality(e.target.value)}
            />
          </label>
          <label className="op-mini-field">
            <span>Max Ambiguous %</span>
            <Input
              type="number"
              numeric
              value={maxAmbiguousPct}
              placeholder="e.g. 5"
              onChange={(e) => setMaxAmbiguousPct(e.target.value)}
            />
          </label>
          <label className="op-mini-field">
            <span>Max CAD Entities</span>
            <Input
              type="number"
              numeric
              value={maxCadEntities}
              placeholder="e.g. 5000"
              onChange={(e) => setMaxCadEntities(e.target.value)}
            />
          </label>
          <label className="op-mini-field">
            <span>Max Bed (mm)</span>
            <Input
              type="number"
              numeric
              value={maxCadWidthMm}
              placeholder="e.g. 300"
              onChange={(e) => setMaxCadWidthMm(e.target.value)}
            />
          </label>
          <label className="op-mini-field">
            <span>Min DRC (mm)</span>
            <Input
              type="number"
              numeric
              value={minCadFeatureMm}
              placeholder="e.g. 0.15"
              onChange={(e) => setMinCadFeatureMm(e.target.value)}
            />
          </label>
          <label className="op-mini-field">
            <span>Max Game Frames</span>
            <Input
              type="number"
              numeric
              value={maxGameFrames}
              placeholder="e.g. 120"
              onChange={(e) => setMaxGameFrames(e.target.value)}
            />
          </label>
        </div>

        <div style={{ display: "flex", gap: 14, flexWrap: "wrap", paddingTop: 2 }}>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidHidden}
              onChange={(e) => setForbidHidden(e.target.checked)}
            />
            Forbid hidden layers (PSD / SVG / Lottie)
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidAnim}
              onChange={(e) => setForbidAnim(e.target.checked)}
            />
            Forbid animations &amp; 3D clips
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidAuthor}
              onChange={(e) => setForbidAuthor(e.target.checked)}
            />
            Forbid doc author metadata
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidPii}
              onChange={(e) => setForbidPii(e.target.checked)}
            />
            Forbid unmasked data PII
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidSecrets}
              onChange={(e) => setForbidSecrets(e.target.checked)}
            />
            Forbid unmasked config secrets
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidMissingLoc}
              onChange={(e) => setForbidMissingLoc(e.target.checked)}
            />
            Forbid missing translations
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidPlaceholderErr}
              onChange={(e) => setForbidPlaceholderErr(e.target.checked)}
            />
            Forbid placeholder mismatches
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidInvalidCoords}
              onChange={(e) => setForbidInvalidCoords(e.target.checked)}
            />
            Forbid invalid WGS84 coords / open rings
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidWaterHetatm}
              onChange={(e) => setForbidWaterHetatm(e.target.checked)}
            />
            Forbid PDB solvent water (HOH) / HETATM
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidHipaaPhi}
              onChange={(e) => setForbidHipaaPhi(e.target.checked)}
            />
            Forbid HIPAA PHI (HL7 / FHIR / DICOM / EDF)
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidDicomPrivate}
              onChange={(e) => setForbidDicomPrivate(e.target.checked)}
            />
            Forbid DICOM private tags
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidMedAbnormal}
              onChange={(e) => setForbidMedAbnormal(e.target.checked)}
            />
            Forbid abnormal clinical lab results
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidGameHidden}
              onChange={(e) => setForbidGameHidden(e.target.checked)}
            />
            Forbid hidden game layers (TMX / LDtk / Aseprite)
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidGameMissingRefs}
              onChange={(e) => setForbidGameMissingRefs(e.target.checked)}
            />
            Forbid broken game refs (Yarn / Atlas / MTL)
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidTelemErrors}
              onChange={(e) => setForbidTelemErrors(e.target.checked)}
            />
            Forbid CAN errors &amp; bad NMEA checksums
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidTelemGpsPii}
              onChange={(e) => setForbidTelemGpsPii(e.target.checked)}
            />
            Forbid unmasked high-precision GPS PII
          </label>
          <label className="op-check-label">
            <input
              type="checkbox"
              checked={forbidRobotInvalidJoints}
              onChange={(e) => setForbidRobotInvalidJoints(e.target.checked)}
            />
            Forbid invalid URDF/SDF robot joints &amp; zero mass
          </label>
        </div>
      </div>

      {/* Results table */}
      {eligible.length === 0 ? (
        <div className="ds-card" style={{ alignItems: "center", padding: 32, textAlign: "center" }}>
          <p className="ds-card-desc">No assets queued.</p>
          <Button onClick={() => void onLoadAllSamples()}>
            <PlusIcon size={13} /> Load Fixtures
          </Button>
        </div>
      ) : (
        <div className="audit-results-list">
          {(report?.results ?? []).map((item) => {
            const clean = item.violations.length === 0;
            return (
              <div key={item.name} className="ds-card audit-row-card">
                <div className="ds-demo-title">
                  <div style={{ display: "inline-flex", alignItems: "center", gap: 8 }}>
                    <span className="mono" style={{ fontWeight: 600 }}>
                      {item.name}
                    </span>
                    <Badge>{item.format}</Badge>
                    <span className="num" style={{ fontSize: 11.5, color: "var(--e2-ink-muted)" }}>
                      {item.fixed && item.beforeBytes !== item.afterBytes
                        ? `${formatBytes(item.beforeBytes)} -> ${formatBytes(item.afterBytes)}`
                        : formatBytes(item.afterBytes)}
                    </span>
                  </div>
                  <Badge tone={clean ? "ok" : "danger"}>
                    {clean ? (
                      <>
                        <CheckIcon size={11} /> {item.fixed ? "Fixed" : "Pass"}
                      </>
                    ) : (
                      `${item.violations.length} issue(s)`
                    )}
                  </Badge>
                </div>

                {item.violations.length > 0 && (
                  <div className="pill-list">
                    {item.violations.map((v, i) => (
                      <Badge key={`${v.code}-${i}`} tone="danger">
                        {v.code}: {v.message}
                        {v.fixable ? " (auto-fixable)" : ""}
                      </Badge>
                    ))}
                  </div>
                )}

                {item.appliedFixes.length > 0 && (
                  <div className="pill-list">
                    {item.appliedFixes.map((f, i) => (
                      <Badge key={i} tone="ok">
                        Applied: {f}
                      </Badge>
                    ))}
                  </div>
                )}
              </div>
            );
          })}
          {busy && (
            <div style={{ fontSize: 12, color: "var(--e2-ink-muted)" }}>
              Auditing queued assets via export2-wasm…
            </div>
          )}
        </div>
      )}
    </main>
  );
}
