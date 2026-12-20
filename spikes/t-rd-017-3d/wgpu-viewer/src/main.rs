use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use winit::dpi::LogicalSize;
use winit::{
    application::ApplicationHandler,
    event::{ElementState, MouseButton, TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    window::{Window, WindowAttributes, WindowId},
};

#[repr(C)] #[derive(Copy, Clone, Pod, Zeroable)]
struct Vertex { pos: [f32; 3], norm: [f32; 3], uv: [f32; 2] }
#[repr(C)] #[derive(Copy, Clone, Pod, Zeroable)]
struct Uniforms { mvp: [[f32; 4]; 4], model: [[f32; 4]; 4] }
struct ModelData { verts: Vec<Vertex>, idx: Vec<u32>, tex_w: u32, tex_h: u32, rgba: Vec<u8> }

fn load_glb(bytes: &[u8]) -> ModelData {
    let (doc, buffers, images) = gltf::import_slice(bytes).expect("valid glb");
    let (mut verts, mut idx, mut min, mut max) = (Vec::new(), Vec::new(), Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    fn walk(n: &gltf::Node, p: Mat4, b: &[gltf::buffer::Data], vs: &mut Vec<Vertex>, ix: &mut Vec<u32>, min: &mut Vec3, max: &mut Vec3) {
        let w = p * Mat4::from_cols_array_2d(&n.transform().matrix());
        if let Some(mesh) = n.mesh() {
            for prim in mesh.primitives() {
                let r = prim.reader(|buf| Some(&b[buf.index()]));
                let (Some(pos), Some(norm)) = (r.read_positions(), r.read_normals()) else { continue };
                let uvs: Vec<[f32; 2]> = r.read_tex_coords(0).map(|t| t.into_f32().collect()).unwrap_or_default();
                let base = vs.len() as u32;
                for (i, (pt, nm)) in pos.zip(norm).enumerate() {
                    let (wp, wn) = (w.transform_point3(Vec3::from(pt)), w.transform_vector3(Vec3::from(nm)).normalize_or_zero());
                    *min = min.min(wp); *max = max.max(wp);
                    vs.push(Vertex { pos: wp.to_array(), norm: wn.to_array(), uv: uvs.get(i).copied().unwrap_or([0.0, 0.0]) });
                }
                if let Some(inds) = r.read_indices() { ix.extend(inds.into_u32().map(|i| base + i)); }
            }
        }
        for c in n.children() { walk(&c, w, b, vs, ix, min, max); }
    }
    if let Some(scene) = doc.default_scene().or_else(|| doc.scenes().next()) {
        for n in scene.nodes() { walk(&n, Mat4::IDENTITY, &buffers, &mut verts, &mut idx, &mut min, &mut max); }
    }
    let (center, scale) = ((min + max) * 0.5, 1.6 / (max - min).max_element().max(1e-5));
    for v in &mut verts { v.pos = ((Vec3::from(v.pos) - center) * scale).to_array(); }
    let (tex_w, tex_h, rgba) = doc.materials().next()
        .and_then(|m| m.pbr_metallic_roughness().base_color_texture())
        .and_then(|t| images.get(t.texture().source().index()))
        .map(|img| {
            let rgba = match img.format {
                gltf::image::Format::R8G8B8A8 => img.pixels.clone(),
                gltf::image::Format::R8G8B8 => img.pixels.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect(),
                _ => vec![220, 225, 232, 255],
            };
            (img.width, img.height, rgba)
        }).unwrap_or((1, 1, vec![220, 225, 232, 255]));
    ModelData { verts, idx, tex_w, tex_h, rgba }
}

fn now_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    { web_sys::window().and_then(|w| w.performance()).map(|p| p.now()).unwrap_or(0.0) }
    #[cfg(not(target_arch = "wasm32"))]
    { static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new(); T0.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0 }
}

struct Gpu {
    win: Arc<Window>, surface: wgpu::Surface<'static>, device: wgpu::Device, queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration, pipe: wgpu::RenderPipeline, depth: wgpu::TextureView,
    vbuf: wgpu::Buffer, ibuf: wgpu::Buffer, ubuf: wgpu::Buffer, bg0: wgpu::BindGroup, bg1: wgpu::BindGroup,
    n_idx: u32, backend: String, t0: f64, first_frame: bool, yaw: f32, pitch: f32,
    dragging: bool, last_pos: (f64, f64), drags: u32, frames: u64, fps_t0: f64, fps_frames: u32, fps: f64,
}

fn make_depth(dev: &wgpu::Device, w: u32, h: u32) -> wgpu::TextureView {
    dev.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"), size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT, view_formats: &[], texture_binding_view_dimension: None,
    }).create_view(&Default::default())
}

async fn init_gpu(win: Arc<Window>, glb: Vec<u8>, t0: f64, force_gl: bool) -> Gpu {
    let model = load_glb(&glb);
    let mut inst_desc = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(win.clone()));
    inst_desc.backends = if force_gl { wgpu::Backends::GL } else { wgpu::Backends::all() };
    let inst = wgpu::Instance::new(inst_desc);
    let surface = inst.create_surface(win.clone()).expect("surface");
    let adapter = inst.request_adapter(&wgpu::RequestAdapterOptions { compatible_surface: Some(&surface), ..Default::default() }).await.expect("adapter");
    let backend = format!("{:?}", adapter.get_info().backend);
    let (device, queue) = adapter.request_device(&wgpu::DeviceDescriptor {
        required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()), ..Default::default()
    }).await.expect("device");
    let sz = win.inner_size();
    let config = surface.get_default_config(&adapter, sz.width.max(1), sz.height.max(1)).expect("config");
    surface.configure(&device, &config);
    let mk_buf = |label, data: &[u8], usage| {
        let b = device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: data.len() as u64, usage, mapped_at_creation: false });
        queue.write_buffer(&b, 0, data); b
    };
    let vbuf = mk_buf("v", bytemuck::cast_slice(&model.verts), wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST);
    let ibuf = mk_buf("i", bytemuck::cast_slice(&model.idx), wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST);
    let ubuf = mk_buf("u", bytemuck::bytes_of(&Uniforms { mvp: Mat4::IDENTITY.to_cols_array_2d(), model: Mat4::IDENTITY.to_cols_array_2d() }), wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("tex"), size: wgpu::Extent3d { width: model.tex_w, height: model.tex_h, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[], texture_binding_view_dimension: None,
    });
    queue.write_texture(tex.as_image_copy(), &model.rgba, wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * model.tex_w), rows_per_image: Some(model.tex_h) }, wgpu::Extent3d { width: model.tex_w, height: model.tex_h, depth_or_array_layers: 1 });
    let (tview, samp) = (tex.create_view(&Default::default()), device.create_sampler(&wgpu::SamplerDescriptor { mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }));
    let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
    let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("pipe"), layout: None,
        vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2],
        })] },
        primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: Some(true), depth_compare: Some(wgpu::CompareFunction::Less), stencil: Default::default(), bias: Default::default() }),
        multisample: Default::default(), fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(config.format.into())] }),
        multiview_mask: None, cache: None,
    });
    let bg0 = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() }] });
    let bg1 = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(1), entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&tview) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&samp) }] });
    let depth = make_depth(&device, config.width, config.height);
    let now = now_ms();
    Gpu { win, surface, device, queue, config, pipe, depth, vbuf, ibuf, ubuf, bg0, bg1, n_idx: model.idx.len() as u32, backend, t0, first_frame: false, yaw: 0.4, pitch: 0.2, dragging: false, last_pos: (0.0, 0.0), drags: 0, frames: 0, fps_t0: now, fps_frames: 0, fps: 0.0 }
}

impl Gpu {
    fn render(&mut self) {
        if !self.dragging { self.yaw += 0.012; }
        let aspect = self.config.width.max(1) as f32 / self.config.height.max(1) as f32;
        let model = Mat4::from_rotation_y(self.yaw) * Mat4::from_rotation_x(self.pitch);
        let view = glam::camera::rh::view::look_at_mat4(Vec3::new(0.0, 0.25, 2.5), Vec3::ZERO, Vec3::Y);
        let proj = glam::camera::rh::proj::directx::perspective(45f32.to_radians(), aspect, 0.1, 20.0);
        self.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&Uniforms { mvp: (proj * view * model).to_cols_array_2d(), model: model.to_cols_array_2d() }));
        let frame = match self.surface.get_current_texture() { wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f, _ => { self.surface.configure(&self.device, &self.config); return; } };
        let view_tex = frame.texture.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view_tex, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.92, g: 0.94, b: 0.96, a: 1.0 }), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &self.depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
                ..Default::default()
            });
            rp.set_pipeline(&self.pipe); rp.set_bind_group(0, &self.bg0, &[]); rp.set_bind_group(1, &self.bg1, &[]);
            rp.set_vertex_buffer(0, self.vbuf.slice(..)); rp.set_index_buffer(self.ibuf.slice(..), wgpu::IndexFormat::Uint32);
            rp.draw_indexed(0..self.n_idx, 0, 0..1);
        }
        self.queue.submit([enc.finish()]); self.queue.present(frame);
        let now = now_ms(); self.frames += 1; self.fps_frames += 1;
        if !self.first_frame {
            self.first_frame = true; let ready = now - self.t0;
            #[cfg(not(target_arch = "wasm32"))] println!("READY_MS={:.2} BACKEND={} INDICES={}", ready, self.backend, self.n_idx);
            #[cfg(target_arch = "wasm32")] if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("status")) {
                let _ = el.set_attribute("data-ready-ms", &format!("{ready:.2}")); let _ = el.set_attribute("data-backend", &self.backend);
                el.set_text_content(Some(&format!("Ready in {ready:.0} ms ({}) | Drag to rotate", self.backend)));
            }
        }
        if now - self.fps_t0 >= 500.0 {
            self.fps = (self.fps_frames as f64) * 1000.0 / (now - self.fps_t0); self.fps_t0 = now; self.fps_frames = 0;
            #[cfg(not(target_arch = "wasm32"))] println!("FPS={:.1} FRAMES={} DRAGS={}", self.fps, self.frames, self.drags);
            #[cfg(target_arch = "wasm32")] if let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("status")) {
                let _ = el.set_attribute("data-fps", &format!("{:.1}", self.fps)); let _ = el.set_attribute("data-frames", &self.frames.to_string()); let _ = el.set_attribute("data-drags", &self.drags.to_string());
                el.set_text_content(Some(&format!("{} | {:.1} FPS | {} drags", self.backend, self.fps, self.drags)));
            }
        }
    }
}

struct App { #[allow(dead_code)] proxy: EventLoopProxy<Gpu>, gpu: Option<Gpu>, started: bool, t0: f64 }
impl ApplicationHandler<Gpu> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.started { return; } self.started = true;
        #[cfg(target_arch = "wasm32")] let win = {
            use winit::platform::web::WindowAttributesExtWebSys;
            let c = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("canvas")).and_then(|c| wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlCanvasElement>(c).ok());
            Arc::new(el.create_window(WindowAttributes::default().with_canvas(c)).expect("win"))
        };
        #[cfg(not(target_arch = "wasm32"))] let win = Arc::new(el.create_window(WindowAttributes::default().with_title("Reeve 3D Preview (wgpu + glTF)").with_inner_size(LogicalSize::new(640, 480))).expect("win"));
        #[cfg(not(target_arch = "wasm32"))] {
            let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_default();
            let bytes = [std::path::PathBuf::from("assets/WaterBottle.glb"), std::path::PathBuf::from("../assets/WaterBottle.glb"), dir.join("WaterBottle.glb"), dir.join("../Resources/WaterBottle.glb")].into_iter().find_map(|p| std::fs::read(p).ok()).expect("assets/WaterBottle.glb");
            self.gpu = Some(pollster::block_on(init_gpu(win, bytes, self.t0, false)));
        }
        #[cfg(target_arch = "wasm32")] {
            let (proxy, t0) = (self.proxy.clone(), self.t0);
            let force_gl = web_sys::window().and_then(|w| w.location().search().ok()).is_some_and(|s| s.contains("backend=webgl"));
            wasm_bindgen_futures::spawn_local(async move {
                let resp: web_sys::Response = wasm_bindgen::JsCast::dyn_into(wasm_bindgen_futures::JsFuture::from(web_sys::window().expect("w").fetch_with_str("./WaterBottle.glb")).await.expect("fetch")).expect("resp");
                let buf = wasm_bindgen_futures::JsFuture::from(resp.array_buffer().expect("ab")).await.expect("buf");
                let _ = proxy.send_event(init_gpu(win, js_sys::Uint8Array::new(&buf).to_vec(), t0, force_gl).await);
            });
        }
    }
    fn user_event(&mut self, _el: &ActiveEventLoop, gpu: Gpu) { gpu.win.request_redraw(); self.gpu = Some(gpu); }
    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        let Some(g) = self.gpu.as_mut() else { return; };
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(sz) if sz.width > 0 && sz.height > 0 => { g.config.width = sz.width; g.config.height = sz.height; g.surface.configure(&g.device, &g.config); g.depth = make_depth(&g.device, sz.width, sz.height); }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => g.dragging = state == ElementState::Pressed,
            WindowEvent::CursorMoved { position, .. } => { if g.dragging { g.yaw += (position.x - g.last_pos.0) as f32 * 0.01; g.pitch = (g.pitch + (position.y - g.last_pos.1) as f32 * 0.01).clamp(-1.4, 1.4); g.drags += 1; } g.last_pos = (position.x, position.y); }
            WindowEvent::Touch(t) => match t.phase { TouchPhase::Started => { g.dragging = true; g.last_pos = (t.location.x, t.location.y); } TouchPhase::Moved => { g.yaw += (t.location.x - g.last_pos.0) as f32 * 0.01; g.pitch = (g.pitch + (t.location.y - g.last_pos.1) as f32 * 0.01).clamp(-1.4, 1.4); g.last_pos = (t.location.x, t.location.y); g.drags += 1; } _ => g.dragging = false },
            WindowEvent::RedrawRequested => { g.render(); g.win.request_redraw(); }
            _ => {}
        }
    }
}

fn main() {
    #[cfg(target_arch = "wasm32")] console_error_panic_hook::set_once();
    let el = EventLoop::<Gpu>::with_user_event().build().expect("el");
    let app = App { proxy: el.create_proxy(), gpu: None, started: false, t0: now_ms() };
    #[cfg(target_arch = "wasm32")] winit::platform::web::EventLoopExtWebSys::spawn_app(el, app);
    #[cfg(not(target_arch = "wasm32"))] { let mut app = app; let _ = el.run_app(&mut app); }
}
