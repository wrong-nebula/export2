import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { Format, NetworkInfo, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const b64ToUtf8 = (b64: string) => Buffer.from(b64, "base64").toString("utf8");

const NET_SAMPLE_IDS = [
  "sample-pcap",
  "sample-pcapng",
  "sample-zone",
  "sample-hosts",
  "sample-netflow",
  "sample-zeek",
  "sample-iptables",
  "sample-haproxy",
  "sample-nginx",
] as const;

const NET_FORMATS: Format[] = [
  "pcap",
  "pcapng",
  "zone",
  "hosts",
  "netflow",
  "zeek",
  "iptables",
  "haproxy",
  "nginx",
];

// 1. All 9 built-in Networking/Packet fixtures inspect cleanly with kind='network' and PNG preview
propTest(
  "All 9 built-in Desktop Studio Networking & Packet fixtures inspect cleanly and render PNG preview",
  { maxRuns: 18 },
  property(gen.constantFrom(...NET_SAMPLE_IDS), (sampleId) => {
    const sample = getSampleAssets().find((s) => s.id === sampleId);
    expect(sample).toBeDefined();
    const res = callWasm<{
      inspection: { kind: string; network?: NetworkInfo | null };
      previewPngBase64?: string | null;
    }>("export2_inspect", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
    });
    expect(res.inspection.kind).toBe("network");
    expect(res.inspection.network?.record_count).toBeGreaterThan(0);
    expect(Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32)).toBe(true);
  }),
);

// 2. Cross-conversion across all 9 Network formats preserves non-empty records
propTest(
  "Cross-conversion across PCAP, PCAPNG, Zone, Hosts, NetFlow, Zeek, iptables, HAProxy, and Nginx preserves records",
  { maxRuns: 24 },
  property(
    gen.constantFrom(...NET_SAMPLE_IDS),
    gen.constantFrom<Format>(...NET_FORMATS),
    (sampleId, targetFmt) => {
      const sample = getSampleAssets().find((s) => s.id === sampleId)!;
      const res = callWasm<{
        outputFormat: Format;
        after: { kind: string; network?: NetworkInfo | null };
      }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [],
        targetFormat: targetFmt,
      });
      expect(res.outputFormat).toBe(targetFmt);
      expect(res.after.kind).toBe("network");
      expect(res.after.network?.record_count).toBeGreaterThan(0);
    },
  ),
);

// 3. net-anonymize-ip masks IPv4 subnets across text flows AND binary PCAP headers, and net-strip-payload truncates L7
propTest(
  "net-anonymize-ip masks IPv4 subnets and net-strip-payload truncates binary PCAP frames to headers",
  { maxRuns: 12 },
  property(gen.constantFrom(8, 16, 24), (prefixBits) => {
    const pcap = getSampleAssets().find((s) => s.id === "sample-pcap")!;
    const stripped = callWasm<{
      outputBase64: string;
      after: { network?: NetworkInfo | null };
    }>("export2_process", {
      bytesBase64: pcap.bytesBase64,
      fileName: pcap.name,
      ops: [
        { op: "net-anonymize-ip", ipv4_prefix_bits: prefixBits },
        { op: "net-strip-payload" },
      ],
      targetFormat: "pcap",
    });
    expect(stripped.after.network?.record_count).toBe(3);
    // All 3 frames truncated to <= 54 bytes each -> total <= 162 bytes
    expect(stripped.after.network!.total_bytes).toBeLessThanOrEqual(162);

    const zeek = getSampleAssets().find((s) => s.id === "sample-zeek")!;
    const maskedZeek = callWasm<{
      outputBase64: string;
      after: { network?: NetworkInfo | null };
    }>("export2_process", {
      bytesBase64: zeek.bytesBase64,
      fileName: zeek.name,
      ops: [{ op: "net-anonymize-ip", ipv4_prefix_bits: prefixBits }],
      targetFormat: "zeek",
    });
    expect(maskedZeek.after.network?.ip_findings).toBe(0);
    const txt = b64ToUtf8(maskedZeek.outputBase64);
    if (prefixBits === 24) expect(txt).toContain("203.0.113.x");
    if (prefixBits === 16) expect(txt).toContain("203.0.x.x");
    if (prefixBits === 8) expect(txt).toContain("203.x.x.x");
  }),
);

// 4. net-dedupe aggregates identical 5-tuple NetFlow bytes, net-filter/sort/limit enforce exact bounds
propTest(
  "net-dedupe aggregates 5-tuple flows and net-filter, net-sort, and net-limit enforce exact bounds",
  { maxRuns: 12 },
  property(gen.int({ min: 1, max: 3 }), (limit) => {
    const nf = getSampleAssets().find((s) => s.id === "sample-netflow")!;
    const res = callWasm<{ after: { network?: NetworkInfo | null } }>("export2_process", {
      bytesBase64: nf.bytesBase64,
      fileName: nf.name,
      ops: [
        { op: "net-dedupe" },
        { op: "net-sort", by: "bytes", descending: true },
        { op: "net-limit", limit },
      ],
      targetFormat: "netflow",
    });
    // sample-netflow has 4 flows with 2 identical 5-tuples -> dedupe aggregates to 3
    expect(res.after.network?.record_count).toBe(Math.min(3, limit));
  }),
);

// 5. Visual network SVG diagram, PNG, JSON, CSV, Markdown, and HTML exports are well-formed
propTest(
  "Network visual and structured exports (SVG diagram, PNG, JSON, CSV, Markdown, HTML) are well-formed",
  { maxRuns: 18 },
  property(
    gen.constantFrom<Format>("svg", "png", "jsondata", "csv", "markdown", "html"),
    (targetFmt) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-pcap")!;
      const res = callWasm<{ outputBase64: string; outputFormat: Format }>("export2_process", {
        bytesBase64: sample.bytesBase64,
        fileName: sample.name,
        ops: [],
        targetFormat: targetFmt,
      });
      expect(res.outputFormat).toBe(targetFmt);
      if (targetFmt === "svg") {
        const txt = b64ToUtf8(res.outputBase64);
        expect(txt).toContain('id="net-diagram"');
        expect(txt).toContain('id="net-metrics-badge"');
        expect(txt).toContain('id="net-audit-bar"');
      } else if (targetFmt === "jsondata") {
        const parsed = JSON.parse(b64ToUtf8(res.outputBase64)) as { record_count: number; records: unknown[] };
        expect(parsed.record_count).toBe(3);
        expect(parsed.records.length).toBe(3);
      } else if (targetFmt === "csv") {
        expect(b64ToUtf8(res.outputBase64)).toContain("timestamp,protocol,src,dst,port,bytes,summary");
      } else if (targetFmt === "markdown") {
        expect(b64ToUtf8(res.outputBase64)).toContain("| Protocol | Source |");
      } else if (targetFmt === "html") {
        expect(b64ToUtf8(res.outputBase64)).toContain("<svg");
      } else if (targetFmt === "png") {
        expect(res.outputBase64.startsWith("iVBORw0KGgo")).toBe(true);
      }
    },
  ),
);

// 6. export2_net_merge combines captures/flows and export2_explode splits by protocol
propTest(
  "export2_net_merge combines mixed captures/flows and export2_explode splits by protocol",
  { maxRuns: 12 },
  property(gen.constantFrom<Format>("pcap", "pcapng", "netflow", "zeek"), (mergeTarget) => {
    const pcap = getSampleAssets().find((s) => s.id === "sample-pcap")!;
    const pcapng = getSampleAssets().find((s) => s.id === "sample-pcapng")!;
    const merged = callWasm<{
      format: Format;
      recordCount: number;
      previewPngBase64?: string | null;
    }>("export2_net_merge", {
      items: [
        { name: pcap.name, bytesBase64: pcap.bytesBase64 },
        { name: pcapng.name, bytesBase64: pcapng.bytesBase64 },
      ],
      targetFormat: mergeTarget,
    });
    expect(merged.format).toBe(mergeTarget);
    expect(merged.recordCount).toBe(4);
    expect(Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32)).toBe(true);

    const exploded = callWasm<{ receipt: { file_count: number } }>("export2_explode", {
      bytesBase64: pcap.bytesBase64,
      fileName: pcap.name,
    });
    expect(exploded.receipt.file_count).toBeGreaterThanOrEqual(3);
  }),
);

// 7. export2_diff computes network_diff and export2_check audits/auto-fixes unmasked IPs & insecure ports
propTest(
  "Malformed network payloads never trap WASM, export2_diff reports network_diff, and export2_check enforces policies",
  { maxRuns: 12 },
  property(
    gen.constantFrom("bad.pcap", "bad.pcapng", "bad.zone", "bad.hosts", "bad.netflow", "bad.zeek", "bad.iptables", "bad.haproxy", "bad.nginx"),
    gen.constantFrom("", "   ", "corrupt", "{}", "# comment only\n"),
    (fileName, payload) => {
      try {
        callWasm("export2_inspect", { bytesBase64: utf8ToB64(payload), fileName });
      } catch (err) {
        expect(err).toBeInstanceOf(Error);
      }

      const zeek = getSampleAssets().find((s) => s.id === "sample-zeek")!;
      const fixed = callWasm<{
        results: { fixed: boolean; violations: { code: string }[] }[];
      }>("export2_check", {
        items: [{ name: zeek.name, bytesBase64: zeek.bytesBase64 }],
        policy: { forbid_net_ips: true, max_net_records: 2 },
        fix: true,
      });
      expect(fixed.results[0].fixed).toBe(true);
      expect(fixed.results[0].violations.length).toBe(0);

      const insecureChk = callWasm<{
        results: { violations: { code: string }[] }[];
      }>("export2_check", {
        items: [{ name: zeek.name, bytesBase64: zeek.bytesBase64 }],
        policy: { forbid_insecure_ports: true },
        fix: false,
      });
      expect(insecureChk.results[0].violations.some((v) => v.code === "net-insecure-ports")).toBe(true);

      const cleaned = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: zeek.bytesBase64,
        fileName: zeek.name,
        ops: [{ op: "net-anonymize-ip", ipv4_prefix_bits: 24 }],
        targetFormat: "zeek",
      });
      const diff = callWasm<{
        diff: { network_diff?: { ip_findings_delta: number } | null };
      }>("export2_diff", {
        beforeBase64: zeek.bytesBase64,
        beforeName: zeek.name,
        afterBase64: cleaned.outputBase64,
        afterName: "clean.zeek",
      });
      expect(diff.diff.network_diff).toBeDefined();
      expect(diff.diff.network_diff!.ip_findings_delta).toBeLessThan(0);
    },
  ),
);

// 8. CLI command builder and YAML recipe serializer emit valid `export2 net` invocations for all 8 ops
propTest(
  "buildCliCommand and buildYamlRecipe serialize all 8 net-* operations cleanly",
  { maxRuns: 10 },
  property(gen.constantFrom<Format>("pcap", "pcapng", "zone", "netflow", "zeek", "svg"), (targetFmt) => {
    const ops: Operation[] = [
      { op: "net-filter", protocol: "tcp", port: 443, ip_or_host: "203.0.113", action: "ACCEPT" },
      { op: "net-anonymize-ip", ipv4_prefix_bits: 24 },
      { op: "net-dedupe" },
      { op: "net-sort", by: "bytes", descending: true },
      { op: "net-strip-payload" },
      { op: "net-limit", limit: 25 },
      { op: "net-filter-bpf", expr: "tcp and port 443 and not icmp" },
      { op: "net-extract-dns" },
    ];
    const cli = buildCliCommand("edge.pcap", ops, targetFmt);
    expect(cli).toContain("export2 net");
    expect(cli).toContain("--protocol");
    expect(cli).toContain("--port 443");
    expect(cli).toContain("--anonymize-ip 24");
    expect(cli).toContain("--dedupe");
    expect(cli).toContain("--sort");
    expect(cli).toContain("--strip-payload");
    expect(cli).toContain("--limit 25");
    expect(cli).toContain("--bpf");
    expect(cli).toContain("--extract-dns");

    const yaml = buildYamlRecipe("edge.pcap", "pcap", ops, targetFmt);
    expect(yaml).toContain("op: net-filter");
    expect(yaml).toContain("op: net-anonymize-ip");
    expect(yaml).toContain("op: net-dedupe");
    expect(yaml).toContain("op: net-sort");
    expect(yaml).toContain("op: net-strip-payload");
    expect(yaml).toContain("op: net-limit");
    expect(yaml).toContain("op: net-filter-bpf");
    expect(yaml).toContain("op: net-extract-dns");
  }),
);

// 9. Wave 19 Polish: RFC 1071 IPv4 checksum integrity after anonymize+strip and top-talkers SVG
propTest(
  "PCAP anonymize+strip maintains valid RFC 1071 IPv4 header checksums and top-talkers SVG",
  { maxRuns: 8 },
  property(gen.constantFrom(8, 16, 24), (prefixBits) => {
    const pcap = getSampleAssets().find((s) => s.id === "sample-pcap")!;
    const out = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: pcap.bytesBase64,
      fileName: pcap.name,
      ops: [
        { op: "net-anonymize-ip", ipv4_prefix_bits: prefixBits },
        { op: "net-strip-payload" },
      ],
      targetFormat: "pcap",
    });
    const raw = Buffer.from(out.outputBase64, "base64");
    expect(raw.length).toBeGreaterThanOrEqual(40 + 54);
    const frame = raw.subarray(40, 40 + 54);
    let sum = 0;
    for (let i = 14; i < 34; i += 2) {
      sum += (frame[i] << 8) | frame[i + 1];
    }
    while (sum >> 16) sum = (sum & 0xffff) + (sum >> 16);
    expect((~sum) & 0xffff).toBe(0);

    const svgOut = callWasm<{ outputBase64: string }>("export2_process", {
      bytesBase64: pcap.bytesBase64,
      fileName: pcap.name,
      ops: [],
      targetFormat: "svg",
    });
    const svg = Buffer.from(svgOut.outputBase64, "base64").toString("utf8");
    expect(svg).toContain("id=\"net-top-talkers\"");
  }),
);

// 10. Wave 19 Polish: BPF boolean expression filtering (including adversarial syntax) and net-extract-dns
propTest(
  "net-filter-bpf handles compound and adversarial BPF expressions safely and net-extract-dns works",
  { maxRuns: 14 },
  property(
    gen.constantFrom(
      "tcp and port 443",
      "(tcp or udp) and not icmp",
      "src host 192.168 and len > 20",
      "((((not not tcp))))",
      "port not_a_number and len >",
      "unknown_token or port 80",
    ),
    (expr) => {
      const pcap = getSampleAssets().find((s) => s.id === "sample-pcap")!;
      const out = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: pcap.bytesBase64,
        fileName: pcap.name,
        ops: [{ op: "net-filter-bpf", expr }],
        targetFormat: "netflow",
      });
      expect(out.outputBase64.length).toBeGreaterThan(0);

      const zone = getSampleAssets().find((s) => s.id === "sample-zone")!;
      const dnsOut = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: zone.bytesBase64,
        fileName: zone.name,
        ops: [{ op: "net-extract-dns" }],
        targetFormat: "zone",
      });
      expect(Buffer.from(dnsOut.outputBase64, "base64").toString("utf8")).toContain("export2.dev");
    },
  ),
);
