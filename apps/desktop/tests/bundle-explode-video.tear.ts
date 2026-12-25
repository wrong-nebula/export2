import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import { bytesToB64, callWasm, utf8ToB64 } from "./wasmHarness";

function parseZipEntries(zipBytes: Uint8Array): { name: string; bytes: Uint8Array }[] {
  const out: { name: string; bytes: Uint8Array }[] = [];
  const dv = new DataView(zipBytes.buffer, zipBytes.byteOffset, zipBytes.byteLength);
  let pos = 0;
  while (pos + 30 <= zipBytes.length) {
    if (dv.getUint32(pos, true) !== 0x04034b50) break;
    const compSize = dv.getUint32(pos + 18, true);
    const nameLen = dv.getUint16(pos + 26, true);
    const extraLen = dv.getUint16(pos + 28, true);
    const nameStart = pos + 30;
    const dataStart = nameStart + nameLen + extraLen;
    if (dataStart + compSize > zipBytes.length) break;
    const name = new TextDecoder().decode(zipBytes.subarray(nameStart, nameStart + nameLen));
    out.push({ name, bytes: zipBytes.subarray(dataStart, dataStart + compSize) });
    pos = dataStart + compSize;
  }
  return out;
}

class BundleAndExplodeHost {
  queuedPaths: string[] = [];
  private readonly payloadB64 = utf8ToB64("export2-asset-payload");

  addPath(path: string): { count: number } {
    this.queuedPaths.push(path);
    return { count: this.queuedPaths.length };
  }

  clearQueue(): { count: number } {
    this.queuedPaths = [];
    return { count: 0 };
  }

  bundle(): {
    entryNames: string[];
    uniqueCount: number;
    hasTraversal: boolean;
    hasReceipt: boolean;
    receiptFileCount: number;
  } {
    const items = this.queuedPaths.map((p) => ({
      path: p,
      bytesBase64: this.payloadB64,
      inputBytes: 21,
      format: "png",
    }));
    const res = callWasm<{
      zipBase64: string;
      receipt: { file_count: number };
    }>("export2_bundle_zip", { items });
    const zipBytes = Uint8Array.from(Buffer.from(res.zipBase64, "base64"));
    const entries = parseZipEntries(zipBytes);
    const entryNames = entries.map((e) => e.name);
    const hasTraversal = entryNames.some(
      (n) =>
        n.startsWith("/") ||
        n.includes("\\") ||
        n.includes("\0") ||
        /^[A-Za-z]:/.test(n) ||
        n.split("/").some((seg) => seg === ".." || seg === "." || seg.length === 0),
    );
    return {
      entryNames,
      uniqueCount: new Set(entryNames).size,
      hasTraversal,
      hasReceipt: entryNames.includes("export2-receipt.json"),
      receiptFileCount: res.receipt.file_count,
    };
  }

  explodeNestedSvg(fileName: string): {
    entryNames: string[];
    balanced: boolean;
    rasterizedCount: number;
  } {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><defs><font><glyph unicode="x" d="M0 0h4v4z"/></font></defs><g id="outer"><g id="inner"><rect width="20" height="20" fill="#e11d48"/></g></g></svg>`;
    const res = callWasm<{ zipBase64: string }>("export2_explode", {
      bytesBase64: utf8ToB64(svg),
      fileName,
    });
    const zipBytes = Uint8Array.from(Buffer.from(res.zipBase64, "base64"));
    const entries = parseZipEntries(zipBytes);
    let balanced = true;
    let rasterizedCount = 0;
    for (const e of entries) {
      if (e.name.endsWith(".svg")) {
        const xml = new TextDecoder().decode(e.bytes);
        const opens = (xml.match(/<g(?=[\s>])/g) ?? []).length;
        const closes = (xml.match(/<\/g>/g) ?? []).length;
        if (opens !== closes) balanced = false;
        const png = callWasm<{ outputBytes: number }>("export2_process", {
          bytesBase64: bytesToB64(e.bytes),
          fileName: "piece.svg",
          ops: [],
          targetFormat: "png",
        });
        if (png.outputBytes > 20) rasterizedCount += 1;
      }
    }
    return { entryNames: entries.map((e) => e.name), balanced, rasterizedCount };
  }
}

type Act =
  | { op: "add-path"; path: string }
  | { op: "clear" }
  | { op: "bundle" }
  | { op: "explode-svg"; fileName: string };

interface Snap {
  queueLen: number;
}

const sut = host<BundleAndExplodeHost, Act, unknown, Snap>({
  open: () => new BundleAndExplodeHost(),
  act(app, a) {
    switch (a.op) {
      case "add-path":
        return app.addPath(a.path);
      case "clear":
        return app.clearQueue();
      case "bundle":
        return app.bundle();
      case "explode-svg":
        return app.explodeNestedSvg(a.fileName);
    }
  },
  observe: (app) => ({ queueLen: app.queuedPaths.length }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-bundle-explode-security-mbt",
  maxSteps: 10,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(w): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "bundle" }, 3),
      choice<Act>({ op: "explode-svg", fileName: "nested.svg" }, 2),
      choice<Act>({ op: "explode-svg", fileName: "....//evil.svg" }, 2),
    ];
    if (w.snapshots.sut.queueLen < 5) {
      out.push(
        choice<Act>({ op: "add-path", path: "icons/logo.png" }, 2),
        choice<Act>({ op: "add-path", path: "....//etc/passwd" }, 2),
        choice<Act>({ op: "add-path", path: "foo/.." }, 2),
        choice<Act>({ op: "add-path", path: "C:\\Windows\\win.ini" }, 2),
        choice<Act>({ op: "add-path", path: "export2-receipt.json" }, 2),
      );
    } else {
      out.push(choice<Act>({ op: "clear" }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "bundle") {
      const r = reply as {
        entryNames: string[];
        uniqueCount: number;
        hasTraversal: boolean;
        hasReceipt: boolean;
        receiptFileCount: number;
      };
      assert(!r.hasTraversal, "zip-no-traversal", `ZIP contained unsafe entry: ${JSON.stringify(r.entryNames)}`);
      assert(r.hasReceipt, "zip-has-receipt", "ZIP missing export2-receipt.json");
      assert(
        r.uniqueCount === r.entryNames.length,
        "zip-unique-entries",
        `ZIP contained duplicate/clobbered entries: ${JSON.stringify(r.entryNames)}`,
      );
    }
    if (sent.action.op === "explode-svg") {
      const r = reply as { entryNames: string[]; balanced: boolean; rasterizedCount: number };
      assert(r.balanced, "explode-svg-balanced-groups", "exploded SVG had unbalanced <g>/<\\/g> tags");
      assert(r.rasterizedCount >= 1, "explode-svg-rasterizable", "exploded SVG failed to rasterize");
    }
  },
  check(w) {
    w.collect(w.snapshots.sut.queueLen > 0 ? "non-empty" : "empty", "queue");
  },
});
