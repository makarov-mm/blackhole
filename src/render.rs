//! OpenGL renderer (glow): a single full-screen triangle whose fragment shader
//! ray-marches photon geodesics around the black hole.
//!
//! Every method expects the renderer's GL context to be current on the calling
//! thread; `Graphics` makes it current once and keeps it that way.

use glow::HasContext;

use crate::camera::RayBasis;

const VERTEX_SHADER: &str = include_str!("shaders/fullscreen.vert");
const FRAGMENT_SHADER: &str = include_str!("shaders/blackhole.frag");
const GL_HEADER: &str = "#version 330 core\n";
const GLES_HEADER: &str = "#version 300 es\nprecision highp float;\nprecision highp int;\n";

pub struct Renderer {
    program: glow::Program,
    vertex_array: glow::VertexArray,
    u_eye: Option<glow::UniformLocation>,
    u_forward: Option<glow::UniformLocation>,
    u_right: Option<glow::UniformLocation>,
    u_up: Option<glow::UniformLocation>,
    u_time: Option<glow::UniformLocation>,
    u_steps: Option<glow::UniformLocation>,
}

impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        let header = if gl.version().is_embedded {
            GLES_HEADER
        } else {
            GL_HEADER
        };
        let program = create_program(gl, header)?;
        // SAFETY: the context is current (module invariant).
        unsafe {
            // The vertex shader generates the triangle from gl_VertexID, but
            // core profiles still require a bound vertex array object.
            let vertex_array = gl
                .create_vertex_array()
                .inspect_err(|_| gl.delete_program(program))?;
            let uniform = |name| gl.get_uniform_location(program, name);
            Ok(Self {
                u_eye: uniform("uEye"),
                u_forward: uniform("uForward"),
                u_right: uniform("uRight"),
                u_up: uniform("uUp"),
                u_time: uniform("uTime"),
                u_steps: uniform("uSteps"),
                program,
                vertex_array,
            })
        }
    }

    pub fn resize(&self, gl: &glow::Context, width: u32, height: u32) {
        let clamp = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
        // SAFETY: the context is current (module invariant).
        unsafe { gl.viewport(0, 0, clamp(width), clamp(height)) }
    }

    /// Renders one frame; `steps` is the per-ray integration budget.
    pub fn draw(&self, gl: &glow::Context, view: &RayBasis, time: f32, steps: i32) {
        let vectors = [
            (&self.u_eye, view.eye),
            (&self.u_forward, view.forward),
            (&self.u_right, view.right),
            (&self.u_up, view.up),
        ];
        // SAFETY: the context is current (module invariant).
        unsafe {
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.use_program(Some(self.program));
            for (location, v) in vectors {
                gl.uniform_3_f32(location.as_ref(), v.x, v.y, v.z);
            }
            gl.uniform_1_f32(self.u_time.as_ref(), time);
            gl.uniform_1_i32(self.u_steps.as_ref(), steps);
            gl.bind_vertex_array(Some(self.vertex_array));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    /// Releases the GL objects; call before the context goes away.
    pub fn delete(&self, gl: &glow::Context) {
        // SAFETY: the context is current (module invariant).
        unsafe {
            gl.delete_vertex_array(self.vertex_array);
            gl.delete_program(self.program);
        }
    }
}

/// Compiles and links the full-screen program, releasing every GL object on failure.
fn create_program(gl: &glow::Context, header: &str) -> Result<glow::Program, String> {
    let stages = [
        (glow::VERTEX_SHADER, "vertex", VERTEX_SHADER),
        (glow::FRAGMENT_SHADER, "fragment", FRAGMENT_SHADER),
    ];
    // SAFETY: the context is current (module invariant).
    unsafe {
        let program = gl.create_program()?;
        let mut shaders = Vec::with_capacity(stages.len());
        let mut result = Ok(());
        for (kind, label, source) in stages {
            let shader = match gl.create_shader(kind) {
                Ok(shader) => shader,
                Err(err) => {
                    result = Err(err);
                    break;
                }
            };
            gl.shader_source(shader, &format!("{header}{source}"));
            gl.compile_shader(shader);
            gl.attach_shader(program, shader);
            shaders.push(shader);
            if !gl.get_shader_compile_status(shader) {
                result = Err(format!(
                    "{label} shader failed to compile:\n{}",
                    gl.get_shader_info_log(shader)
                ));
                break;
            }
        }
        if result.is_ok() {
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                result = Err(format!(
                    "shader program failed to link:\n{}",
                    gl.get_program_info_log(program)
                ));
            }
        }
        for shader in shaders {
            gl.detach_shader(program, shader);
            gl.delete_shader(shader);
        }
        match result {
            Ok(()) => Ok(program),
            Err(err) => {
                gl.delete_program(program);
                Err(err)
            }
        }
    }
}
