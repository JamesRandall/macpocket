import PocketKit
import CGtk
import Foundation

/// Draws the console's picture with OpenGL, with black round it if the window's another shape: the Mac's Metal, line for line.
@MainActor
final class Renderer {
    private var program: GLuint = 0, vertices: GLuint = 0, texture: GLuint = 0
    private var size = (width: 0, height: 0), aspect = 160.0 / 152
    private var uniforms: [String: GLint] = [:]
    private var shown: UInt64 = .max, shownAt: UInt64 = .max
    private weak var showing: EmulatorHost?
    /// Whose picture the window last had.
    private(set) weak var drawn: EmulatorHost?
    private(set) var failure: String?

    static func place(shown a: Double, in s: CGSize) -> CGRect {
        var w = s.width, h = s.width / a
        if h > s.height { h = s.height; w = h * a }
        return CGRect(x: (s.width - w) / 2, y: (s.height - h) / 2, width: w, height: h)
    }

    // (All of it's done with the area's context current.)
    func setUp() {
        let header = linux_gl_is_es() != 0 ? "#version 300 es\nprecision highp float;\nprecision highp int;\n" : "#version 150\n"
        guard let v = compile(GLenum(GL_VERTEX_SHADER), header + Self.vertexShader), let f = compile(GLenum(GL_FRAGMENT_SHADER), header + Self.fragmentShader) else { return }
        program = linux_gl_create_program()
        linux_gl_attach_shader(program, v)
        linux_gl_attach_shader(program, f)
        linux_gl_link_program(program)
        linux_gl_delete_shader(v)
        linux_gl_delete_shader(f)
        guard linux_gl_program_ok(program) != 0 else { return fail { linux_gl_program_log(program, $0, $1) } }
        vertices = linux_gl_gen_vertex_array()
        texture = linux_gl_gen_texture()
        linux_gl_bind_texture(0, texture)
        linux_gl_texture_parameters()
        (size, showing) = ((0, 0), nil)
    }
    func tearDown() {
        if program != 0 { linux_gl_delete_program(program) }
        if texture != 0 { linux_gl_delete_texture(texture) }
        if vertices != 0 { linux_gl_delete_vertex_array(vertices) }
        (program, texture, vertices) = (0, 0, 0)
    }
    private func compile(_ type: GLenum, _ source: String) -> GLuint? {
        let s = linux_gl_create_shader(type)
        linux_gl_shader_source(s, source)
        linux_gl_compile_shader(s)
        guard linux_gl_shader_ok(s) != 0 else { fail { linux_gl_shader_log(s, $0, $1) }; linux_gl_delete_shader(s); return nil }
        return s
    }
    private func fail(_ log: (UnsafeMutablePointer<CChar>, GLsizei) -> Void) {
        var b = [CChar](repeating: 0, count: 4096)
        b.withUnsafeMutableBufferPointer { log($0.baseAddress!, GLsizei($0.count)) }
        failure = String(cString: b)
        NSLog("\(App.name): OpenGL: \(failure!)")
    }

    /// Whether there's something it hasn't drawn.
    var isBehind: Bool {
        let h = Machine.shared.host
        return h !== showing || h.map { let p = $0.published; return p.picture.number != shown || p.now != shownAt } ?? false
    }
    private func set(_ n: String, _ v: Int) { linux_gl_uniform1i(at(n), GLint(v)) }
    private func set(_ n: String, _ v: Double) { linux_gl_uniform1f(at(n), GLfloat(v)) }
    private func at(_ n: String) -> GLint {
        if let l = uniforms[n] { return l }
        let l = linux_gl_uniform_location(program, n)
        uniforms[n] = l
        return l
    }

    func draw(width: Int, height: Int) {
        linux_gl_viewport(0, 0, GLsizei(width), GLsizei(height))
        linux_gl_clear(0, 0, 0)
        let host = Machine.shared.host
        let new = host !== showing
        showing = host
        drawn = host
        guard program != 0, let p = host?.published else { return }
        linux_gl_bind_texture(0, texture)
        if new || p.picture.number != shown || p.now != shownAt {
            let f = p.picture
            (shown, shownAt, aspect) = (f.number, p.now, f.aspect)
            f.pixels.withUnsafeBytes { b in
                if size == (f.width, f.height) { linux_gl_texture_subimage(GLsizei(f.width), GLsizei(f.height), b.baseAddress) } else {
                    linux_gl_texture_image(GLsizei(f.width), GLsizei(f.height), b.baseAddress)
                    size = (f.width, f.height)
                }
            }
        }
        let r = Self.place(shown: aspect, in: CGSize(width: width, height: height))
        linux_gl_viewport(GLint(r.minX.rounded()), GLint(r.minY.rounded()), GLsizei(r.width.rounded()), GLsizei(r.height.rounded()))
        linux_gl_use_program(program)
        set("t", 0)
        let style = switch AppSettings.shared.displayStyle { case .sharp: 0; case .smooth: 1; case .lcd: 2 }
        set("style", style)
        set("grey", Machine.shared.isGrey ? 1 : 0)
        set("perDot", r.height / Double(size.height))
        linux_gl_bind_vertex_array(vertices)
        linux_gl_draw_quad()
        linux_gl_bind_vertex_array(0)
        linux_gl_use_program(0)
    }

    /// The picture as the window would show it.
    func image(width: Int, height: Int) -> CGImage? {
        guard program != 0 else { return nil }
        ConsoleWindow.area?.makeCurrent()
        let old = linux_gl_framebuffer_binding()
        var target: GLuint = 0
        let f = linux_gl_offscreen(GLsizei(width), GLsizei(height), &target)
        defer { linux_gl_delete_offscreen(f, target, old) }
        draw(width: width, height: height)
        var px = [UInt32](repeating: 0, count: width * height)
        px.withUnsafeMutableBytes { linux_gl_read_pixels(0, 0, GLsizei(width), GLsizei(height), $0.baseAddress) }
        // (From the bottom up.)
        return CGImage(width: width, height: height, pixels: (0..<height).reversed().flatMap { px[$0 * width..<($0 + 1) * width] })
    }

    private static let vertexShader = """
    out vec2 uv;
    void main() {
        vec2 c = vec2((gl_VertexID & 1) == 0 ? -1.0 : 1.0, gl_VertexID < 2 ? -1.0 : 1.0);
        gl_Position = vec4(c, 0.0, 1.0);
        uv = vec2((c.x + 1.0) * 0.5, (1.0 - c.y) * 0.5);
    }
    """

    private static let fragmentShader = """
    in vec2 uv;
    out vec4 result;
    uniform sampler2D t;
    uniform int style, grey;
    uniform float perDot;
    #define saturate(x) clamp(x, 0.0, 1.0)

    // Whole pixels, with only their edges blended: no shimmer at odd sizes.
    vec2 crisp(vec2 at, vec2 size) {
        vec2 p = at * size, seam = floor(p + 0.5), w = fwidth(p);
        return (seam + clamp((p - seam) / w, -0.5, 0.5)) / size;
    }
    // The colour screen had no light of its own: colours a little soft, over a back that's never black.
    vec3 colourScreen(vec3 c) {
        c = pow(c, vec3(2.2));
        c = vec3(c.r * 0.86 + c.g * 0.12 + c.b * 0.02, c.r * 0.06 + c.g * 0.82 + c.b * 0.12, c.r * 0.04 + c.g * 0.12 + c.b * 0.84);
        return c * 0.94 + vec3(0.010, 0.011, 0.014);
    }
    // The grey one: dark ink over a pale, faintly blue-green back.
    const vec3 paper = vec3(0.76, 0.80, 0.76), ink = vec3(0.13, 0.15, 0.19);
    float darkness(vec3 c) { return 1.0 - dot(c, vec3(0.3, 0.59, 0.11)); }

    void main() {
        vec2 size = vec2(textureSize(t, 0));
        vec3 c = texture(t, style == 1 ? uv : crisp(uv, size)).rgb;
        if (style != 2) { result = vec4(c, 1.0); return; }
        // Between the dots, which need some room to be seen.
        float strength = saturate((perDot - 2.0) / 2.0);
        vec2 p = fract(uv * size);
        float w = 0.5 / perDot;
        if (grey == 1) {
            vec2 edge = smoothstep(vec2(0.0), vec2(0.08 + w), p) * smoothstep(vec2(0.0), vec2(0.08 + w), 1.0 - p);
            float gap = mix(1.0, 0.35 + 0.65 * edge.x * edge.y, strength);
            // Each dark dot's shadow falls on the back, down and to the right.
            float shade = darkness(texture(t, crisp(uv - 0.4 / size, size)).rgb);
            vec3 back = paper * (1.0 - 0.16 * shade * strength);
            result = vec4(mix(back, ink, darkness(c) * gap), 1.0);
            return;
        }
        // Each dot's three stripes, side by side, with a dark line round the lot.
        c = colourScreen(c);
        float across = smoothstep(0.0, 0.09 + w, p.x) * smoothstep(0.0, 0.09 + w, 1.0 - p.x);
        float down = smoothstep(0.0, 0.11 + w, p.y) * smoothstep(0.0, 0.11 + w, 1.0 - p.y);
        vec3 stripe = 0.82 + 0.32 * saturate(1.0 - 2.2 * abs(p.x - vec3(1.0, 3.0, 5.0) / 6.0));
        vec3 lit = c * stripe * (0.60 + 0.40 * across) * (0.55 + 0.45 * down) * 1.24;
        result = vec4(pow(saturate(mix(c, lit, strength)), vec3(1.0 / 2.2)), 1.0);
    }
    """
}
