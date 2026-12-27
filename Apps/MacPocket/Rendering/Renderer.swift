import MetalKit
import PocketKit

/// Draws the console's picture with Metal, with black round it if the window's another shape.
@MainActor
final class Renderer: NSObject, MTKViewDelegate {
    let device: MTLDevice
    private let queue: MTLCommandQueue
    private let pipeline: MTLRenderPipelineState
    private var texture: MTLTexture?
    private var shown: UInt64 = .max
    private var shownAt: UInt64 = .max
    private weak var showing: EmulatorHost?
    /// Whose picture the window last had.
    private(set) weak var drawn: EmulatorHost?
    private(set) var aspect = 160.0 / 152

    static func place(shown a: Double, in s: CGSize) -> CGRect {
        var w = s.width, h = s.width / a
        if h > s.height { h = s.height; w = h * a }
        return CGRect(x: (s.width - w) / 2, y: (s.height - h) / 2, width: w, height: h)
    }

    struct Uniforms { var style: UInt32, grey: UInt32, perDot: Float, pad: Float = 0 }

    init?(device: MTLDevice, format: MTLPixelFormat) {
        guard let q = device.makeCommandQueue() else { return nil }
        self.device = device
        queue = q
        do {
            let library = try device.makeLibrary(source: Self.shaders, options: nil)
            let d = MTLRenderPipelineDescriptor()
            d.vertexFunction = library.makeFunction(name: "vertexMain")
            d.fragmentFunction = library.makeFunction(name: "fragmentMain")
            d.colorAttachments[0].pixelFormat = format
            pipeline = try device.makeRenderPipelineState(descriptor: d)
        } catch {
            NSLog("MacPocket: Metal: \(error)")
            return nil
        }
        super.init()
    }

    func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {}

    func draw(in view: MTKView) {
        guard let pass = view.currentRenderPassDescriptor, let drawable = view.currentDrawable, let c = queue.makeCommandBuffer() else { return }
        encode(c, pass, view.drawableSize)
        drawn = showing
        c.present(drawable)
        c.commit()
    }

    private func encode(_ c: MTLCommandBuffer, _ pass: MTLRenderPassDescriptor, _ size: CGSize) {
        let host = Machine.shared.host
        if host !== showing { showing = host; texture = nil }
        if let p = host?.published, p.picture.number != shown || p.now != shownAt || texture == nil {
            let f = p.picture
            (shown, shownAt) = (f.number, p.now)
            aspect = f.aspect
            if texture?.width != f.width || texture?.height != f.height {
                let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .rgba8Unorm, width: f.width, height: f.height, mipmapped: false)
                d.usage = .shaderRead
                texture = device.makeTexture(descriptor: d)
            }
            f.pixels.withUnsafeBytes { texture?.replace(region: MTLRegionMake2D(0, 0, f.width, f.height), mipmapLevel: 0, withBytes: $0.baseAddress!, bytesPerRow: f.width * 4) }
        }
        guard let texture, let e = c.makeRenderCommandEncoder(descriptor: pass) else { return }
        let settings = AppSettings.shared
        let r = Self.place(shown: aspect, in: size)
        let (w, h) = (r.width, r.height)
        e.setViewport(MTLViewport(originX: (size.width - w) / 2, originY: (size.height - h) / 2, width: w, height: h, znear: 0, zfar: 1))
        e.setRenderPipelineState(pipeline)
        e.setFragmentTexture(texture, index: 0)
        let style: UInt32 = switch settings.displayStyle { case .sharp: 0; case .smooth: 1; case .lcd: 2 }
        var u = Uniforms(style: style, grey: Machine.shared.isGrey ? 1 : 0, perDot: Float(h) / Float(texture.height))
        e.setFragmentBytes(&u, length: MemoryLayout<Uniforms>.stride, index: 0)
        e.drawPrimitives(type: .triangleStrip, vertexStart: 0, vertexCount: 4)
        e.endEncoding()
    }

    /// The picture as the window would show it.
    func image(width: Int, height: Int) -> CGImage? {
        let d = MTLTextureDescriptor.texture2DDescriptor(pixelFormat: .bgra8Unorm, width: width, height: height, mipmapped: false)
        d.usage = [.renderTarget, .shaderRead]
        d.storageMode = .shared
        guard let t = device.makeTexture(descriptor: d), let c = queue.makeCommandBuffer() else { return nil }
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = t
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].storeAction = .store
        encode(c, pass, CGSize(width: width, height: height))
        c.commit()
        c.waitUntilCompleted()
        var px = [UInt32](repeating: 0, count: width * height)
        t.getBytes(&px, bytesPerRow: width * 4, from: MTLRegionMake2D(0, 0, width, height), mipmapLevel: 0)
        return CGImage.pixels(px.map { $0 & 0xFF00_FF00 | $0 >> 16 & 0xFF | ($0 & 0xFF) << 16 }, width: width, height: height)
    }

    static let shaders = """
    #include <metal_stdlib>
    using namespace metal;
    struct VOut { float4 position [[position]]; float2 uv; };
    struct Uniforms { uint style; uint grey; float perDot; float pad; };

    vertex VOut vertexMain(uint id [[vertex_id]]) {
        float2 c[4] = { float2(-1, -1), float2(1, -1), float2(-1, 1), float2(1, 1) };
        VOut o;
        o.position = float4(c[id], 0, 1);
        o.uv = float2((c[id].x + 1) * 0.5, (1 - c[id].y) * 0.5);
        return o;
    }

    // Whole pixels, with only their edges blended: no shimmer at odd sizes.
    float2 crisp(float2 uv, float2 size) {
        float2 p = uv * size, seam = floor(p + 0.5), w = fwidth(p);
        return (seam + clamp((p - seam) / w, -0.5, 0.5)) / size;
    }
    // The colour screen had no light of its own: colours a little soft, over a back that's never black.
    float3 colourScreen(float3 c) {
        c = pow(c, 2.2);
        c = float3(c.r * 0.86 + c.g * 0.12 + c.b * 0.02, c.r * 0.06 + c.g * 0.82 + c.b * 0.12, c.r * 0.04 + c.g * 0.12 + c.b * 0.84);
        return c * 0.94 + float3(0.010, 0.011, 0.014);
    }
    // The grey one: dark ink over a pale, faintly blue-green back.
    constant float3 paper = float3(0.76, 0.80, 0.76), ink = float3(0.13, 0.15, 0.19);
    float darkness(float3 c) { return 1 - dot(c, float3(0.3, 0.59, 0.11)); }

    fragment float4 fragmentMain(VOut in [[stage_in]], texture2d<float> t [[texture(0)]], constant Uniforms &u [[buffer(0)]]) {
        constexpr sampler linear(filter::linear, address::clamp_to_edge);
        float2 size = float2(t.get_width(), t.get_height());
        float3 c = t.sample(linear, u.style == 1 ? in.uv : crisp(in.uv, size)).rgb;
        if (u.style != 2) { return float4(c, 1); }
        // Between the dots, which need some room to be seen.
        float strength = saturate((u.perDot - 2) / 2);
        float2 p = fract(in.uv * size);
        float w = 0.5 / u.perDot;
        if (u.grey) {
            float2 edge = smoothstep(0, 0.08 + w, p) * smoothstep(0, 0.08 + w, 1 - p);
            float gap = mix(1.0, 0.35 + 0.65 * edge.x * edge.y, strength);
            // Each dark dot's shadow falls on the back, down and to the right.
            float cast = darkness(t.sample(linear, crisp(in.uv - 0.4 / size, size)).rgb);
            float3 back = paper * (1 - 0.16 * cast * strength);
            return float4(mix(back, ink, darkness(c) * gap), 1);
        }
        c = colourScreen(c);
        float across = smoothstep(0, 0.09 + w, p.x) * smoothstep(0, 0.09 + w, 1 - p.x);
        float down = smoothstep(0, 0.11 + w, p.y) * smoothstep(0, 0.11 + w, 1 - p.y);
        float3 stripe = 0.82 + 0.32 * saturate(1 - 2.2 * abs(p.x - float3(1, 3, 5) / 6));
        float3 lit = c * stripe * (0.60 + 0.40 * across) * (0.55 + 0.45 * down) * 1.24;
        return float4(pow(saturate(mix(c, lit, strength)), 1 / 2.2), 1);
    }
    """
}
