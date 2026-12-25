// export2-apple-ml: Native macOS Apple Vision + Apple Neural Engine (ANE) Core ML helper for Export2.
// Compiled directly with `/usr/bin/swiftc -O` (zero external dependencies).

import AppKit
import AVFoundation
import CoreImage
import CoreMedia
import CoreML
import Foundation
import Vision

struct ProbeOutput: Codable {
    let arch: String
    let osVersion: String
    let visionSubjectCutout: Bool
    let visionOcr: Bool
    let visionSaliency: Bool
    let visionClassify: Bool
    let visionDeskew: Bool
    let coremlAne: Bool
    let modelsDir: String
    let cachedModels: [String]
}

struct OcrBlock: Codable {
    let text: String
    let confidence: Float
    let bbox: [Double]
}

struct OcrOutput: Codable {
    let text: String
    let blocks: [OcrBlock]
    let elapsedMs: Int
}

struct ClassifyItem: Codable {
    let label: String
    let confidence: Float
}

struct ClassifyOutput: Codable {
    let labels: [ClassifyItem]
    let elapsedMs: Int
}

struct AneOutput: Codable {
    let model: String
    let computeUnits: String
    let outputPath: String
    let width: Int
    let height: Int
    let elapsedMs: Int
}

func modelsDirectory() -> URL {
    let home = FileManager.default.homeDirectoryForCurrentUser
    let dir = home.appendingPathComponent(".config/export2/models", isDirectory: true)
    try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    return dir
}

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data(("export2-apple-ml error: " + message + "\n").utf8))
    exit(1)
}

func loadCIImage(_ path: String) -> CIImage {
    let url = URL(fileURLWithPath: path)
    guard let img = CIImage(contentsOf: url) else {
        fail("failed to load image at \(path)")
    }
    return img
}

func loadCGImage(_ path: String) -> CGImage {
    let url = URL(fileURLWithPath: path)
    guard let src = CGImageSourceCreateWithURL(url as CFURL, nil),
          let cg = CGImageSourceCreateImageAtIndex(src, 0, nil) else {
        fail("failed to decode CGImage at \(path)")
    }
    return cg
}

func savePNG(_ ciImage: CIImage, to path: String) {
    let context = CIContext(options: [.useSoftwareRenderer: false])
    let extent = ciImage.extent.integral
    guard extent.width > 0, extent.height > 0,
          let cg = context.createCGImage(ciImage, from: extent) else {
        fail("failed to render output CGImage")
    }
    let rep = NSBitmapImageRep(cgImage: cg)
    guard let data = rep.representation(using: .png, properties: [:]) else {
        fail("failed to encode PNG")
    }
    do {
        let outUrl = URL(fileURLWithPath: path)
        try FileManager.default.createDirectory(
            at: outUrl.deletingLastPathComponent(),
            withIntermediateDirectories: true
        )
        try data.write(to: outUrl)
    } catch {
        fail("failed writing \(path): \(error.localizedDescription)")
    }
}

func printJSON<T: Encodable>(_ value: T) {
    let enc = JSONEncoder()
    enc.outputFormatting = [.prettyPrinted, .sortedKeys]
    guard let data = try? enc.encode(value), let str = String(data: data, encoding: .utf8) else {
        fail("JSON encoding failed")
    }
    print(str)
}

func runProbe() {
    let dir = modelsDirectory()
    let items = (try? FileManager.default.contentsOfDirectory(atPath: dir.path)) ?? []
    let models = items.filter {
        $0.hasSuffix(".mlmodelc") || $0.hasSuffix(".mlpackage") || $0.hasSuffix(".mlmodel")
    }.sorted()
    let v = ProcessInfo.processInfo.operatingSystemVersion
    let ver = "\(v.majorVersion).\(v.minorVersion).\(v.patchVersion)"
    let subjectSupported: Bool
    if #available(macOS 14.0, *) {
        subjectSupported = true
    } else {
        subjectSupported = false
    }
    #if arch(arm64)
    let arch = "arm64"
    let ane = true
    #else
    let arch = "x86_64"
    let ane = false
    #endif
    printJSON(ProbeOutput(
        arch: arch,
        osVersion: ver,
        visionSubjectCutout: subjectSupported,
        visionOcr: true,
        visionSaliency: true,
        visionClassify: true,
        visionDeskew: true,
        coremlAne: ane,
        modelsDir: dir.path,
        cachedModels: models
    ))
}

func runCutout(inputPath: String, outputPath: String) {
    guard #available(macOS 14.0, *) else {
        fail("VNGenerateForegroundInstanceMaskRequest requires macOS 14+")
    }
    let input = loadCIImage(inputPath)
    let request = VNGenerateForegroundInstanceMaskRequest()
    let handler = VNImageRequestHandler(ciImage: input, options: [:])
    do {
        try handler.perform([request])
    } catch {
        fail("Vision subject cutout failed: \(error.localizedDescription)")
    }
    guard let obs = request.results?.first, !obs.allInstances.isEmpty else {
        fail("no foreground subject detected")
    }
    do {
        let maskBuffer = try obs.generateScaledMaskForImage(forInstances: obs.allInstances, from: handler)
        let maskImg = CIImage(cvPixelBuffer: maskBuffer)
        let clearBg = CIImage(color: .clear).cropped(to: input.extent)
        guard let blend = CIFilter(name: "CIBlendWithMask") else {
            fail("CIBlendWithMask unavailable")
        }
        blend.setValue(input, forKey: kCIInputImageKey)
        blend.setValue(clearBg, forKey: kCIInputBackgroundImageKey)
        blend.setValue(maskImg, forKey: kCIInputMaskImageKey)
        guard let out = blend.outputImage?.cropped(to: input.extent) else {
            fail("failed compositing cutout mask")
        }
        savePNG(out, to: outputPath)
    } catch {
        fail("mask generation failed: \(error.localizedDescription)")
    }
}

func runSmartCrop(inputPath: String, outputPath: String, ratioW: Double, ratioH: Double, outWidth: Double) {
    let input = loadCIImage(inputPath)
    let extent = input.extent
    let handler = VNImageRequestHandler(ciImage: input, options: [:])
    let salReq = VNGenerateAttentionBasedSaliencyImageRequest()
    let faceReq = VNDetectFaceRectanglesRequest()
    try? handler.perform([salReq, faceReq])

    var focusBoxes: [CGRect] = []
    if let faces = faceReq.results {
        for f in faces {
            focusBoxes.append(f.boundingBox)
        }
    }
    if focusBoxes.isEmpty, let sal = salReq.results?.first, let objs = sal.salientObjects {
        for o in objs {
            focusBoxes.append(o.boundingBox)
        }
    }

    var focusNorm = CGRect(x: 0.25, y: 0.25, width: 0.5, height: 0.5)
    if let first = focusBoxes.first {
        focusNorm = focusBoxes.dropFirst().reduce(first) { $0.union($1) }
    }

    let centerX = extent.minX + focusNorm.midX * extent.width
    let centerY = extent.minY + focusNorm.midY * extent.height
    let targetAspect = max(0.05, ratioW / max(0.05, ratioH))
    let srcAspect = extent.width / max(1.0, extent.height)

    let cropW: CGFloat
    let cropH: CGFloat
    if srcAspect > targetAspect {
        cropH = extent.height
        cropW = cropH * targetAspect
    } else {
        cropW = extent.width
        cropH = cropW / targetAspect
    }

    var cropX = centerX - cropW * 0.5
    var cropY = centerY - cropH * 0.5
    cropX = max(extent.minX, min(cropX, extent.maxX - cropW))
    cropY = max(extent.minY, min(cropY, extent.maxY - cropH))

    var cropped = input.cropped(to: CGRect(x: cropX, y: cropY, width: cropW, height: cropH))
    cropped = cropped.transformed(by: CGAffineTransform(translationX: -cropped.extent.minX, y: -cropped.extent.minY))

    if outWidth > 0 {
        let scale = outWidth / max(1.0, cropped.extent.width)
        cropped = cropped.transformed(by: CGAffineTransform(scaleX: scale, y: scale))
    }
    savePNG(cropped, to: outputPath)
}

func runOcr(inputPath: String) {
    let t0 = Date()
    let cg = loadCGImage(inputPath)
    let req = VNRecognizeTextRequest()
    req.recognitionLevel = .accurate
    req.usesLanguageCorrection = true
    let handler = VNImageRequestHandler(cgImage: cg, options: [:])
    do {
        try handler.perform([req])
    } catch {
        fail("Vision OCR failed: \(error.localizedDescription)")
    }
    var blocks: [OcrBlock] = []
    var lines: [String] = []
    for obs in req.results ?? [] {
        if let top = obs.topCandidates(1).first {
            let b = obs.boundingBox
            blocks.append(OcrBlock(
                text: top.string,
                confidence: top.confidence,
                bbox: [b.minX, b.minY, b.width, b.height]
            ))
            lines.append(top.string)
        }
    }
    let ms = Int(Date().timeIntervalSince(t0) * 1000.0)
    printJSON(OcrOutput(text: lines.joined(separator: "\n"), blocks: blocks, elapsedMs: ms))
}

func runClassify(inputPath: String, topN: Int) {
    let t0 = Date()
    let cg = loadCGImage(inputPath)
    let req = VNClassifyImageRequest()
    let handler = VNImageRequestHandler(cgImage: cg, options: [:])
    do {
        try handler.perform([req])
    } catch {
        fail("Vision classify failed: \(error.localizedDescription)")
    }
    let labels = (req.results ?? [])
        .filter { $0.confidence >= 0.08 }
        .prefix(max(1, topN))
        .map { ClassifyItem(label: $0.identifier, confidence: $0.confidence) }
    let ms = Int(Date().timeIntervalSince(t0) * 1000.0)
    printJSON(ClassifyOutput(labels: Array(labels), elapsedMs: ms))
}

func runRedact(inputPath: String, outputPath: String, redactFaces: Bool, redactText: Bool, blurRadius: Double) {
    let input = loadCIImage(inputPath)
    let extent = input.extent
    let handler = VNImageRequestHandler(ciImage: input, options: [:])
    var requests: [VNRequest] = []
    let faceReq = VNDetectFaceRectanglesRequest()
    let textReq = VNRecognizeTextRequest()
    textReq.recognitionLevel = .fast
    if redactFaces { requests.append(faceReq) }
    if redactText { requests.append(textReq) }
    if !requests.isEmpty {
        try? handler.perform(requests)
    }

    var boxes: [CGRect] = []
    if redactFaces {
        for f in faceReq.results ?? [] { boxes.append(f.boundingBox) }
    }
    if redactText {
        for t in textReq.results ?? [] { boxes.append(t.boundingBox) }
    }
    if boxes.isEmpty {
        savePNG(input, to: outputPath)
        return
    }

    let blurred = input
        .clampedToExtent()
        .applyingFilter("CIGaussianBlur", parameters: [kCIInputRadiusKey: max(4.0, blurRadius)])
        .cropped(to: extent)

    var mask = CIImage(color: .black).cropped(to: extent)
    let white = CIImage(color: .white)
    for norm in boxes {
        let rect = CGRect(
            x: extent.minX + norm.minX * extent.width,
            y: extent.minY + norm.minY * extent.height,
            width: norm.width * extent.width,
            height: norm.height * extent.height
        ).insetBy(dx: -4, dy: -4).intersection(extent)
        if rect.width > 0 && rect.height > 0 {
            mask = white.cropped(to: rect).composited(over: mask)
        }
    }

    guard let blend = CIFilter(name: "CIBlendWithMask") else {
        fail("CIBlendWithMask unavailable")
    }
    blend.setValue(blurred, forKey: kCIInputImageKey)
    blend.setValue(input, forKey: kCIInputBackgroundImageKey)
    blend.setValue(mask, forKey: kCIInputMaskImageKey)
    guard let out = blend.outputImage?.cropped(to: extent) else {
        fail("failed redaction blend")
    }
    savePNG(out, to: outputPath)
}

func runDeskew(inputPath: String, outputPath: String) {
    let input = loadCIImage(inputPath)
    let extent = input.extent
    let req = VNDetectDocumentSegmentationRequest()
    let handler = VNImageRequestHandler(ciImage: input, options: [:])
    try? handler.perform([req])
    guard let doc = req.results?.first else {
        // Fallback: no document quadrilateral found, return original cleanly
        savePNG(input, to: outputPath)
        return
    }
    let pt = { (p: CGPoint) -> CIVector in
        CIVector(x: extent.minX + p.x * extent.width, y: extent.minY + p.y * extent.height)
    }
    guard let filt = CIFilter(name: "CIPerspectiveCorrection") else {
        fail("CIPerspectiveCorrection unavailable")
    }
    filt.setValue(input, forKey: kCIInputImageKey)
    filt.setValue(pt(doc.topLeft), forKey: "inputTopLeft")
    filt.setValue(pt(doc.topRight), forKey: "inputTopRight")
    filt.setValue(pt(doc.bottomLeft), forKey: "inputBottomLeft")
    filt.setValue(pt(doc.bottomRight), forKey: "inputBottomRight")
    guard let out = filt.outputImage else {
        savePNG(input, to: outputPath)
        return
    }
    savePNG(out, to: outputPath)
}

func compileOrLoadModel(_ rawPath: String, computeUnits: MLComputeUnits) -> (MLModel, String) {
    let fm = FileManager.default
    var candidate = URL(fileURLWithPath: rawPath)
    if !fm.fileExists(atPath: candidate.path) {
        let inCache = modelsDirectory().appendingPathComponent(rawPath)
        if fm.fileExists(atPath: inCache.path) {
            candidate = inCache
        } else {
            fail("Core ML model not found: \(rawPath)")
        }
    }
    let compiledUrl: URL
    if candidate.pathExtension == "mlmodelc" {
        compiledUrl = candidate
    } else {
        let cacheDest = modelsDirectory()
            .appendingPathComponent(candidate.deletingPathExtension().lastPathComponent + ".mlmodelc")
        if fm.fileExists(atPath: cacheDest.path) {
            compiledUrl = cacheDest
        } else {
            do {
                let tmpCompiled = try MLModel.compileModel(at: candidate)
                try? fm.removeItem(at: cacheDest)
                try fm.copyItem(at: tmpCompiled, to: cacheDest)
                compiledUrl = cacheDest
            } catch {
                fail("MLModel.compileModel failed: \(error.localizedDescription)")
            }
        }
    }
    let cfg = MLModelConfiguration()
    cfg.computeUnits = computeUnits
    do {
        let model = try MLModel(contentsOf: compiledUrl, configuration: cfg)
        return (model, compiledUrl.lastPathComponent)
    } catch {
        fail("failed loading Core ML model: \(error.localizedDescription)")
    }
}

func renderPixelBuffer(_ ciImage: CIImage, width: Int, height: Int, pixelFormat: OSType) -> CVPixelBuffer {
    var pb: CVPixelBuffer?
    let attrs: [String: Any] = [
        kCVPixelBufferCGImageCompatibilityKey as String: true,
        kCVPixelBufferCGBitmapContextCompatibilityKey as String: true,
    ]
    let status = CVPixelBufferCreate(kCFAllocatorDefault, width, height, pixelFormat, attrs as CFDictionary, &pb)
    guard status == kCVReturnSuccess, let buffer = pb else {
        fail("CVPixelBufferCreate failed")
    }
    let sx = CGFloat(width) / max(1.0, ciImage.extent.width)
    let sy = CGFloat(height) / max(1.0, ciImage.extent.height)
    let scaled = ciImage
        .transformed(by: CGAffineTransform(translationX: -ciImage.extent.minX, y: -ciImage.extent.minY))
        .transformed(by: CGAffineTransform(scaleX: sx, y: sy))
    let ctx = CIContext(options: [.useSoftwareRenderer: false])
    ctx.render(scaled, to: buffer)
    return buffer
}

func multiArrayToCIImage(_ array: MLMultiArray) -> CIImage? {
    let shape = array.shape.map { $0.intValue }
    guard shape.count >= 2 else { return nil }
    let h = shape[shape.count - 2]
    let w = shape[shape.count - 1]
    guard w > 0, h > 0 else { return nil }
    let count = w * h
    var minVal = Double.greatestFiniteMagnitude
    var maxVal = -Double.greatestFiniteMagnitude
    for i in 0..<count {
        let v = array[i].doubleValue
        if v < minVal { minVal = v }
        if v > maxVal { maxVal = v }
    }
    let span = max(1e-6, maxVal - minVal)
    var rgba = [UInt8](repeating: 255, count: count * 4)
    for i in 0..<count {
        let norm = UInt8(max(0, min(255, Int(((array[i].doubleValue - minVal) / span) * 255.0))))
        rgba[i * 4] = norm
        rgba[i * 4 + 1] = norm
        rgba[i * 4 + 2] = norm
        rgba[i * 4 + 3] = 255
    }
    let data = Data(rgba)
    return CIImage(
        bitmapData: data,
        bytesPerRow: w * 4,
        size: CGSize(width: w, height: h),
        format: .RGBA8,
        colorSpace: CGColorSpaceCreateDeviceRGB()
    )
}

func runAneInfer(modelPath: String, inputPath: String, outputPath: String, computeStr: String) {
    let t0 = Date()
    let units: MLComputeUnits
    switch computeStr.lowercased() {
    case "ane", "neural", "cpuandneuralengine":
        units = .cpuAndNeuralEngine
    case "gpu", "cpuandgpu":
        units = .cpuAndGPU
    case "cpu", "cpuonly":
        units = .cpuOnly
    default:
        units = .all
    }
    let (model, modelName) = compileOrLoadModel(modelPath, computeUnits: units)
    guard let (inName, inDesc) = model.modelDescription.inputDescriptionsByName.first(where: { $0.value.type == .image }),
          let constraint = inDesc.imageConstraint else {
        fail("model \(modelName) has no image input feature")
    }
    let ciIn = loadCIImage(inputPath)
    let pb = renderPixelBuffer(ciIn, width: constraint.pixelsWide, height: constraint.pixelsHigh, pixelFormat: constraint.pixelFormatType)
    let provider: MLDictionaryFeatureProvider
    do {
        provider = try MLDictionaryFeatureProvider(dictionary: [inName: MLFeatureValue(pixelBuffer: pb)])
    } catch {
        fail("failed building MLFeatureProvider: \(error.localizedDescription)")
    }
    let prediction: MLFeatureProvider
    do {
        prediction = try model.prediction(from: provider)
    } catch {
        fail("ANE Core ML inference failed: \(error.localizedDescription)")
    }

    var outImage: CIImage?
    for name in prediction.featureNames {
        guard let val = prediction.featureValue(for: name) else { continue }
        if let outPb = val.imageBufferValue {
            outImage = CIImage(cvPixelBuffer: outPb)
            break
        }
        if let arr = val.multiArrayValue, let img = multiArrayToCIImage(arr) {
            outImage = img
            break
        }
    }
    guard let finalImg = outImage else {
        fail("model produced no image or multi-array output")
    }
    savePNG(finalImg, to: outputPath)
    let ms = Int(Date().timeIntervalSince(t0) * 1000.0)
    printJSON(AneOutput(
        model: modelName,
        computeUnits: computeStr,
        outputPath: outputPath,
        width: Int(finalImg.extent.width),
        height: Int(finalImg.extent.height),
        elapsedMs: ms
    ))
}

func runVideoTranscode(
    inputPath: String,
    outputPath: String,
    codec: String,
    startSecs: Double?,
    durationSecs: Double?,
    mute: Bool,
    faststart: Bool
) {
    let inUrl = URL(fileURLWithPath: inputPath)
    let outUrl = URL(fileURLWithPath: outputPath)
    let asset = AVURLAsset(url: inUrl)

    let exportAsset: AVAsset
    if mute {
        let comp = AVMutableComposition()
        let videoTracks = asset.tracks(withMediaType: .video)
        guard let srcVideo = videoTracks.first,
              let dstVideo = comp.addMutableTrack(
                  withMediaType: .video,
                  preferredTrackID: kCMPersistentTrackID_Invalid
              ) else {
            fail("no video track found in \(inputPath)")
        }
        let fullRange = CMTimeRange(start: .zero, duration: asset.duration)
        do {
            try dstVideo.insertTimeRange(fullRange, of: srcVideo, at: .zero)
            dstVideo.preferredTransform = srcVideo.preferredTransform
        } catch {
            fail("failed muting composition: \(error.localizedDescription)")
        }
        exportAsset = comp
    } else {
        exportAsset = asset
    }

    let preset: String
    switch codec.lowercased() {
    case "hevc", "h265":
        preset = AVAssetExportPresetHEVCHighestQuality
    case "prores":
        preset = AVAssetExportPresetAppleProRes422LPCM
    default:
        preset = AVAssetExportPresetHighestQuality
    }

    guard let session = AVAssetExportSession(asset: exportAsset, presetName: preset) else {
        fail("failed initializing AVAssetExportSession with preset \(preset)")
    }

    try? FileManager.default.removeItem(at: outUrl)
    try? FileManager.default.createDirectory(
        at: outUrl.deletingLastPathComponent(),
        withIntermediateDirectories: true
    )

    session.outputURL = outUrl
    let ext = outUrl.pathExtension.lowercased()
    if ext == "mov" {
        session.outputFileType = .mov
    } else if ext == "m4v" {
        session.outputFileType = .m4v
    } else {
        session.outputFileType = .mp4
    }
    session.shouldOptimizeForNetworkUse = faststart

    if let s = startSecs {
        let startTime = CMTime(seconds: max(0.0, s), preferredTimescale: 600)
        let durTime: CMTime
        if let d = durationSecs, d > 0 {
            durTime = CMTime(seconds: d, preferredTimescale: 600)
        } else {
            durTime = CMTimeSubtract(exportAsset.duration, startTime)
        }
        session.timeRange = CMTimeRange(start: startTime, duration: durTime)
    } else if let d = durationSecs, d > 0 {
        session.timeRange = CMTimeRange(
            start: .zero,
            duration: CMTime(seconds: d, preferredTimescale: 600)
        )
    }

    let sem = DispatchSemaphore(value: 0)
    session.exportAsynchronously {
        sem.signal()
    }
    sem.wait()

    if session.status != .completed {
        let msg = session.error?.localizedDescription ?? "status \(session.status.rawValue)"
        fail("AVFoundation export failed: \(msg)")
    }
}

// Entrypoint dispatch
let args = CommandLine.arguments
guard args.count >= 2 else {
    fail("usage: export2-apple-ml <probe|cutout|smart-crop|ocr|classify|redact|deskew|ane-infer|video-transcode>")
}

switch args[1] {
case "probe":
    runProbe()
case "cutout":
    guard args.count >= 4 else { fail("usage: cutout <in> <out>") }
    runCutout(inputPath: args[2], outputPath: args[3])
case "smart-crop":
    guard args.count >= 7 else { fail("usage: smart-crop <in> <out> <ratio_w> <ratio_h> <width>") }
    runSmartCrop(
        inputPath: args[2],
        outputPath: args[3],
        ratioW: Double(args[4]) ?? 1.0,
        ratioH: Double(args[5]) ?? 1.0,
        outWidth: Double(args[6]) ?? 0.0
    )
case "ocr":
    guard args.count >= 3 else { fail("usage: ocr <in>") }
    runOcr(inputPath: args[2])
case "classify":
    guard args.count >= 3 else { fail("usage: classify <in> [top_n]") }
    let topN = args.count >= 4 ? (Int(args[3]) ?? 8) : 8
    runClassify(inputPath: args[2], topN: topN)
case "redact":
    guard args.count >= 4 else { fail("usage: redact <in> <out> [--faces] [--text] [--radius N]") }
    let hasFaces = args.contains("--faces")
    let hasText = args.contains("--text")
    var radius = 14.0
    if let rIdx = args.firstIndex(of: "--radius"), rIdx + 1 < args.count {
        radius = Double(args[rIdx + 1]) ?? 14.0
    }
    runRedact(
        inputPath: args[2],
        outputPath: args[3],
        redactFaces: hasFaces || !hasText,
        redactText: hasText,
        blurRadius: radius
    )
case "deskew":
    guard args.count >= 4 else { fail("usage: deskew <in> <out>") }
    runDeskew(inputPath: args[2], outputPath: args[3])
case "ane-infer":
    guard args.count >= 5 else { fail("usage: ane-infer <model> <in> <out> [compute]") }
    let compute = args.count >= 6 ? args[5] : "ane"
    runAneInfer(modelPath: args[2], inputPath: args[3], outputPath: args[4], computeStr: compute)
case "video-transcode":
    guard args.count >= 4 else {
        fail("usage: video-transcode <in> <out> [--codec h264|hevc|prores] [--start s] [--duration s] [--mute] [--faststart]")
    }
    var codec = "h264"
    var startS: Double? = nil
    var durS: Double? = nil
    if let i = args.firstIndex(of: "--codec"), i + 1 < args.count { codec = args[i + 1] }
    if let i = args.firstIndex(of: "--start"), i + 1 < args.count { startS = Double(args[i + 1]) }
    if let i = args.firstIndex(of: "--duration"), i + 1 < args.count { durS = Double(args[i + 1]) }
    runVideoTranscode(
        inputPath: args[2],
        outputPath: args[3],
        codec: codec,
        startSecs: startS,
        durationSecs: durS,
        mute: args.contains("--mute"),
        faststart: args.contains("--faststart")
    )
default:
    fail("unknown subcommand: \(args[1])")
}
