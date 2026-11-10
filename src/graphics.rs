//! Window, OpenGL context and surface (winit + glutin), plus the renderer that
//! draws into them.

use std::error::Error;
use std::num::NonZeroU32;

use glutin::config::{ConfigTemplateBuilder, GlConfig};
use glutin::context::{
    ContextApi, ContextAttributesBuilder, GlProfile, NotCurrentGlContext, PossiblyCurrentContext,
    Version,
};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::surface::{GlSurface, Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use winit::dpi::PhysicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::raw_window_handle::HasWindowHandle;
use winit::window::{Window, WindowAttributes};

use crate::camera::RayBasis;
use crate::render::Renderer;

pub struct Graphics {
    // Drop order matters: the context goes before the surface, the surface
    // before the window it was created for.
    renderer: Renderer,
    gl: glow::Context,
    context: PossiblyCurrentContext,
    surface: Surface<WindowSurface>,
    window: Window,
}

impl Graphics {
    pub fn new(
        event_loop: &ActiveEventLoop,
        attributes: WindowAttributes,
    ) -> Result<Self, Box<dyn Error>> {
        // No depth/stencil buffers and no multisampling: the image is one full-screen triangle.
        let template = ConfigTemplateBuilder::new()
            .with_depth_size(0)
            .with_stencil_size(0);
        let (window, config) = DisplayBuilder::new()
            .with_window_attributes(Some(attributes))
            .build(event_loop, template, |configs| {
                configs
                    .min_by_key(GlConfig::num_samples)
                    .expect("no suitable OpenGL framebuffer configuration")
            })?;
        let window = window.ok_or("failed to create the window")?;

        // The shader needs GLSL 3.30 or GLSL ES 3.00.
        let handle = Some(window.window_handle()?.as_raw());
        let desktop = ContextAttributesBuilder::new()
            .with_profile(GlProfile::Core)
            .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
            .build(handle);
        let embedded = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::Gles(Some(Version::new(3, 0))))
            .build(handle);
        let display = config.display();
        // SAFETY: `handle` refers to `window`, which outlives the context.
        let context = unsafe {
            display
                .create_context(&config, &desktop)
                .or_else(|_| display.create_context(&config, &embedded))?
        };

        let surface_attributes =
            window.build_surface_attributes(SurfaceAttributesBuilder::default())?;
        // SAFETY: the surface is dropped before the window (field order).
        let surface = unsafe { display.create_window_surface(&config, &surface_attributes)? };
        let context = context.make_current(&surface)?;
        if let Err(err) = surface.set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::MIN)) {
            eprintln!("vsync unavailable: {err}");
        }

        // SAFETY: the context is current on this thread and stays current for
        // as long as `Graphics` lives.
        let gl = unsafe {
            glow::Context::from_loader_function_cstr(|name| display.get_proc_address(name))
        };
        let renderer = Renderer::new(&gl)?;
        let size = window.inner_size();
        renderer.resize(&gl, size.width, size.height);

        Ok(Self {
            renderer,
            gl,
            context,
            surface,
            window,
        })
    }

    pub fn window(&self) -> &Window {
        &self.window
    }

    pub fn resize(&self, size: PhysicalSize<u32>) {
        if let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        {
            self.surface.resize(&self.context, width, height);
            self.renderer.resize(&self.gl, size.width, size.height);
        }
    }

    /// Renders and presents one frame.
    pub fn draw(&self, view: &RayBasis, time: f32, steps: i32) -> Result<(), glutin::error::Error> {
        self.renderer.draw(&self.gl, view, time, steps);
        self.surface.swap_buffers(&self.context)
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        self.renderer.delete(&self.gl);
    }
}
