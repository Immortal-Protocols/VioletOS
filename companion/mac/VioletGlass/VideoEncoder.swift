import CoreMedia
import CoreVideo
import Foundation
import VideoToolbox

// MARK: - VideoToolbox Low-Latency H.264 Annex-B Encoder (App-Sandbox Safe, 0 B-Frames)

final class GlassH264Encoder {
    private var session: VTCompressionSession?
    private var width: Int32 = 0
    private var height: Int32 = 0
    private var bitrate: Int = 0
    private var frameIndex: Int64 = 0
    private var pixelBuffer: CVPixelBuffer?

    deinit {
        invalidate()
    }

    func invalidate() {
        if let s = session {
            VTCompressionSessionInvalidate(s)
            session = nil
        }
        pixelBuffer = nil
        width = 0
        height = 0
        bitrate = 0
        frameIndex = 0
    }

    private func ensureSession(width: Int32, height: Int32, bitrate: Int) -> Bool {
        if session != nil && self.width == width && self.height == height && self.bitrate == bitrate {
            return true
        }
        invalidate()

        var newSession: VTCompressionSession?
        let status = VTCompressionSessionCreate(
            allocator: nil,
            width: width,
            height: height,
            codecType: kCMVideoCodecType_H264,
            encoderSpecification: nil,
            imageBufferAttributes: nil,
            compressedDataAllocator: nil,
            outputCallback: nil,
            refcon: nil,
            compressionSessionOut: &newSession
        )
        guard status == noErr, let s = newSession else {
            fputs("[VioletGlass] VTCompressionSessionCreate failed: \(status)\n", stderr)
            return false
        }

        VTSessionSetProperty(s, key: kVTCompressionPropertyKey_RealTime, value: kCFBooleanTrue)
        VTSessionSetProperty(s, key: kVTCompressionPropertyKey_AllowFrameReordering, value: kCFBooleanFalse)
        VTSessionSetProperty(s, key: kVTCompressionPropertyKey_ProfileLevel, value: kVTProfileLevel_H264_ConstrainedBaseline_AutoLevel)
        VTSessionSetProperty(s, key: kVTCompressionPropertyKey_AverageBitRate, value: bitrate as CFNumber)
        VTSessionSetProperty(s, key: kVTCompressionPropertyKey_MaxKeyFrameInterval, value: 60 as CFNumber)
        VTSessionSetProperty(s, key: kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration, value: 4.0 as CFNumber)
        VTCompressionSessionPrepareToEncodeFrames(s)

        var pb: CVPixelBuffer?
        let attrs: [CFString: Any] = [
            kCVPixelBufferCGImageCompatibilityKey: true,
            kCVPixelBufferCGBitmapContextCompatibilityKey: true,
            kCVPixelBufferIOSurfacePropertiesKey: [:]
        ]
        let pbStatus = CVPixelBufferCreate(
            nil,
            Int(width),
            Int(height),
            kCVPixelFormatType_32BGRA,
            attrs as CFDictionary,
            &pb
        )
        guard pbStatus == kCVReturnSuccess, let buffer = pb else {
            VTCompressionSessionInvalidate(s)
            return false
        }

        self.session = s
        self.pixelBuffer = buffer
        self.width = width
        self.height = height
        self.bitrate = bitrate
        self.frameIndex = 0
        return true
    }

    func encode(cgImage: CGImage, bitrate: Int, forceKeyframe: Bool) -> (annexB: Data, isKeyframe: Bool, width: Int, height: Int)? {
        // H.264 4:2:0 requires even dimensions
        let evenW = max(16, (cgImage.width & ~1))
        let evenH = max(16, (cgImage.height & ~1))
        let wasReset = (session == nil || self.width != Int32(evenW) || self.height != Int32(evenH) || self.bitrate != bitrate)

        guard ensureSession(width: Int32(evenW), height: Int32(evenH), bitrate: bitrate),
              let s = session,
              let pb = pixelBuffer
        else {
            return nil
        }

        CVPixelBufferLockBaseAddress(pb, [])
        if let base = CVPixelBufferGetBaseAddress(pb),
           let ctx = CGContext(
               data: base,
               width: evenW,
               height: evenH,
               bitsPerComponent: 8,
               bytesPerRow: CVPixelBufferGetBytesPerRow(pb),
               space: CGColorSpaceCreateDeviceRGB(),
               bitmapInfo: CGBitmapInfo.byteOrder32Little.rawValue | CGImageAlphaInfo.premultipliedFirst.rawValue
           )
        {
            ctx.interpolationQuality = .medium
            ctx.draw(cgImage, in: CGRect(x: 0, y: 0, width: evenW, height: evenH))
        }
        CVPixelBufferUnlockBaseAddress(pb, [])

        let needIDR = forceKeyframe || wasReset || (frameIndex == 0)
        let frameProps: CFDictionary? = needIDR
            ? ([kVTEncodeFrameOptionKey_ForceKeyFrame: true] as CFDictionary)
            : nil

        let pts = CMTime(value: frameIndex, timescale: 30)
        let duration = CMTime(value: 1, timescale: 30)
        frameIndex += 1

        var resultData: Data?
        var resultIsKey = false
        let sem = DispatchSemaphore(value: 0)

        let st = VTCompressionSessionEncodeFrame(
            s,
            imageBuffer: pb,
            presentationTimeStamp: pts,
            duration: duration,
            frameProperties: frameProps,
            infoFlagsOut: nil
        ) { status, _, sampleBuf in
            defer { sem.signal() }
            guard status == noErr, let sb = sampleBuf else { return }
            let isKey = Self.sampleIsKeyframe(sb)
            if let annexB = Self.extractAnnexB(from: sb, includeParameterSets: isKey) {
                resultData = annexB
                resultIsKey = isKey
            }
        }

        guard st == noErr else { return nil }
        guard sem.wait(timeout: .now() + 2.0) == .success, let data = resultData, !data.isEmpty else {
            return nil
        }
        return (data, resultIsKey, evenW, evenH)
    }

    private static func sampleIsKeyframe(_ sampleBuffer: CMSampleBuffer) -> Bool {
        guard let attachments = CMSampleBufferGetSampleAttachmentsArray(sampleBuffer, createIfNecessary: false) as? [[CFString: Any]],
              let first = attachments.first
        else {
            return true
        }
        let notSync = (first[kCMSampleAttachmentKey_NotSync] as? Bool) ?? false
        return !notSync
    }

    private static func extractAnnexB(from sampleBuffer: CMSampleBuffer, includeParameterSets: Bool) -> Data? {
        guard let formatDesc = CMSampleBufferGetFormatDescription(sampleBuffer),
              let dataBuffer = CMSampleBufferGetDataBuffer(sampleBuffer)
        else {
            return nil
        }

        let startCode: [UInt8] = [0x00, 0x00, 0x00, 0x01]
        var out = Data()
        var naluHeaderLen: Int32 = 4

        if includeParameterSets {
            var paramCount: Int = 0
            let cntStatus = CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                formatDesc,
                parameterSetIndex: 0,
                parameterSetPointerOut: nil,
                parameterSetSizeOut: nil,
                parameterSetCountOut: &paramCount,
                nalUnitHeaderLengthOut: &naluHeaderLen
            )
            if cntStatus == noErr && paramCount > 0 {
                for idx in 0..<paramCount {
                    var ptr: UnsafePointer<UInt8>?
                    var size: Int = 0
                    let st = CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                        formatDesc,
                        parameterSetIndex: idx,
                        parameterSetPointerOut: &ptr,
                        parameterSetSizeOut: &size,
                        parameterSetCountOut: nil,
                        nalUnitHeaderLengthOut: nil
                    )
                    if st == noErr, let p = ptr, size > 0 {
                        out.append(contentsOf: startCode)
                        out.append(p, count: size)
                    }
                }
            }
        } else {
            _ = CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                formatDesc,
                parameterSetIndex: 0,
                parameterSetPointerOut: nil,
                parameterSetSizeOut: nil,
                parameterSetCountOut: nil,
                nalUnitHeaderLengthOut: nil
            )
        }

        let headerBytes = max(1, min(4, Int(naluHeaderLen)))
        var totalLength: Int = 0
        var rawPtr: UnsafeMutablePointer<Int8>?
        let status = CMBlockBufferGetDataPointer(
            dataBuffer,
            atOffset: 0,
            lengthAtOffsetOut: nil,
            totalLengthOut: &totalLength,
            dataPointerOut: &rawPtr
        )
        guard status == kCMBlockBufferNoErr, let base = rawPtr, totalLength > headerBytes else {
            return nil
        }

        let u8 = UnsafeRawPointer(base).assumingMemoryBound(to: UInt8.self)
        var offset = 0
        while offset + headerBytes <= totalLength {
            var naluLen = 0
            for b in 0..<headerBytes {
                naluLen = (naluLen << 8) | Int(u8[offset + b])
            }
            offset += headerBytes
            guard naluLen > 0 && offset + naluLen <= totalLength else { break }
            out.append(contentsOf: startCode)
            out.append(u8.advanced(by: offset), count: naluLen)
            offset += naluLen
        }

        return out.isEmpty ? nil : out
    }
}
