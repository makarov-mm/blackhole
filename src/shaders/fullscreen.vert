// One oversized triangle covering the viewport: (-1,-1), (3,-1), (-1,3).
// The #version line is prepended by the renderer.

out vec2 vNdc;

void main() {
    vNdc = vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0);
    gl_Position = vec4(vNdc, 0.0, 1.0);
}
