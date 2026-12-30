//! Direct3D 11 renderer.

use crate::art::Image;
use crate::raster::Shape;
use crate::scene::{self, Face, Fill, Palette, Quad, Sprite, Sprites, Stage, Today, View, NEVER};
use crate::sound::Sound;
use crate::still::Still;
use crate::study::{self, Pages};
use crate::styles::Plan;
use crate::theme::Taste;
use crate::text::{draw_shape, Bitmap, Fonts};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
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
    more: [f32; 4],
    rim: [[f32; 4]; 2],
    deep: [f32; 4],
    top: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RoomCb {
    crop: [f32; 4],
    bare: [f32; 4],
    shadow: [f32; 4],
    arm: [f32; 4],
    disc: [[f32; 4]; 3],
    swing: [[f32; 4]; 3],
    fall: [[f32; 4]; 3],
    spin: [f32; 4],
    more: [f32; 4],
    card: [[[f32; 4]; 3]; study::CARDS],
    look: [[f32; 4]; study::CARDS],
    wide: [[f32; 4]; study::CARDS],
}

/// The pictures of one room, and where the smaller ones were cut out (left, top, width,
/// height in parts of the whole picture; printed by tools/room/pack.py).
struct Pictures {
    files: [&'static [u8]; 5],
    bare: [f32; 4],
    shadow: [f32; 4],
    arm: [f32; 4],
}

macro_rules! pictures {
    ($name:literal, $bare:expr, $shadow:expr, $arm:expr) => {
        Pictures {
            files: [
                include_bytes!(concat!("../assets/room/", $name, ".jpg")),
                include_bytes!(concat!("../assets/room/", $name, "_bare.jpg")),
                include_bytes!(concat!("../assets/room/", $name, "_light.jpg")),
                include_bytes!(concat!("../assets/room/", $name, "_shadow.png")),
                include_bytes!(concat!("../assets/room/", $name, "_arm.png")),
            ],
            bare: $bare,
            shadow: $shadow,
            arm: $arm,
        }
    };
}
static WIDE: Pictures = pictures!("wide", [0.15, 0.277778, 0.3, 0.580556], [0.391860, 0.583333, 0.258140, 0.311111], [0.524419, 0.544444, 0.103488, 0.169444]);
static TALL: Pictures = pictures!("tall", [0.0, 0.36875, 0.719444, 0.45], [0.144444, 0.653125, 0.744444, 0.232813], [0.536111, 0.635938, 0.302778, 0.125]);

/// The photo for study mode's button.
pub fn photo() -> &'static [u8] {
    WIDE.files[0]
}

/// Covers are kept at this size.
const COVER: usize = 640;

/// Study mode's own things on the graphics card. Only there while it is on.
#[derive(Default)]
struct Desk {
    /// Wide and tall; loaded when a screen needs them.
    rooms: [Option<[ID3D11ShaderResourceView; 5]>; 2],
    covers: Option<(ID3D11Texture2D, ID3D11ShaderResourceView)>,
    /// Which cover is at which place in the stack.
    held: [Option<(u32, u64)>; study::CARDS],
}

/// One moment of study mode.
pub struct Moment<'a> {
    pub pages: &'a Pages,
    pub pos: f64,
    pub clock: f64,
    /// The time, for colours that change.
    pub now: f64,
    /// How far through the song, 0 to 1.
    pub through: f32,
    /// Angle of the record and how much it turned since the last frame.
    pub spin: [f32; 2],
    /// Covers of this session: number of the current one, of the oldest one that is
    /// still kept, and how many seconds ago the current one arrived.
    pub cover: Option<(u32, u32, f64)>,
    /// Show ad-libs, small below the other words.
    pub adlibs: bool,
}

struct Cached {
    sprite: Rc<Sprite>,
    view: ID3D11ShaderResourceView,
    size: [f32; 2],
    used: u64,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Text(String, Face, u32, bool),
    Shape(Shape, u32),
}

/// A picture to be made: what, how big, and how much bigger it is shown.
struct Job(Key, u32, f32);
type Made = (Key, Option<Bitmap>, f32);

/// Makes the pictures of words in its own thread. A big word takes some hundredths of a
/// second, and the movement would halt for that long.
struct Helper {
    todo: Arc<(Mutex<(VecDeque<Job>, bool)>, Condvar)>,
    done: Receiver<Made>,
}

impl Helper {
    fn new() -> Helper {
        let (tx, done) = channel();
        let todo: Arc<(Mutex<(VecDeque<Job>, bool)>, Condvar)> = Arc::default();
        let list = todo.clone();
        std::thread::spawn(move || {
            crate::steady("words", || {
                let mut fonts = Fonts::new();
                loop {
                    let mut l = list.0.lock().unwrap_or_else(|e| e.into_inner());
                    while l.0.is_empty() && !l.1 {
                        l = list.1.wait(l).unwrap_or_else(|e| e.into_inner());
                    }
                    if l.1 {
                        return;
                    }
                    let Some(Job(key, size, k)) = l.0.pop_front() else { continue };
                    drop(l);
                    let b = make(&mut fonts, &key, size);
                    if tx.send((key, b, k)).is_err() {
                        return;
                    }
                }
            })
        });
        Helper { todo, done }
    }

    /// `now` = needed at once, so it comes before everything else.
    fn ask(&self, job: Option<Job>, key: &Key, now: bool) {
        let mut l = self.todo.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(j) = job {
            l.0.push_back(j);
            self.todo.1.notify_one();
        }
        if now {
            if let Some(j) = l.0.iter().position(|j| j.0 == *key).and_then(|i| l.0.remove(i)) {
                l.0.push_front(j);
            }
        }
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        self.todo.0.lock().unwrap_or_else(|e| e.into_inner()).1 = true;
        self.todo.1.notify_all();
    }
}

fn make(fonts: &mut Fonts, key: &Key, size: u32) -> Option<Bitmap> {
    match key {
        Key::Text(text, face, _, split) => fonts.draw(text, *face, size, *split),
        Key::Shape(shape, _) => Some(draw_shape(*shape, size)),
    }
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
    helper: Helper,
    /// What the helper was asked for, when; and what it made that is not a texture yet.
    asked: HashMap<Key, u64>,
    ready: HashMap<Key, (Option<Bitmap>, f32, u64)>,
    /// While looking ahead: how many textures may still be made. Otherwise: how long the
    /// picture may wait for what is missing. A word that takes longer comes a little later.
    budget: Option<u32>,
    until: Instant,
}

/// So long, in milliseconds.
pub const PATIENCE: u64 = 4;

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
        // Stay well inside the GPU's texture width limit for very long words.
        let cells = if split { text.chars().count() as f32 * 0.24 } else { 0.3 };
        let widest = 15000.0 / (self.measure(text, face) + cells).max(0.1);
        let real = (em as f32).min(MAX_EM).min(widest).max(8.0) as u32;
        self.get(Job(key, real, em as f32 / real as f32))
    }

    fn shape(&mut self, shape: Shape, size: u32) -> Option<Rc<Sprite>> {
        let key = Key::Shape(shape, size);
        if let Some(s) = self.known(&key) {
            return Some(s);
        }
        self.get(Job(key, size.clamp(4, 3000), 1.0))
    }
}

impl Store {
    fn known(&mut self, key: &Key) -> Option<Rc<Sprite>> {
        let c = self.map.get(key).and_then(|id| self.items.get_mut(id))?;
        c.used = self.frame;
        Some(c.sprite.clone())
    }

    /// Something that is not there yet.
    fn get(&mut self, job: Job) -> Option<Rc<Sprite>> {
        let key = job.0.clone();
        while let Ok(m) = self.helper.done.try_recv() {
            self.take(m);
        }
        if !self.ready.contains_key(&key) {
            let new = self.asked.insert(key.clone(), self.frame).is_none();
            self.helper.ask(new.then_some(job), &key, self.budget.is_none());
        }
        while self.budget.is_none() && !self.ready.contains_key(&key) {
            let left = self.until.saturating_duration_since(Instant::now());
            let m = self.helper.done.recv_timeout(left).ok()?;
            self.take(m);
        }
        // Handing it to the graphics card takes a moment as well.
        if let Some(n) = &mut self.budget {
            *n = n.checked_sub(1)?;
        }
        if self.ready.get(&key)?.0.is_none() {
            return None; // there is nothing to see
        }
        let (b, k, _) = self.ready.remove(&key)?;
        self.keep(key, b?, k)
    }

    fn take(&mut self, (key, b, k): Made) {
        self.asked.remove(&key);
        self.ready.insert(key, (b, k, self.frame));
    }

    fn keep(&mut self, key: Key, b: Bitmap, k: f32) -> Option<Rc<Sprite>> {
        let view = texture(&self.dev, &self.ctx, [b.w, b.h], DXGI_FORMAT_R8_UNORM, &b.px).ok()?;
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
            self.ready.retain(|_, r| r.2 >= old);
            self.asked.retain(|_, at| *at >= old);
            if self.widths.len() > 4000 {
                self.widths.clear();
            }
        }
    }
}

/// Uploads a picture; the GPU makes the smaller versions, which are used for soft blurs.
fn texture(dev: &ID3D11Device, ctx: &ID3D11DeviceContext, [w, h]: [usize; 2], format: DXGI_FORMAT, px: &[u8]) -> Result<ID3D11ShaderResourceView> {
    let row = px.len() / h.max(1);
    let d = D3D11_TEXTURE2D_DESC {
        Width: w as u32,
        Height: h as u32,
        MipLevels: 0,
        ArraySize: 1,
        Format: format,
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
        ctx.UpdateSubresource(&t, 0, None, px.as_ptr() as *const c_void, row as u32, 0);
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
    ps_still: ID3D11PixelShader,
    cb_quad: ID3D11Buffer,
    cb_back: ID3D11Buffer,
    cb_room: ID3D11Buffer,
    ps_room: Option<ID3D11PixelShader>,
    desk: Desk,
    /// The album cover for looks that show it.
    cover: Option<(u64, ID3D11ShaderResourceView)>,
    blend: ID3D11BlendState,
    /// Lays a picture over another one as strongly as wanted.
    veil: ID3D11BlendState,
    raster: ID3D11RasterizerState,
    samp: ID3D11SamplerState,
    sharp: ID3D11SamplerState,
    flow_rtv: ID3D11RenderTargetView,
    flow_srv: ID3D11ShaderResourceView,
    store: Store,
    peek: usize,
    /// How long a picture may wait for a word that is not ready.
    pub patience: Duration,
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
    /// The time, for colours that change.
    pub now: f64,
    pub sound: Sound,
    pub taste: Taste,
    pub today: &'a Today,
    /// The album cover and its number.
    pub cover: Option<(u64, &'a Image)>,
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
            let mut veil = None;
            let t = &mut bd.RenderTarget[0];
            (t.SrcBlend, t.DestBlend) = (D3D11_BLEND_BLEND_FACTOR, D3D11_BLEND_INV_BLEND_FACTOR);
            (t.SrcBlendAlpha, t.DestBlendAlpha) = (D3D11_BLEND_BLEND_FACTOR, D3D11_BLEND_INV_BLEND_FACTOR);
            dev.CreateBlendState(&bd, Some(&mut veil))?;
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
                ps_still: ps("ps_still")?,
                cb_quad: buffer(&dev, std::mem::size_of::<QuadCb>())?,
                cb_back: buffer(&dev, std::mem::size_of::<BackCb>())?,
                cb_room: buffer(&dev, std::mem::size_of::<RoomCb>())?,
                ps_room: None,
                desk: Desk::default(),
                cover: None,
                blend: blend.unwrap(),
                veil: veil.unwrap(),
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
                    helper: Helper::new(),
                    asked: HashMap::new(),
                    ready: HashMap::new(),
                    budget: None,
                    until: Instant::now(),
                },
                peek: 0,
                patience: Duration::from_millis(PATIENCE),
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

    /// The colours that it has or is changing to.
    pub fn palette(&self) -> Palette {
        self.palette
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
        let pal = self.colours(f.now);
        let v = View { w: s.w as f32, h: s.h as f32 };
        self.store.until = Instant::now() + self.patience;
        let (size, lively) = (f.taste.text_size(), f.taste.lively());
        let mut st = Stage { v, t: f.pos, pal, sp: &mut self.store, sound: f.sound, size, lively, today: f.today, out: Vec::new() };
        let back = f.plan.draw(&mut st);
        // Lively: all of it jumps a little to the beat.
        let jump = 1.0 + 0.028 * (lively - 1.0).max(0.0) * f.sound.beat;
        st.out.iter_mut().flat_map(|q| &mut q.pos).for_each(|p| (p[0], p[1]) = (p[0] * jump, p[1] * jump));
        if f.taste.adlibs {
            f.plan.draw_asides(&mut st, &back);
        }
        let quads = st.out;
        // Peek a moment ahead, so that big words are ready before they are needed. One
        // new texture per frame.
        self.peek = (self.peek + 1) % 4;
        self.store.budget = Some(1);
        let mut st = Stage { v, t: f.pos + [0.25, 0.6, 1.1, 1.8][self.peek], pal, sp: &mut self.store, sound: f.sound, size, lively, today: f.today, out: Vec::new() };
        let back = f.plan.draw(&mut st);
        if f.taste.adlibs {
            f.plan.draw_asides(&mut st, &back);
        }
        let soon = st.out;
        self.store.budget = None;
        if let Some((id, img)) = f.cover.filter(|c| self.cover.as_ref().is_none_or(|h| h.0 != c.0)) {
            if quads.iter().chain(&soon).any(|q| q.fill == Fill::Cover) {
                let n = img.w.min(img.h).clamp(64, COVER);
                self.cover = texture(&self.dev, &self.ctx, [n, n], DXGI_FORMAT_R8G8B8A8_UNORM, &square(img, n)).ok().map(|v| (id, v));
            }
        }
        let cb = BackCb {
            misc: [(f.clock % 100_000.0) as f32, v.w / v.h, back.fade, back.light],
            flow: back.colours,
            more: [back.edge, back.shade, back.rim, f.sound.beat],
            rim: [pal.trio[0], pal.trio[2]],
            deep: [back.deep[0], back.deep[1], back.deep[2], back.lift],
            top: [back.top, 0.22 - 0.08 * pal.own - 0.17 * back.light + 0.03 * back.light * pal.own, back.even, 0.0],
        };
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

    /// Gives study mode's pictures back.
    pub fn leave_desk(&mut self) {
        if self.desk.covers.is_some() {
            self.desk = Desk::default();
        }
    }

    /// Puts a cover on the graphics card. The oldest one makes room.
    pub fn add_cover(&mut self, n: u32, art: u64, img: &Image) -> Result<()> {
        self.stack()?;
        let (t, v) = self.desk.covers.as_ref().unwrap();
        let slot = n as usize % study::CARDS;
        let px = square(img, COVER);
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            t.GetDesc(&mut d);
            let sub = slot as u32 * d.MipLevels;
            self.ctx.UpdateSubresource(t, sub, None, px.as_ptr() as *const c_void, COVER as u32 * 4, 0);
            self.ctx.GenerateMips(v);
        }
        self.desk.held[slot] = Some((n, art));
        Ok(())
    }

    /// Is picture `art` there as cover number `n`?
    pub fn holds(&self, n: u32, art: u64) -> bool {
        self.desk.held[n as usize % study::CARDS] == Some((n, art))
    }

    fn has_cover(&self, n: u32) -> bool {
        self.desk.held[n as usize % study::CARDS].is_some_and(|h| h.0 == n)
    }

    /// The stack of cover pictures.
    fn stack(&mut self) -> Result<()> {
        if self.desk.covers.is_none() {
            let d = D3D11_TEXTURE2D_DESC {
                Width: COVER as u32,
                Height: COVER as u32,
                MipLevels: 0,
                ArraySize: study::CARDS as u32,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                MiscFlags: D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32,
                ..Default::default()
            };
            let (mut t, mut v) = (None, None);
            unsafe {
                self.dev.CreateTexture2D(&d, None, Some(&mut t))?;
                self.dev.CreateShaderResourceView(t.as_ref().unwrap(), None, Some(&mut v))?;
            }
            self.desk.covers = Some((t.unwrap(), v.unwrap()));
        }
        Ok(())
    }

    /// Is the graphics card still there?
    pub fn fine(&self) -> bool {
        unsafe { self.dev.GetDeviceRemovedReason().is_ok() }
    }

    /// Everything study mode needs for a screen of this shape.
    fn furnish(&mut self, tall: bool) -> Result<()> {
        self.stack()?;
        if self.ps_room.is_none() {
            let (b, mut o) = (compile("ps_room", s!("ps_5_0"))?, None);
            unsafe { self.dev.CreatePixelShader(&b, None, Some(&mut o))? };
            self.ps_room = o;
        }
        if self.desk.rooms[tall as usize].is_none() {
            let files = if tall { &TALL.files } else { &WIDE.files };
            let mut views = Vec::new();
            for f in files {
                let mut img = crate::media::decode(f)?;
                // See-through edges blend without dark or light seams this way.
                for p in img.px.chunks_exact_mut(4).filter(|p| p[3] < 255) {
                    let a = p[3] as u32;
                    p[..3].iter_mut().for_each(|c| *c = (*c as u32 * a / 255) as u8);
                }
                views.push(picture(&self.dev, &img)?);
            }
            self.desk.rooms[tall as usize] = views.try_into().ok();
        }
        Ok(())
    }

    /// Draws the desk with the record player.
    pub fn draw_study(&mut self, s: &Surface, m: &Moment) -> Result<()> {
        let v = View { w: s.w as f32, h: s.h as f32 };
        let room = study::room(v);
        self.furnish(room.tall)?;
        let pal = self.colours(m.now);
        self.store.until = Instant::now() + self.patience;
        let mut st = Stage { v, t: m.pos, pal, sp: &mut self.store, sound: Sound::default(), size: 1.0, lively: 1.0, today: &NEVER, out: Vec::new() };
        study::write(&mut st, m.pages, m.adlibs);
        let quads = st.out;
        // Prepare the next words before they are needed.
        self.peek = (self.peek + 1) % 4;
        self.store.budget = Some(1);
        let sound = Sound::default();
        study::write(&mut Stage { v, t: m.pos + [0.25, 0.6, 1.1, 1.8][self.peek], pal, sp: &mut self.store, sound, size: 1.0, lively: 1.0, today: &NEVER, out: Vec::new() }, m.pages, m.adlibs);
        self.store.budget = None;

        let cut = if room.tall { &TALL } else { &WIDE };
        let rows = |m: study::Map| m.map(|r| [r[0], r[1], r[2], 0.0]);
        let (cards, taken) = m.cover.map_or((vec![], 0.0), |(now, first, since)| study::covers(room, now, first, since));
        let cards: Vec<_> = cards.into_iter().filter(|c| self.has_cover(c.cover)).take(study::CARDS).collect();
        let [swing, fall] = room.arm(m.through).map(rows);
        let label = m.cover.filter(|c| self.has_cover(c.0)).map_or(0.0, |c| if c.0 == c.1 { 1.0 } else { scene::smooth(0.4, 1.2, c.2 as f32) });
        let slot = m.cover.map_or(0, |c| c.0 as usize % study::CARDS);
        let mut cb = RoomCb {
            crop: room.crop(v),
            bare: cut.bare,
            shadow: cut.shadow,
            arm: cut.arm,
            disc: rows(room.disc()),
            swing,
            fall,
            spin: [m.spin[0], m.spin[1], room.label(), label],
            more: [taken, cards.len() as f32, (m.clock % 100_000.0) as f32, slot as f32],
            card: [[[0.0; 4]; 3]; study::CARDS],
            look: [[0.0; 4]; study::CARDS],
            wide: [[0.05; 4]; study::CARDS],
        };
        for (i, c) in cards.iter().enumerate() {
            cb.card[i] = rows(c.map);
            cb.look[i] = [(c.cover as usize % study::CARDS) as f32, c.alpha, c.shadow[0], c.rest];
            cb.wide[i] = [c.shadow[1], c.front as u32 as f32, 0.0, 0.0];
        }
        unsafe {
            let c = &self.ctx;
            c.UpdateSubresource(&self.cb_room, 0, None, &cb as *const _ as *const c_void, 0, 0);
            c.RSSetState(&self.raster);
            c.PSSetSamplers(0, Some(&[Some(self.samp.clone()), Some(self.sharp.clone())]));
            c.VSSetConstantBuffers(0, Some(&[Some(self.cb_quad.clone()), Some(self.cb_back.clone())]));
            c.PSSetConstantBuffers(0, Some(&[Some(self.cb_quad.clone()), Some(self.cb_back.clone()), Some(self.cb_room.clone())]));
            c.IASetInputLayout(None);
            c.OMSetBlendState(None, None, u32::MAX);
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vs_back, None);
            self.bind(&s.rtv, s.w, s.h);
            c.PSSetShader(self.ps_room.as_ref().unwrap(), None);
            let views = self.desk.rooms[room.tall as usize].as_ref().ok_or_else(|| Error::from(E_FAIL))?;
            let covers = &self.desk.covers.as_ref().unwrap().1;
            let all: Vec<_> = views.iter().chain([covers]).cloned().map(Some).collect();
            c.PSSetShaderResources(1, Some(&all));
            c.Draw(3, 0);
            c.PSSetShaderResources(1, Some(&[None, None, None, None, None, None]));
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            c.OMSetBlendState(&self.blend, None, u32::MAX);
            c.VSSetShader(&self.vs_text, None);
            c.PSSetShader(&self.ps_text, None);
            for q in &quads {
                self.quad(q);
            }
        }
        Ok(())
    }

    unsafe fn bind(&self, rtv: &ID3D11RenderTargetView, w: u32, h: u32) {
        self.ctx.OMSetRenderTargets(Some(&[Some(rtv.clone())]), None);
        self.ctx.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]));
    }

    unsafe fn quad(&self, q: &Quad) {
        let (view, size, kind) = match q.fill {
            Fill::Text | Fill::Shards => match self.store.items.get(&q.sprite) {
                Some(t) => (Some(t.view.clone()), t.size, if q.fill == Fill::Text { 0.0 } else { 6.0 }),
                None => return,
            },
            Fill::Cover => match &self.cover {
                Some(c) => (Some(c.1.clone()), q.size, 8.0),
                None => return,
            },
            Fill::Card => (None, q.size, 7.0),
            Fill::Record => (None, q.size, 9.0),
            Fill::Solid => (None, q.size, 1.0),
            Fill::Disc => (None, q.size, 2.0),
            Fill::Round => (None, q.size, 3.0),
            Fill::Ribbon => (None, q.size, 4.0),
            Fill::Pen => (None, q.size, 5.0),
        };
        let cb = QuadCb {
            pos: q.pos,
            uv: q.uv,
            blur: q.blur,
            a: q.col_a,
            b: q.col_b,
            misc: [q.alpha, q.soft, q.margin[0], q.margin[1]],
            tex: [size[0], size[1], kind, q.extra],
        };
        self.ctx.UpdateSubresource(&self.cb_quad, 0, None, &cb as *const _ as *const c_void, 0, 0);
        if view.is_some() {
            self.ctx.PSSetShaderResources(0, Some(&[view]));
        }
        self.ctx.Draw(4, 0);
    }

    /// Reads the finished picture back, before it is presented.
    pub fn capture(&self, s: &Surface) -> Result<Still> {
        unsafe {
            let mut d = D3D11_TEXTURE2D_DESC::default();
            s.target.GetDesc(&mut d);
            d.Usage = D3D11_USAGE_STAGING;
            d.BindFlags = 0;
            d.MiscFlags = 0;
            d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut t = None;
            self.dev.CreateTexture2D(&d, None, Some(&mut t))?;
            let t = t.unwrap();
            self.ctx.CopyResource(&t, &s.target);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&t, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let row = d.Width as usize * 4;
            let mut px = Vec::with_capacity(row * d.Height as usize);
            for y in 0..d.Height as usize {
                px.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), row));
            }
            self.ctx.Unmap(&t, 0);
            Ok(Still { w: d.Width, h: d.Height, px })
        }
    }

    /// Puts a frozen picture on the graphics card again.
    pub fn thaw(&self, s: &Still) -> Result<ID3D11ShaderResourceView> {
        upload(&self.dev, s.w, s.h, DXGI_FORMAT_B8G8R8A8_UNORM, &s.px)
    }

    /// Lays a frozen picture over the new one; `much` goes from 1 to 0.
    pub fn lay_over(&self, s: &Surface, v: &ID3D11ShaderResourceView, much: f32) {
        unsafe {
            let c = &self.ctx;
            self.bind(&s.rtv, s.w, s.h);
            c.RSSetState(&self.raster);
            c.IASetInputLayout(None);
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.OMSetBlendState(&self.veil, Some(&[much; 4]), u32::MAX);
            c.VSSetShader(&self.vs_back, None);
            c.PSSetShader(&self.ps_still, None);
            c.PSSetSamplers(0, Some(&[Some(self.samp.clone())]));
            c.PSSetShaderResources(0, Some(&[Some(v.clone())]));
            c.Draw(3, 0);
            c.PSSetShaderResources(0, Some(&[None]));
        }
    }

    /// Really lets go of what was dropped.
    pub fn flush(&self) {
        unsafe {
            self.ctx.ClearState();
            self.ctx.Flush();
        }
    }

    /// Shows the frame. `sync` waits for that many screen refreshes first.
    pub fn present(&self, s: &Surface, sync: u32) -> Result<()> {
        match &s.chain {
            Some(c) => unsafe { c.Present(sync, DXGI_PRESENT(0)).ok() },
            None => Ok(()),
        }
    }
}

/// A picture without smaller versions.
fn picture(dev: &ID3D11Device, img: &Image) -> Result<ID3D11ShaderResourceView> {
    upload(dev, img.w as u32, img.h as u32, DXGI_FORMAT_R8G8B8A8_UNORM, &img.px)
}

fn upload(dev: &ID3D11Device, w: u32, h: u32, format: DXGI_FORMAT, px: &[u8]) -> Result<ID3D11ShaderResourceView> {
    assert!(px.len() >= w as usize * h as usize * 4);
    let d = D3D11_TEXTURE2D_DESC {
        Width: w,
        Height: h,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    let data = D3D11_SUBRESOURCE_DATA { pSysMem: px.as_ptr() as *const c_void, SysMemPitch: w * 4, SysMemSlicePitch: 0 };
    unsafe {
        let (mut t, mut v) = (None, None);
        dev.CreateTexture2D(&d, Some(&data), Some(&mut t))?;
        dev.CreateShaderResourceView(t.as_ref().unwrap(), None, Some(&mut v))?;
        Ok(v.unwrap())
    }
}

/// The middle of a picture as a square of `n` by `n`.
fn square(img: &Image, n: usize) -> Vec<u8> {
    let side = img.w.min(img.h).max(1);
    let (x0, y0) = ((img.w - side) / 2, (img.h - side) / 2);
    let mut out = Vec::with_capacity(n * n * 4);
    if side == n {
        for y in 0..n {
            let at = ((y0 + y) * img.w + x0) * 4;
            out.extend_from_slice(&img.px[at..at + n * 4]);
        }
        out.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        return out;
    }
    let k = side as f32 / n as f32;
    // Averages when making it smaller, blends when making it larger.
    let taps = (k.ceil() as usize).clamp(1, 4);
    let at = |i: usize, j: usize| ((i as f32 + (j as f32 + 0.5) / taps as f32) * k - 0.5).clamp(0.0, side as f32 - 1.0);
    for y in 0..n {
        for x in 0..n {
            let mut sum = [0f32; 3];
            for j in 0..taps * taps {
                let (fx, fy) = (at(x, j % taps), at(y, j / taps));
                let (ix, iy) = (fx as usize, fy as usize);
                let (ux, uy) = (fx - ix as f32, fy - iy as f32);
                for (dx, dy, w) in [(0, 0, (1.0 - ux) * (1.0 - uy)), (1, 0, ux * (1.0 - uy)), (0, 1, (1.0 - ux) * uy), (1, 1, ux * uy)] {
                    let p = ((y0 + (iy + dy).min(side - 1)) * img.w + x0 + (ix + dx).min(side - 1)) * 4;
                    (0..3).for_each(|c| sum[c] += img.px[p + c] as f32 * w);
                }
            }
            out.extend(sum.map(|s| (s / (taps * taps) as f32 + 0.5) as u8));
            out.push(255);
        }
    }
    out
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
