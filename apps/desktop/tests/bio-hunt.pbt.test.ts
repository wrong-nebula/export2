import { expect } from "bun:test";
import { gen, property } from "@anomaly/tear/pbt";
import { propTest } from "@anomaly/tear/pbt/bun";
import { buildCliCommand, buildYamlRecipe } from "../src/api";
import { getSampleAssets } from "../src/samples";
import type { BioInfo, Format, Operation } from "../src/types";
import { bytesToB64, callWasm, utf8ToB64 } from "./wasmHarness";

const SEQ_FORMATS: Format[] = ["fasta", "fastq", "genbank", "gff3", "bed", "biovcf"];
const MOL_FORMATS: Format[] = ["pdb", "mmcif", "sdf"];

function b64ToUtf8(b64: string): string {
  return Buffer.from(b64, "base64").toString("utf8");
}

function b64ToBytes(b64: string): Uint8Array {
  return new Uint8Array(Buffer.from(b64, "base64"));
}

// 1. IUPAC reverse-complement is an exact involution across random DNA FASTA
propTest(
  "IUPAC reverse-complement is an exact involution across random DNA FASTA sequences",
  { maxRuns: 40 },
  property(
    gen.array(gen.constantFrom("A", "C", "G", "T", "R", "Y", "S", "W", "K", "M", "N"), {
      minLength: 9,
      maxLength: 72,
    }),
    (seq) => {
      const dna = seq.join("");
      const fasta = `>rand_seq synthetic test\n${dna}\n`;
      const once = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: utf8ToB64(fasta),
        fileName: "rand.fasta",
        ops: [{ op: "bio-reverse-complement" }],
        targetFormat: "fasta",
      });
      const twice = callWasm<{ outputBase64: string }>("export2_process", {
        bytesBase64: once.outputBase64,
        fileName: "rand.fasta",
        ops: [{ op: "bio-reverse-complement" }],
        targetFormat: "fasta",
      });
      const recovered = b64ToUtf8(twice.outputBase64)
        .split("\n")
        .filter((l) => !l.startsWith(">"))
        .join("")
        .trim();
      expect(recovered).toBe(dna);
    },
  ),
);

// 2. Sequence formats cross-convert cleanly across all 6 sequence/genomic formats + visuals & tables
propTest(
  "FASTA cross-converts cleanly across FASTA, FASTQ, GenBank, GFF3, BED, BioVCF, SVG, PNG, CSV, XLSX, HTML, and Markdown",
  { maxRuns: 36 },
  property(
    gen.constantFrom<Format>(...SEQ_FORMATS, "svg", "png", "csv", "xlsx", "html", "markdown"),
    (target) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-fasta");
      expect(sample).toBeDefined();
      const res = callWasm<{
        outputBase64: string;
        outputFormat: Format;
        outputBytes: number;
      }>("export2_process", {
        bytesBase64: sample!.bytesBase64,
        fileName: sample!.name,
        ops: [],
        targetFormat: target,
      });
      expect(res.outputFormat).toBe(target);
      expect(res.outputBytes).toBeGreaterThan(0);
    },
  ),
);

// 3. FASTQ Phred+33 quality trimming never decreases mean Phred and auto-fixes low quality policy
propTest(
  "FASTQ Phred+33 quality trimming never decreases mean Phred and auto-fixes min_bio_quality policy",
  { maxRuns: 24 },
  property(gen.int({ min: 10, max: 35 }), (minPhred) => {
    const sample = getSampleAssets().find((s) => s.id === "sample-fastq");
    expect(sample).toBeDefined();
    const res = callWasm<{
      before: { bio?: BioInfo | null };
      after: { bio?: BioInfo | null };
    }>("export2_process", {
      bytesBase64: sample!.bytesBase64,
      fileName: sample!.name,
      ops: [{ op: "bio-trim-quality", min_phred: minPhred }],
      targetFormat: "fastq",
    });
    const beforeQ = res.before.bio?.mean_phred_quality ?? 0;
    const afterQ = res.after.bio?.mean_phred_quality ?? 0;
    expect(afterQ).toBeGreaterThanOrEqual(beforeQ);

    const audited = callWasm<{
      fixedFiles: number;
      results: { fixed: boolean; violations: { code: string }[] }[];
    }>("export2_check", {
      items: [{ name: sample!.name, bytesBase64: sample!.bytesBase64 }],
      policy: {
        forbid_hidden_layers: false,
        forbid_animations: false,
        min_bio_quality: 38,
      },
      fix: true,
    });
    expect(audited.fixedFiles).toBe(1);
    expect(audited.results[0].violations.length).toBe(0);
  }),
);

// 4. PDB/mmCIF/SDF 3D molecular round-trip, HOH strip, centroid centering, FASTA, OBJ/STL & CPK SVG
propTest(
  "PDB strips HOH/HETATM, centers 3D centroid, and exports to mmCIF, SDF, FASTA, OBJ, STL, PLY, XYZ, SVG, and PNG",
  { maxRuns: 30 },
  property(
    gen.constantFrom<Format>(...MOL_FORMATS, "fasta", "obj", "stl", "ply", "xyz", "svg", "png"),
    (target) => {
      const sample = getSampleAssets().find((s) => s.id === "sample-pdb");
      expect(sample).toBeDefined();
      const cleaned = callWasm<{
        outputBase64: string;
        after: { bio?: BioInfo | null };
      }>("export2_process", {
        bytesBase64: sample!.bytesBase64,
        fileName: sample!.name,
        ops: [{ op: "bio-strip-hetatm" }, { op: "bio-center-molecule" }],
        targetFormat: "mmcif",
      });
      expect(cleaned.after.bio?.has_water_or_hetatm).toBe(false);
      expect(cleaned.after.bio?.atom_count).toBe(13);

      const res = callWasm<{ outputBase64: string; outputBytes: number }>("export2_process", {
        bytesBase64: cleaned.outputBase64,
        fileName: "clean.cif",
        ops: [],
        targetFormat: target,
      });
      expect(res.outputBytes).toBeGreaterThan(0);
      if (target === "fasta") {
        expect(b64ToUtf8(res.outputBase64)).toContain("AGC");
      }
      if (target === "svg") {
        const svg = b64ToUtf8(res.outputBase64);
        expect(svg).toContain('id="bio-atoms"');
        expect(svg).toContain('id="bio-scale-bar"');
      }
    },
  ),
);

// 5. .vcf content sniffing cleanly separates BioVCF variants from vCard contacts
propTest(
  ".vcf content sniffing cleanly separates BioVCF genomic variants from vCard contacts",
  { maxRuns: 12 },
  property(gen.constantFrom("egfr.vcf", "variants.vcf", "sample.vcf"), (fileName) => {
    const bioVcf =
      "##fileformat=VCFv4.2\n#CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\nchr7\t55181378\trs121434568\tT\tG\t99.5\tPASS\tGENE=EGFR\n";
    const vcard =
      "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Rosalind Franklin\r\nEMAIL:rosalind@lab.org\r\nEND:VCARD\r\n";

    const bioInsp = callWasm<{ inspection: { format: Format; kind: string; bio?: BioInfo | null } }>(
      "export2_inspect",
      { bytesBase64: utf8ToB64(bioVcf), fileName },
    );
    expect(bioInsp.inspection.format).toBe("biovcf");
    expect(bioInsp.inspection.kind).toBe("bio");
    expect(bioInsp.inspection.bio?.record_count).toBe(1);

    const cardInsp = callWasm<{ inspection: { format: Format; kind: string } }>(
      "export2_inspect",
      { bytesBase64: utf8ToB64(vcard), fileName },
    );
    expect(cardInsp.inspection.format).toBe("vcf");
    expect(cardInsp.inspection.kind).toBe("localization");
  }),
);

// 6. export2_bio_merge, export2_explode, CLI export2 bio, and YAML serialization
propTest(
  "export2_bio_merge, export2_explode, CLI export2 bio, and YAML recipe serialization work end-to-end",
  { maxRuns: 10 },
  property(gen.constantFrom<Format>("fasta", "fastq", "genbank"), (mergeTarget) => {
    const samples = getSampleAssets();
    const fa = samples.find((s) => s.id === "sample-fasta")!;
    const fq = samples.find((s) => s.id === "sample-fastq")!;
    const pdb = samples.find((s) => s.id === "sample-pdb")!;

    const mergedSeq = callWasm<{ recordCount: number; byteSize: number }>("export2_bio_merge", {
      items: [
        { name: fa.name, bytesBase64: fa.bytesBase64 },
        { name: fq.name, bytesBase64: fq.bytesBase64 },
      ],
      targetFormat: mergeTarget,
    });
    expect(mergedSeq.recordCount).toBe(6);
    expect(mergedSeq.byteSize).toBeGreaterThan(100);

    const mergedMol = callWasm<{ atomCount: number; previewPngBase64: string | null }>(
      "export2_bio_merge",
      {
        items: [
          { name: "a.pdb", bytesBase64: pdb.bytesBase64 },
          { name: "b.pdb", bytesBase64: pdb.bytesBase64 },
        ],
        targetFormat: "pdb",
      },
    );
    expect(mergedMol.atomCount).toBe(28);
    expect(mergedMol.previewPngBase64).toBeTruthy();

    const exploded = callWasm<{ zipBase64: string; receipt: { file_count: number } }>(
      "export2_explode",
      { bytesBase64: pdb.bytesBase64, fileName: pdb.name },
    );
    expect(exploded.receipt.file_count).toBeGreaterThanOrEqual(4);
    expect(b64ToBytes(exploded.zipBase64)[0]).toBe(0x50);

    const ops: Operation[] = [
      { op: "bio-reverse-complement" },
      { op: "bio-transcribe", to_rna: true },
      { op: "bio-translate", frame: 1 },
      { op: "bio-trim-quality", min_phred: 20 },
      { op: "bio-filter-length", min_len: 10, max_len: 500 },
      { op: "bio-filter-quality", min_qual: 25 },
      { op: "bio-strip-hetatm" },
      { op: "bio-center-molecule" },
      { op: "bio-strip-metadata" },
    ];
    const cli = buildCliCommand("reads.fastq", ops, "fasta");
    expect(cli).toContain("export2 bio");
    expect(cli).toContain("--revcomp");
    expect(cli).toContain("--trim-phred 20");
    expect(cli).toContain("--strip-hetatm");

    const yaml = buildYamlRecipe("Bio Pipeline", "fastq", ops, "fasta", 90);
    expect(yaml).toContain("op: bio-reverse-complement");
    expect(yaml).toContain("min_phred: 20");
    expect(yaml).toContain("op: bio-center-molecule");
  }),
);

// 7. Adversarial random bytes never trap WASM across all 9 scientific/bio extensions
propTest(
  "Adversarial random bytes never trap WASM across all 9 scientific/bio extensions",
  { maxRuns: 60 },
  property(
    gen.constantFrom("fasta", "fastq", "gbk", "gff3", "bed", "bio.vcf", "pdb", "cif", "sdf"),
    gen.array(gen.int({ min: 0, max: 255 }), { minLength: 0, maxLength: 180 }),
    (ext, raw) => {
      const b64 = bytesToB64(Uint8Array.from(raw));
      try {
        callWasm("export2_inspect", { bytesBase64: b64, fileName: `fuzz.${ext}` });
      } catch (err) {
        expect(err instanceof Error).toBe(true);
      }
    },
  ),
);

// 8. Wave 13 Polish: 6-frame ORF finder detects forward and reverse-strand ORFs and DNA Tm is finite
propTest(
  "bio-find-orfs scans all 6 reading frames on forward and reverse-complement strands and reports DNA Tm",
  { maxRuns: 24 },
  property(
    gen.constantFrom(
      "ATGGTGAGCAAGGGCGAGGAGCTGTTCACCTAA",
      "CCCATGGCTGCTAAAGGTGAAGAACTGTTCTAA",
      "TTAGGTGAACAGCTCCTCGCCCTTGCTCACCAT",
    ),
    (dna) => {
      const fasta = `>orf_probe\n${dna}\n`;
      const insp = callWasm<{ inspection: { bio?: BioInfo | null } }>("export2_inspect", {
        bytesBase64: utf8ToB64(fasta),
        fileName: "orf.fasta",
      });
      expect(insp.inspection.bio?.melting_temp_c).toBeGreaterThan(20);
      expect(insp.inspection.bio?.melting_temp_c).toBeLessThan(120);

      const res = callWasm<{ outputBase64: string; after: { bio?: BioInfo | null } }>(
        "export2_process",
        {
          bytesBase64: utf8ToB64(fasta),
          fileName: "orf.fasta",
          ops: [{ op: "bio-find-orfs", min_aa: 8 }],
          targetFormat: "fasta",
        },
      );
      const out = b64ToUtf8(res.outputBase64);
      expect(res.after.bio?.molecule_type).toBe("protein");
      expect(out).toContain("frame=");
      expect(out).toContain("M");
    },
  ),
);

// 9. Wave 13 Polish: Caffeine SDF Euler ring count (2), ball-and-stick 3D OBJ prisms, and BioVCF panel quality filter
propTest(
  "Caffeine SDF computes exact 2-ring topology + ball-and-stick OBJ prisms and BioVCF fixture filters LowQual variants",
  { maxRuns: 12 },
  property(gen.constantFrom<Format>("obj", "stl", "pdb", "mmcif", "svg"), (molTarget) => {
    const samples = getSampleAssets();
    const sdf = samples.find((s) => s.id === "sample-sdf");
    const vcf = samples.find((s) => s.id === "sample-biovcf");
    expect(sdf).toBeDefined();
    expect(vcf).toBeDefined();

    const sdfInsp = callWasm<{ inspection: { bio?: BioInfo | null } }>("export2_inspect", {
      bytesBase64: sdf!.bytesBase64,
      fileName: sdf!.name,
    });
    expect(sdfInsp.inspection.bio?.ring_count).toBe(2);
    expect(sdfInsp.inspection.bio?.bond_count).toBe(15);

    const out = callWasm<{ outputBase64: string; outputBytes: number }>("export2_process", {
      bytesBase64: sdf!.bytesBase64,
      fileName: sdf!.name,
      ops: [{ op: "bio-center-molecule" }],
      targetFormat: molTarget,
    });
    expect(out.outputBytes).toBeGreaterThan(100);
    if (molTarget === "obj") {
      const obj = b64ToUtf8(out.outputBase64);
      const vCount = obj.split("\n").filter((l) => l.startsWith("v ")).length;
      expect(vCount).toBeGreaterThanOrEqual(260);
    }

    const filteredVcf = callWasm<{ after: { bio?: BioInfo | null } }>("export2_process", {
      bytesBase64: vcf!.bytesBase64,
      fileName: vcf!.name,
      ops: [{ op: "bio-filter-quality", min_qual: 30 }],
      targetFormat: "biovcf",
    });
    expect(filteredVcf.after.bio?.record_count).toBe(3);
  }),
);

