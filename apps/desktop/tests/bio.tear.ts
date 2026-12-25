import { assert, choice, host, test, type Choice } from "@anomaly/tear/mbt";
import type { BioInfo, Format, Operation } from "../src/types";
import { callWasm, utf8ToB64 } from "./wasmHarness";

const SEQ_TARGETS: Format[] = ["fasta", "fastq", "genbank", "gff3", "bed", "biovcf"];
const MOL_TARGETS: Format[] = ["pdb", "mmcif", "sdf"];

function extForBio(fmt: Format): string {
  if (fmt === "biovcf") return "bio.vcf";
  if (fmt === "genbank") return "gbk";
  if (fmt === "mmcif") return "cif";
  return fmt;
}

class BioHost {
  format: Format = "fasta";
  isMolecule = false;
  bytesBase64: string;
  records = 2;

  constructor() {
    this.bytesBase64 = this.seedFasta();
  }

  private seedFasta(): string {
    return utf8ToB64(
      ">seq_alpha GFP synthetic exon\nATGGTGAGCAAGGGCGAGGAGCTGTTCACCGGGGTGGTGCCCATCCTG\n" +
        ">seq_beta Cas9 guide target\nGGAATCCCTTCTGCAGCACCTGGTTTTAGAGCTAGAAATAGCAAGTAA\n",
    );
  }

  private seedPdb(): string {
    return utf8ToB64(
      "HEADER    MINI PEPTIDE\n" +
        "ATOM      1  N   ALA A   1       0.000   0.000   0.000  1.00 12.00           N\n" +
        "ATOM      2  CA  ALA A   1       1.458   0.000   0.000  1.00 11.50           C\n" +
        "ATOM      3  N   GLY A   2       2.900   1.200   0.000  1.00 10.80           N\n" +
        "ATOM      4  CA  GLY A   2       4.350   1.200   0.000  1.00 10.40           C\n" +
        "HETATM    5  O   HOH A 101       6.000   3.000   2.000  1.00 28.00           O\n" +
        "END\n",
    );
  }

  resetSequence(): { format: Format; records: number } {
    this.format = "fasta";
    this.isMolecule = false;
    this.bytesBase64 = this.seedFasta();
    this.records = 2;
    return { format: this.format, records: this.records };
  }

  resetMolecule(): { format: Format; records: number } {
    this.format = "pdb";
    this.isMolecule = true;
    this.bytesBase64 = this.seedPdb();
    this.records = 1;
    return { format: this.format, records: this.records };
  }

  convert(target: Format): { format: Format; records: number; hasPreview: boolean } {
    const wantsMol = MOL_TARGETS.includes(target);
    if (wantsMol && !this.isMolecule) {
      this.resetMolecule();
    } else if (!wantsMol && this.isMolecule && target !== "fasta") {
      this.resetSequence();
    }
    const res = callWasm<{
      outputBase64: string;
      outputFormat: Format;
      previewPngBase64?: string | null;
      after: { bio?: BioInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `specimen.${extForBio(this.format)}`,
      ops: [],
      targetFormat: target,
    });
    this.format = res.outputFormat;
    this.isMolecule = MOL_TARGETS.includes(res.outputFormat);
    this.bytesBase64 = res.outputBase64;
    this.records = res.after.bio?.record_count ?? 0;
    return {
      format: res.outputFormat,
      records: this.records,
      hasPreview: Boolean(res.previewPngBase64 && res.previewPngBase64.length > 32),
    };
  }

  applyBioOp(): { records: number; hasWater: boolean; isMol: boolean } {
    const ops: Operation[] = this.isMolecule
      ? [{ op: "bio-strip-hetatm" }, { op: "bio-center-molecule" }]
      : [{ op: "bio-reverse-complement" }, { op: "bio-strip-metadata" }];
    const res = callWasm<{
      outputBase64: string;
      after: { bio?: BioInfo | null };
    }>("export2_process", {
      bytesBase64: this.bytesBase64,
      fileName: `specimen.${extForBio(this.format)}`,
      ops,
      targetFormat: this.format,
    });
    this.bytesBase64 = res.outputBase64;
    this.records = res.after.bio?.record_count ?? 0;
    return {
      records: this.records,
      hasWater: Boolean(res.after.bio?.has_water_or_hetatm),
      isMol: this.isMolecule,
    };
  }

  mergeBio(): { count: number; hasPreview: boolean } {
    const srcExt = extForBio(this.format);
    const mergeTarget: Format = this.isMolecule ? "pdb" : "fasta";
    const merged = callWasm<{
      recordCount: number;
      atomCount: number;
      previewPngBase64?: string | null;
    }>("export2_bio_merge", {
      items: [
        { name: `a.${srcExt}`, bytesBase64: this.bytesBase64 },
        { name: `b.${srcExt}`, bytesBase64: this.bytesBase64 },
      ],
      targetFormat: mergeTarget,
    });
    return {
      count: this.isMolecule ? merged.atomCount : merged.recordCount,
      hasPreview: Boolean(merged.previewPngBase64 && merged.previewPngBase64.length > 32),
    };
  }
}

type Act =
  | { op: "reset-seq" }
  | { op: "reset-mol" }
  | { op: "convert"; target: Format }
  | { op: "bio-op" }
  | { op: "merge-bio" };

const sut = host({
  open: () => new BioHost(),
  act(app, a: Act) {
    switch (a.op) {
      case "reset-seq":
        return app.resetSequence();
      case "reset-mol":
        return app.resetMolecule();
      case "convert":
        return app.convert(a.target);
      case "bio-op":
        return app.applyBioOp();
      case "merge-bio":
        return app.mergeBio();
    }
  },
  observe: (app) => ({
    format: app.format,
    records: app.records,
  }),
});

export default test<Act, Record<string, never>, { sut: typeof sut }>({
  id: "export2-scientific-bio-mbt",
  maxSteps: 12,
  concurrency: 2,
  hosts: { sut },
  state: () => ({}),
  choices(): Choice<Act>[] {
    const out: Choice<Act>[] = [
      choice<Act>({ op: "reset-seq" }, 1),
      choice<Act>({ op: "reset-mol" }, 1),
      choice<Act>({ op: "bio-op" }, 2),
      choice<Act>({ op: "merge-bio" }, 2),
    ];
    for (const fmt of [...SEQ_TARGETS, ...MOL_TARGETS]) {
      out.push(choice<Act>({ op: "convert", target: fmt }, 2));
    }
    return out;
  },
  act(w, a) {
    w.hosts.sut.send(a);
  },
  reply(_w, sent, reply) {
    if (sent.action.op === "convert") {
      const r = reply as { format: Format; records: number; hasPreview: boolean };
      assert(r.format === sent.action.target, "bio-format-preserved", `got ${r.format} expected ${sent.action.target}`);
      assert(r.records >= 1, "bio-records-preserved", `got ${r.records} records`);
      assert(r.hasPreview, "bio-preview-generated", `missing previewPngBase64 for ${r.format}`);
    }
    if (sent.action.op === "bio-op") {
      const r = reply as { records: number; hasWater: boolean; isMol: boolean };
      assert(r.records >= 1, "bio-op-records", `got ${r.records} records`);
      if (r.isMol) {
        assert(!r.hasWater, "bio-op-no-water", "expected HOH/HETATM stripped");
      }
    }
    if (sent.action.op === "merge-bio") {
      const r = reply as { count: number; hasPreview: boolean };
      assert(r.count >= 2, "bio-merge-count", `expected >= 2 records/atoms, got ${r.count}`);
      assert(r.hasPreview, "bio-merge-preview", "missing previewPngBase64 for merged bio");
    }
  },
  check(w) {
    w.collect(w.snapshots.sut.format, "bio-format");
  },
});
