//! Direct3D 11 renderer.

use crate::raster::Shape;
use crate::scene::{self, Face, Fill, Palette, Quad, Sprite, Sprites, Stage, View};
use crate::styles::Plan;
use crate::text::{draw_shape, Bitmap, Fonts};
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Mutex;
use windows::core::{s, Error, Interface, Result, PCSTR};
use windows::Win32::Foundation::{E_FAIL, HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::Fxc::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

const SRC: &str = include_str!("shaders.hlsl");
const FLOW: (u32, u32) = (480, 270);

#[repr(C)]
#[derive(Clone, Copy)]
struct QuadCb {
    pos: [[f32; 4]; 4],
    uv: [f32; 4],
    blur: [[f32; 2]; 4],
    a: [f32; 4],
    b: [f32; 4],
    misc: [f32; 4],
    tex: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct BackCb {
    misc: [f32; 4],
    flow: [[f32; 4]; 5],
}

struct Cached {
    sprite: Rc<Sprite>,
    view: ID3D11ShaderResourceView,
    size: [f32; 2],
    used: u64,
}

#[derive(PartialEq, Eq, Hash)]
enum Key {
    Text(String, Face, u32, bool),
    Shape(Shape, u32),
}

/// Text textures, created on demand and thrown away when no longer on screen.
struct Store {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    fonts: Fonts,
    widths: HashMap<(String, Face), f32>,
    map: HashMap<Key, usize>,
    items: HashMap<usize, Cached>,
    next: usize,
    frame: u64,
    /// While looking ahead: how many new textures may still be made.
    budget: Option<u32>,
}

/// Taller letters than this only exist on screens beyond 4K.
const MAX_EM: f32 = 1300.0;

impl Sprites for Store {
    fn measure(&mut self, text: &str, face: Face) -> f32 {
        let key = (text.to_string(), face);
        if let Some(w) = self.widths.get(&key) {
            return *w;
        }
        let w = self.fonts.measure(text, face);
        self.widths.insert(key, w);
        w
    }

    fn sprite(&mut self, text: &str, face: Face, em: u32, split: bool) -> Option<Rc<Sprite>> {
        let key = Key::Text(text.to_string(), face, em, split);
        if let Some(s) = self.known(&key) {
            return Some(s);
        }
        self.spend()?;
        // Stay well inside the GPU's texture width limit for very long words.
        let cells = if split { text.chars().count() as f32 * 0.24 } else { 0.3 };
        let widest = 15000.0 / (self.measure(text, face) + cells).max(0.1);
        let real = (em as f32).min(MAX_EM).min(widest).max(8.0) as u32;
        let b = self.fonts.draw(text, face, real, split)?;
        self.keep(key, b, em as f32 / real as f32)
    }

    fn shape(&mut self, shape: Shape, size: u32) -> Option<Rc<Sprite>> {
        let key = Key::Shape(shape, size);
        if let Some(s) = self.known(&key) {
            return Some(s);
        }
        self.spend()?;
        self.keep(key, draw_shape(shape, size.clamp(4, 3000)), 1.0)
    }
}

impl Store {
    fn known(&mut self, key: &Key) -> Option<Rc<Sprite>> {
        let c = self.map.get(key).and_then(|id| self.items.get_mut(id))?;
        c.used = self.frame;
        Some(c.sprite.clone())
    }

    fn spend(&mut self) -> Option<()> {
        match &mut self.budget {
            Some(0) => None,
            Some(n) => {
                *n -= 1;
                Some(())
            }
            None => Some(()),
        }
    }

    fn keep(&mut self, key: Key, b: Bitmap, k: f32) -> Option<Rc<Sprite>> {
        let view = texture(&self.dev, &self.ctx, b.w, b.h, &b.px).ok()?;
        self.next += 1;
        let id = self.next;
        let sprite = Rc::new(Sprite {
            id,
            w: b.w as f32 * k,
            h: b.h as f32 * k,
            advance: b.advance * k,
            mid: b.mid * k,
            glyphs: b.glyphs.iter().map(|g| scene::Glyph { tex_x: g.tex_x * k, tex_w: g.tex_w * k, x: g.x * k }).collect(),
        });
        self.map.insert(key, id);
        self.items.insert(id, Cached { sprite: sprite.clone(), view, size: [b.w as f32, b.h as f32], used: self.frame });
        Some(sprite)
    }

    fn sweep(&mut self) {
        self.frame += 1;
        if self.frame % 60 == 0 {
            let old = self.frame.saturating_sub(240);
            self.items.retain(|_, c| c.used >= old);
            let items = &self.items;
            self.map.retain(|_, id| items.contains_key(id));
            if self.widths.len() > 4000 {
                self.widths.clear();
            }
        }
    }
}

/// Uploads a text image; the GPU makes the smaller versions used for soft blurs.
fn texture(dev: &ID3D11Device, ctx: &ID3D11DeviceContext, w: usize, h: usize, px: &[u8]) -> Result<ID3D11ShaderResourceView> {
    let d = D3D11_TEXTURE2D_DESC {
        Width: w as u32,
        Height: h as u32,
        MipLevels: 0,
        ArraySize: 1,
        Format: DXGI_FORMAT_R8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
        MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
        ..Default::default()
    };
    unsafe {
        let mut t = None;
        dev.CreateTexture2D(&d, None, Some(&mut t))?;
        let t: ID3D11Texture2D = t.unwrap();
        ctx.UpdateSubresource(&t, 0, None, px.as_ptr() as *const c_void, w as u32, 0);
        let mut v = None;
        dev.CreateShaderResourceView(&t, None, Some(&mut v))?;
        let v: ID3D11ShaderResourceView = v.unwrap();
        ctx.GenerateMips(&v);
        Ok(v)
    }
}

/// Compiled shaders are kept (a few KB) so that coming back from a pause is instant.
static COMPILED: Mutex<Vec<(&str, Vec<u8>)>> = Mutex::new(Vec::new());

fn compile(entry: &'static str, target: PCSTR) -> Result<Vec<u8>> {
    let mut known = COMPILED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(k) = known.iter().find(|k| k.0 == entry) {
        return Ok(k.1.clone());
    }
    let text = |b: &ID3DBlob| unsafe { std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()) }.to_vec();
    let name = std::ffi::CString::new(entry).unwrap();
    let (mut code, mut err) = (None, None);
    let r = unsafe {
        D3DCompile(
            SRC.as_ptr() as *const c_void, SRC.len(), s!("shaders"), None, None, PCSTR(name.as_ptr() as *const u8), target,
            D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut code, Some(&mut err),
        )
    };
    if let (Err(_), Some(b)) = (&r, &err) {
        crate::log(&format!("shader error: {}", String::from_utf8_lossy(&text(b))));
    }
    r?;
    let code = text(&code.ok_or_else(|| Error::from(E_FAIL))?);
    known.push((entry, code.clone()));
    Ok(code)
}

fn buffer(dev: &ID3D11Device, size: usize) -> Result<ID3D11Buffer> {
    let d = D3D11_BUFFER_DESC {
        ByteWidth: size as u32,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        ..Default::default()
    };
    let mut b = None;
    unsafe { dev.CreateBuffer(&d, None, Some(&mut b))? };
    Ok(b.unwrap())
}

/// One monitor (or an off-screen image, in tests).
pub struct Surface {
    chain: Option<IDXGISwapChain>,
    pub target: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    pub w: u32,
    pub h: u32,
}

pub struct Renderer {
    pub dev: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    vs_text: ID3D11VertexShader,
    ps_text: ID3D11PixelShader,
    vs_back: ID3D11VertexShader,
    ps_flow: ID3D11PixelShader,
    ps_up: ID3D11PixelShader,
    cb_quad: ID3D11Buffer,
    cb_back: ID3D11Buffer,
    blend: ID3D11BlendState,
    raster: ID3D11RasterizerState,
    samp: ID3D11SamplerState,
    sharp: ID3D11SamplerState,
    flow_rtv: ID3D11RenderTargetView,
    flow_srv: ID3D11ShaderResourceView,
    store: Store,
    peek: usize,
    palette: Palette,
    prev: Palette,
    changed_at: f64,
}

pub struct Frame<'a> {
    pub plan: &'a Plan,
    /// Position in the song.
    pub pos: f64,
    /// Seconds since start, for the background (keeps moving between songs).
    pub clock: f64,
}

impl Renderer {
    pub fn new(palette: Palette) -> Result<Self> {
        unsafe {
            let mut made = None;
            for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                let (mut d, mut c) = (None, None);
                let r = D3D11CreateDevice(
                    None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    Some(&[D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut d), None, Some(&mut c),
                );
                if let (Ok(()), Some(d), Some(c)) = (r, d, c) {
                    made = Some((d, c));
                    break;
                }
            }
            let (dev, ctx): (ID3D11Device, ID3D11DeviceContext) = made.ok_or_else(|| Error::from(E_FAIL))?;
            if let Ok(d) = dev.cast::<IDXGIDevice1>() {
                let _ = d.SetMaximumFrameLatency(1);
                // This is only a wallpaper: every app goes first.
                let _ = d.SetGPUThreadPriority(-7);
            }

            let vs = |e| -> Result<ID3D11VertexShader> {
                let (b, mut o) = (compile(e, s!("vs_5_0"))?, None);
                dev.CreateVertexShader(&b, None, Some(&mut o))?;
                Ok(o.unwrap())
            };
            let ps = |e| -> Result<ID3D11PixelShader> {
                let (b, mut o) = (compile(e, s!("ps_5_0"))?, None);
                dev.CreatePixelShader(&b, None, Some(&mut o))?;
                Ok(o.unwrap())
            };

            let mut bd = D3D11_BLEND_DESC::default();
            bd.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut blend = None;
            dev.CreateBlendState(&bd, Some(&mut blend))?;
            let mut raster = None;
            dev.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, DepthClipEnable: false.into(), ..Default::default() },
                Some(&mut raster),
            )?;
            let sampler = |filter, aniso| -> Result<ID3D11SamplerState> {
                let mut s = None;
                dev.CreateSamplerState(
                    &D3D11_SAMPLER_DESC {
                        Filter: filter,
                        MaxAnisotropy: aniso,
                        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                        ComparisonFunc: D3D11_COMPARISON_NEVER,
                        MaxLOD: f32::MAX,
                        ..Default::default()
                    },
                    Some(&mut s),
                )?;
                Ok(s.unwrap())
            };
            let ft = target_texture(&dev, FLOW.0, FLOW.1, DXGI_FORMAT_R16G16B16A16_FLOAT)?;
            let (mut frtv, mut fsrv) = (None, None);
            dev.CreateRenderTargetView(&ft, None, Some(&mut frtv))?;
            dev.CreateShaderResourceView(&ft, None, Some(&mut fsrv))?;

            Ok(Renderer {
                vs_text: vs("vs_text")?,
                ps_text: ps("ps_text")?,
                vs_back: vs("vs_back")?,
                ps_flow: ps("ps_flow")?,
                ps_up: ps("ps_up")?,
                cb_quad: buffer(&dev, std::mem::size_of::<QuadCb>())?,
                cb_back: buffer(&dev, std::mem::size_of::<BackCb>())?,
                blend: blend.unwrap(),
                raster: raster.unwrap(),
                samp: sampler(D3D11_FILTER_MIN_MAG_MIP_LINEAR, 1)?,
                // Keeps words readable on walls seen at a steep angle.
                sharp: sampler(D3D11_FILTER_ANISOTROPIC, 8)?,
                flow_rtv: frtv.unwrap(),
                flow_srv: fsrv.unwrap(),
                store: Store {
                    dev: dev.clone(),
                    ctx: ctx.clone(),
                    fonts: Fonts::new(),
                    widths: HashMap::new(),
                    map: HashMap::new(),
                    items: HashMap::new(),
                    next: 0,
                    frame: 0,
                    budget: None,
                },
                peek: 0,
                palette,
                prev: palette,
                changed_at: -10.0,
                dev,
                ctx,
            })
        }
    }

    /// Cross-fades to another cover's colours.
    pub fn set_palette(&mut self, p: Palette, clock: f64) {
        self.prev = self.colours(clock);
        self.palette = p;
        self.changed_at = clock;
    }

    fn colours(&self, clock: f64) -> Palette {
        let t = ((clock - self.changed_at) / 1.6).clamp(0.0, 1.0) as f32;
        self.prev.mix(&self.palette, t * t * (3.0 - 2.0 * t))
    }

    #[cfg(feature = "dev")]
    pub fn device(&self) -> ID3D11Device {
        self.dev.clone()
    }

    pub fn window_surface(&self, hwnd: HWND, w: u32, h: u32) -> Result<Surface> {
        unsafe {
            let f: IDXGIFactory = self.dev.cast::<IDXGIDevice>()?.GetAdapter()?.GetParent()?;
            // The older "blt" presentation is deliberate: Microsoft's guidance for
            // windows living behind the Windows 11 desktop icons asks for it.
            let d = DXGI_SWAP_CHAIN_DESC {
                BufferDesc: DXGI_MODE_DESC { Width: w, Height: h, Format: DXGI_FORMAT_B8G8R8A8_UNORM, ..Default::default() },
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 1,
                OutputWindow: hwnd,
                Windowed: true.into(),
                SwapEffect: DXGI_SWAP_EFFECT_DISCARD,
                Flags: 0,
            };
            let mut chain = None;
            f.CreateSwapChain(&self.dev, &d, &mut chain).ok()?;
            let chain = chain.unwrap();
            let _ = f.MakeWindowAssociation(hwnd, DXGI_MWA_NO_WINDOW_CHANGES | DXGI_MWA_NO_ALT_ENTER);
            let target: ID3D11Texture2D = chain.GetBuffer(0)?;
            let mut rtv = None;
            self.dev.CreateRenderTargetView(&target, None, Some(&mut rtv))?;
            Ok(Surface { chain: Some(chain), target, rtv: rtv.unwrap(), w, h })
        }
    }

    pub fn image_surface(&self, w: u32, h: u32) -> Result<Surface> {
        unsafe {
            let target = target_texture(&self.dev, w, h, DXGI_FORMAT_B8G8R8A8_UNORM)?;
            let mut rtv = None;
            self.dev.CreateRenderTargetView(&target, None, Some(&mut rtv))?;
            Ok(Surface { chain: None, target, rtv: rtv.unwrap(), w, h })
        }
    }

    pub fn end_frame(&mut self) {
        self.store.sweep();
    }

    pub fn draw(&mut self, s: &Surface, f: &Frame) {
        let pal = self.colours(f.clock);
        let v = View { w: s.w as f32, h: s.h as f32 };
        let mut st = Stage { v, t: f.pos, pal, sp: &mut self.store, out: Vec::new() };
        let back = f.plan.draw(&mut st);
        let quads = st.out;
        // Peek a moment ahead and prepare one new texture per frame, so that big
        // words are ready before they are needed.
        self.peek = (self.peek + 1) % 4;
        self.store.budget = Some(1);
        f.plan.draw(&mut Stage { v, t: f.pos + [0.25, 0.6, 1.1, 1.8][self.peek], pal, sp: &mut self.store, out: Vec::new() });
        self.store.budget = None;
        let cb = BackCb { misc: [(f.clock % 100_000.0) as f32, v.w / v.h, back.fade, back.light], flow: back.colours };
        unsafe {
            let c = &self.ctx;
            c.UpdateSubresource(&self.cb_back, 0, None, &cb as *const _ as *const c_void, 0, 0);
            c.RSSetState(&self.raster);
            c.PSSetSamplers(0, Some(&[Some(self.samp.clone()), Some(self.sharp.clone())]));
            c.VSSetConstantBuffers(0, Some(&[Some(self.cb_quad.clone()), Some(self.cb_back.clone())]));
            c.PSSetConstantBuffers(0, Some(&[Some(self.cb_quad.clone()), Some(self.cb_back.clone())]));
            c.IASetInputLayout(None);
            c.OMSetBlendState(None, None, u32::MAX);
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vs_back, None);
            c.PSSetShaderResources(0, Some(&[None]));
            self.bind(&self.flow_rtv, FLOW.0, FLOW.1);
            c.PSSetShader(&self.ps_flow, None);
            c.Draw(3, 0);
            self.bind(&s.rtv, s.w, s.h);
            c.PSSetShader(&self.ps_up, None);
            c.PSSetShaderResources(0, Some(&[Some(self.flow_srv.clone())]));
            c.Draw(3, 0);
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            c.OMSetBlendState(&self.blend, None, u32::MAX);
            c.VSSetShader(&self.vs_text, None);
            c.PSSetShader(&self.ps_text, None);
            for q in &quads {
                self.quad(q);
            }
        }
    }

    unsafe fn bind(&self, rtv: &ID3D11RenderTargetView, w: u32, h: u32) {
        self.ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
        self.ctx.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]));
    }

    unsafe fn quad(&self, q: &Quad) {
        let (view, size, kind) = match q.fill {
            Fill::Text => match self.store.items.get(&q.sprite) {
                Some(t) => (Some(t.view.clone()), t.size, 0.0),
                None => return,
            },
            Fill::Solid => (None, q.size, 1.0),
            Fill::Disc => (None, q.size, 2.0),
        };
        let cb = QuadCb {
            pos: q.pos,
            uv: q.uv,
            blur: q.blur,
            a: q.col_a,
            b: q.col_b,
            misc: [q.alpha, q.soft, q.margin[0], q.margin[1]],
            tex: [size[0], size[1], kind, 0.0],
        };
        self.ctx.UpdateSubresource(&self.cb_quad, 0, None, &cb as *const _ as *const c_void, 0, 0);
        if view.is_some() {
            self.ctx.PSSetShaderResources(0, Some(&[view]));
        }
        self.ctx.Draw(4, 0);
    }

    /// Shows the frame. `sync` waits for that many screen refreshes first.
    pub fn present(&self, s: &Surface, sync: u32) -> Result<()> {
        match &s.chain {
            Some(c) => unsafe { c.Present(sync, DXGI_PRESENT(0)).ok() },
            None => Ok(()),
        }
    }
}

fn target_texture(dev: &ID3D11Device, w: u32, h: u32, format: DXGI_FORMAT) -> Result<ID3D11Texture2D> {
    let d = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        ..Default::default()
    };
    let mut t = None;
    unsafe { dev.CreateTexture2D(&d, None, Some(&mut t))? };
    Ok(t.unwrap())
}

/// How many references to the graphics device exist (leak check).
#[cfg(feature = "dev")]
pub fn references(d: &ID3D11Device) -> u32 {
    let v = d.vtable();
    unsafe {
        (v.base__.AddRef)(d.as_raw());
        (v.base__.Release)(d.as_raw())
    }
}
